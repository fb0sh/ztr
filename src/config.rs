use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 表示 ZTR 压缩工具的配置。
/// 包含压缩格式、输出文件名、忽略规则和忽略文件路径。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// 压缩格式: "zip", "tar.gz", "7z"
    pub format: String,
    /// 输出文件名 (可选)
    pub output_name: Option<String>,
    /// 输出文件名的时间戳后缀模板 (可选)。
    /// 支持时间 token: YYYYMMDDHHMMSS、YYYYMMDDHHMM、YYYYMMDDHH、YYYYMMDD、YYYY、MM、DD、HH,
    /// 其余字符原样保留, 例如 "_YYYYMMDDHHMMSS_代码+dxf"。
    #[serde(default)]
    pub suffix_systime: Option<String>,
    /// 忽略规则列表
    pub ignore: Option<Vec<String>>,
    /// 忽略文件路径
    pub ignore_file: Option<String>,
    /// 强制包含列表 (白名单): 在所有忽略规则之后追加取反规则，
    /// 即使文件/目录被 ignore 或 .gitignore 忽略，也会被打包。
    #[serde(default)]
    pub include: Option<Vec<String>>,
    /// 已经解析的忽略文件内容 (在加载配置时读取并存储)
    #[serde(skip)]
    pub resolved_ignore_file_content: Option<String>,
    /// "拣中药" 分组列表 (可选)。
    /// 定义了 `[[group]]` 时启用多组模式: 每组手写 zip 内目的录 (name)，
    /// 并指定磁盘来源 (base) 及组级 ignore/include 规则。
    /// 未定义时保持原有单目录模式。
    #[serde(default, rename = "group")]
    pub groups: Vec<GroupConfig>,
}

/// 分组配置: 从磁盘某处搜集文件，挂到压缩包内自定义的目录骨架下。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupConfig {
    /// zip 内目的录 (归档前缀)，可含子路径，如 "代码/A项目"。
    pub to_zip: String,
    /// 磁盘来源基准目录 (相对配置文件所在目录，或绝对路径)。
    pub from_dir_base: String,
    /// 组级忽略规则 (可选)。
    #[serde(default)]
    pub ignore: Option<Vec<String>>,
    /// 组级白名单 (可选)。
    #[serde(default)]
    pub include: Option<Vec<String>>,
    /// 组级忽略文件 (可选)，相对该组 `from_dir_base` 目录解析，
    /// 如 `ignore_file = "./.gitignore"` 即来源目录自带的 .gitignore。
    #[serde(default)]
    pub ignore_file: Option<String>,
    /// 已解析的组级忽略文件内容 (加载配置时读取)
    #[serde(skip)]
    pub resolved_ignore_file_content: Option<String>,
    /// 已解析的组级忽略文件路径 (加载配置时计算；该文件本身不打包)
    #[serde(skip)]
    pub resolved_ignore_file_path: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            format: "tar.gz".to_string(),
            output_name: None,
            suffix_systime: None,
            ignore: Some(vec![
                "target/".to_string(),
                "*.tmp".to_string(),
                "*.log".to_string(),
                ".DS_Store".to_string(),
                "Thumbs.db".to_string(),
                "*.swp".to_string(),
                "*.swo".to_string(),
                "*~".to_string(),
                ".git/".to_string(),
                ".svn/".to_string(),
                ".hg/".to_string(),
                "node_modules/".to_string(),
                "__pycache__/".to_string(),
                ".pytest_cache/".to_string(),
                ".venv/".to_string(),
                "venv/".to_string(),
                "env/".to_string(),
                "*.pyc".to_string(),
                "*.pyo".to_string(),
                "*.pyd".to_string(),
                ".idea/".to_string(),
                ".vscode/".to_string(),
                "*.iml".to_string(),
            ]),
            ignore_file: None,
            include: None,
            resolved_ignore_file_content: None, // 默认初始化为 None
            groups: Vec::new(),
        }
    }
}

impl Config {
    /// 从指定路径加载配置文件并解析为 Config 结构体。
    ///
    /// 如果配置中指定了 `ignore_file`，则会尝试读取其内容并存储在 `resolved_ignore_file_content` 字段中。
    ///
    /// # 参数
    /// - `path`: 配置文件的路径。
    ///
    /// # 返回
    /// `Result<Self>`: 成功时返回解析后的 Config 结构体，失败时返回错误信息。
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self> {
        let content = std::fs::read_to_string(&path)
            .with_context(|| format!("无法读取配置文件: {}", path.as_ref().display()))?;

        let mut config: Config = toml::from_str(&content).with_context(|| "解析配置文件失败")?;

        // 验证压缩格式
        if !["zip", "tar.gz", "7z"].contains(&config.format.as_str()) {
            anyhow::bail!(
                "不支持的压缩格式: {}，支持的格式: zip, tar.gz, 7z",
                config.format
            );
        }

        // 如果指定了忽略文件路径，则读取其内容。
        // 相对路径以配置文件所在目录为基准解析 (而不是进程当前工作目录)。
        if let Some(ignore_file_path) = &config.ignore_file {
            let ignore_path = Path::new(ignore_file_path);
            let resolved = if ignore_path.is_absolute() {
                ignore_path.to_path_buf()
            } else {
                let parent = path.as_ref().parent().and_then(|p| {
                    if p.as_os_str().is_empty() {
                        None
                    } else {
                        Some(p.to_path_buf())
                    }
                });
                parent
                    .unwrap_or_else(|| Path::new(".").to_path_buf())
                    .join(ignore_path)
            };
            if let Ok(file_content) = std::fs::read_to_string(&resolved) {
                config.resolved_ignore_file_content = Some(file_content);
            }
        }

        // 验证分组配置
        let config_dir = path
            .as_ref()
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let mut seen_names: Vec<String> = Vec::new();
        for group in &mut config.groups {
            // 统一分隔符为 '/'
            group.to_zip = group.to_zip.trim().replace('\\', "/").to_string();
            // 去掉首尾的 '/' 与 './'，归一化为干净的前缀
            while group.to_zip.starts_with("./") {
                group.to_zip = group.to_zip[2..].to_string();
            }
            group.to_zip = group.to_zip.trim_matches('/').to_string();
            if group.to_zip.is_empty() {
                anyhow::bail!("[[group]] 的 to_zip 不能为空");
            }
            if group.from_dir_base.trim().is_empty() {
                anyhow::bail!("[[group]] \"{}\" 的 from_dir_base 不能为空", group.to_zip);
            }
            if seen_names.contains(&group.to_zip) {
                anyhow::bail!("[[group]] to_zip 重复: \"{}\"", group.to_zip);
            }
            seen_names.push(group.to_zip.clone());

            // 读取组级忽略文件: 相对该组 from_dir_base 解析 (而 from_dir_base 相对配置文件所在目录解析)
            if let Some(ignore_file) = &group.ignore_file {
                let group_base = config_dir.join(Path::new(group.from_dir_base.trim()));
                let resolved = if Path::new(ignore_file).is_absolute() {
                    PathBuf::from(ignore_file)
                } else {
                    group_base.join(ignore_file)
                };
                // 与全局 ignore_file 一致: 文件不存在时静默跳过
                let content = std::fs::read_to_string(&resolved).ok();
                group.resolved_ignore_file_path = content.as_ref().map(|_| resolved);
                group.resolved_ignore_file_content = content;
            }
        }

        Ok(config)
    }

    /// 创建一个默认的 `ztr.toml` 配置文件。
    ///
    /// # 参数
    /// - `output_path`: 配置文件的输出路径。如果为 `None`，则默认为当前目录下的 `ztr.toml`。
    ///
    /// # 返回
    /// `Result<()>`: 成功时返回 `Ok(())`，失败时返回错误信息。
    pub fn create_default_config_file(output_path: Option<&Path>) -> Result<()> {
        let config = Config::default();
        let toml_content = toml::to_string_pretty(&config).context("无法序列化默认配置")?;

        let path = output_path.unwrap_or(&Path::new("ztr.toml"));
        std::fs::write(path, toml_content)
            .with_context(|| format!("无法写入配置文件: {}", path.display()))?;

        Ok(())
    }

    /// 获取压缩包的输出名称。
    /// 如果配置中指定了输出名称，则使用该名称并展开时间 token；否则使用当前目录名。
    /// 若配置了 `suffix_systime`，则将其展开后追加到名称尾部。
    ///
    /// # 返回
    /// `String`: 压缩包的输出名称。
    pub fn get_output_name(&self) -> String {
        let mut name = if let Some(n) = &self.output_name {
            n.clone()
        } else {
            // 使用当前目录名
            match std::env::current_dir() {
                Ok(path) => path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("archive")
                    .to_string(),
                Err(_) => "archive".to_string(),
            }
        };

        if let Some(suffix) = &self.suffix_systime {
            name.push_str(&Self::expand_time_tokens(suffix));
        } else {
            // 未配置后缀时也展开 output_name 中可能内嵌的时间 token
            name = Self::expand_time_tokens(&name);
        }

        name
    }

    /// 将模板字符串中的时间 token 展开为当前本地时间。
    ///
    /// 支持两种风格:
    /// 1. 紧凑 token (按最长匹配优先):
    ///    `YYYYMMDDHHMMSS`、`YYYYMMDDHHMM`、`YYYYMMDDHH`、`YYYYMMDD`、`YYYY`、`MM`、`DD`、`HH`
    /// 2. strftime 风格: `%Y`(年) `%m`(月) `%d`(日) `%H`(时) `%M`(分) `%S`(秒)
    /// 其余字符原样保留。
    /// 示例: "_YYYYMMDDHHMMSS_代码+dxf" -> "_20261120140530_代码+dxf"
    ///       "_%Y%m%d_%H%M%S" -> "_20261120_140530"
    pub fn expand_time_tokens(template: &str) -> String {
        let now = match time::OffsetDateTime::now_local() {
            Ok(t) => t,
            Err(_) => time::OffsetDateTime::now_utc(),
        };
        let two = |v: u8| format!("{:02}", v);
        let tokens: [&str; 14] = [
            "YYYYMMDDHHMMSS",
            "YYYYMMDDHHMM",
            "YYYYMMDDHH",
            "YYYYMMDD",
            "YYYY",
            "MM",
            "DD",
            "HH",
            "%Y",
            "%m",
            "%d",
            "%H",
            "%M",
            "%S",
        ];
        let bytes = template.as_bytes();
        let mut result = String::with_capacity(template.len() + 14);
        let mut i = 0;
        'outer: while i < bytes.len() {
            // 仅在 ASCII 区域尝试 token 匹配, 避免误切多字节字符
            if bytes[i].is_ascii_uppercase() || bytes[i] == b'%' {
                for token in tokens {
                    if template[i..].starts_with(token) {
                        match token {
                            "YYYY" => result.push_str(&format!("{:04}", now.year())),
                            "MM" => result.push_str(&two(now.month() as u8)),
                            "DD" => result.push_str(&two(now.day())),
                            "HH" => result.push_str(&two(now.hour())),
                            "YYYYMMDD" => {
                                result.push_str(&format!(
                                    "{:04}{:02}{:02}",
                                    now.year(),
                                    now.month() as u8,
                                    now.day()
                                ));
                            }
                            "YYYYMMDDHH" => {
                                result.push_str(&format!(
                                    "{:04}{:02}{:02}{:02}",
                                    now.year(),
                                    now.month() as u8,
                                    now.day(),
                                    now.hour()
                                ));
                            }
                            "YYYYMMDDHHMM" => {
                                result.push_str(&format!(
                                    "{:04}{:02}{:02}{:02}{:02}",
                                    now.year(),
                                    now.month() as u8,
                                    now.day(),
                                    now.hour(),
                                    now.minute()
                                ));
                            }
                            "YYYYMMDDHHMMSS" => {
                                result.push_str(&format!(
                                    "{:04}{:02}{:02}{:02}{:02}{:02}",
                                    now.year(),
                                    now.month() as u8,
                                    now.day(),
                                    now.hour(),
                                    now.minute(),
                                    now.second()
                                ));
                            }
                            "%Y" => result.push_str(&format!("{:04}", now.year())),
                            "%m" => result.push_str(&two(now.month() as u8)),
                            "%d" => result.push_str(&two(now.day())),
                            "%H" => result.push_str(&two(now.hour())),
                            "%M" => result.push_str(&two(now.minute())),
                            "%S" => result.push_str(&two(now.second())),
                            _ => {}
                        }
                        i += token.len();
                        continue 'outer;
                    }
                }
            }
            // 非 token 字符: 原样复制 (含多字节 UTF-8 字符)
            let ch_len = utf8_char_len(bytes[i]);
            let end = (i + ch_len).min(bytes.len());
            result.push_str(&template[i..end]);
            i = end;
        }
        result
    }

    /// 获取忽略规则列表 (有序去重)。
    ///
    /// 规则顺序: 先 `ignore` 字段，后 `ignore_file` 文件内容。
    /// 白名单规则由 [`Config::get_include_patterns`] 单独提供。
    pub fn get_ignore_rules(&self) -> Vec<String> {
        let mut all_rules: Vec<String> = Vec::new();

        if let Some(ignore_list) = &self.ignore {
            for rule in ignore_list {
                if !all_rules.contains(rule) {
                    all_rules.push(rule.clone());
                }
            }
        }

        if let Some(content) = &self.resolved_ignore_file_content {
            for line in content.lines() {
                let trimmed_line = line.trim();
                if !trimmed_line.is_empty() && !trimmed_line.starts_with('#') {
                    if !all_rules.contains(&trimmed_line.to_string()) {
                        all_rules.push(trimmed_line.to_string());
                    }
                }
            }
        }

        all_rules
    }

    /// 获取白名单 (强制包含) glob 模式列表。
    ///
    /// 模式精确匹配文件的相对路径: `*` 不跨目录分隔符 (即 `dir/*` 只包含
    /// `dir` 下的直接文件)，`**` 可跨目录层级。
    pub fn get_include_patterns(&self) -> Vec<String> {
        let mut patterns: Vec<String> = Vec::new();
        if let Some(include_list) = &self.include {
            for pattern in include_list {
                let normalized = pattern.trim().trim_start_matches('!').to_string();
                if !normalized.is_empty() && !patterns.contains(&normalized) {
                    patterns.push(normalized);
                }
            }
        }
        patterns
    }

    /// 获取某个分组的忽略规则列表 (有序去重)。
    ///
    /// 顺序: 组级 `ignore`、组级 `ignore_file` 内容、全局 `ignore`、全局 `ignore_file` 内容。
    /// 白名单规则由 [`Config::get_group_include_patterns`] 单独提供。
    pub fn get_group_ignore_rules(&self, group: &GroupConfig) -> Vec<String> {
        let mut all_rules: Vec<String> = Vec::new();
        let push = |rule: String, all: &mut Vec<String>| {
            if !all.contains(&rule) {
                all.push(rule);
            }
        };

        if let Some(list) = &group.ignore {
            for rule in list {
                push(rule.clone(), &mut all_rules);
            }
        }
        if let Some(content) = &group.resolved_ignore_file_content {
            for line in content.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() && !trimmed.starts_with('#') {
                    push(trimmed.to_string(), &mut all_rules);
                }
            }
        }
        if let Some(list) = &self.ignore {
            for rule in list {
                push(rule.clone(), &mut all_rules);
            }
        }
        if let Some(content) = &self.resolved_ignore_file_content {
            for line in content.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() && !trimmed.starts_with('#') {
                    push(trimmed.to_string(), &mut all_rules);
                }
            }
        }
        all_rules
    }

    /// 获取某个分组的白名单 glob 模式列表。
    ///
    /// 组级 `include` 优先；未配置时回退到全局 `include`。
    pub fn get_group_include_patterns(&self, group: &GroupConfig) -> Vec<String> {
        match &group.include {
            Some(list) if !list.is_empty() => {
                let mut patterns: Vec<String> = Vec::new();
                for pattern in list {
                    let normalized = pattern.trim().trim_start_matches('!').to_string();
                    if !normalized.is_empty() && !patterns.contains(&normalized) {
                        patterns.push(normalized);
                    }
                }
                patterns
            }
            _ => self.get_include_patterns(),
        }
    }

    /// 解析分组的磁盘来源目录: 绝对路径直接使用；相对路径以配置文件所在目录为基准。
    ///
    /// # 参数
    /// - `config_dir`: 配置文件所在目录。
    pub fn resolve_group_base(&self, group: &GroupConfig, config_dir: &Path) -> std::path::PathBuf {
        let base = Path::new(group.from_dir_base.trim());
        if base.is_absolute() {
            base.to_path_buf()
        } else {
            config_dir.join(base)
        }
    }
}

/// 计算 UTF-8 字符的首字节长度 (用于安全切分多字节字符)。
fn utf8_char_len(b: u8) -> usize {
    match b {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1, // 非法首字节, 按 1 字节跳过
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_config_load() -> Result<()> {
        let toml_content = r#"
            format = "zip"
            output_name = "test_archive"
            ignore = [".test_ignore"]
            ignore_file = "./test_ignore_file.txt"
        "#;
        let mut file = NamedTempFile::new()?;
        write!(file, "{}", toml_content)?;
        let config = Config::load(file.path())?;

        assert_eq!(config.format, "zip");
        assert_eq!(config.output_name, Some("test_archive".to_string()));
        assert_eq!(config.ignore, Some(vec![".test_ignore".to_string()]));
        assert_eq!(
            config.ignore_file,
            Some("./test_ignore_file.txt".to_string())
        );
        assert_eq!(config.resolved_ignore_file_content, None); // ignore_file.txt 不存在，所以内容应为 None
        Ok(())
    }

    #[test]
    fn test_config_load_with_ignore_file_content() -> Result<()> {
        let mut ignore_file = NamedTempFile::new()?;
        writeln!(ignore_file, "file_from_ignore.txt")?;
        let ignore_file_path = ignore_file.path().to_string_lossy().replace('\\', "/");

        let toml_content = format!(
            r#"
            format = "zip"
            ignore_file = "{}"
        "#,
            ignore_file_path
        );
        let mut config_file = NamedTempFile::new()?;
        write!(config_file, "{}", toml_content)?;
        let config = Config::load(config_file.path())?;

        assert_eq!(config.format, "zip");
        assert_eq!(config.ignore_file, Some(ignore_file_path.clone()));
        assert_eq!(
            config.resolved_ignore_file_content,
            Some("file_from_ignore.txt\n".to_string())
        );

        let rules = config.get_ignore_rules();
        assert!(rules.contains(&"file_from_ignore.txt".to_string()));
        assert_eq!(rules.len(), 1);
        Ok(())
    }

    #[test]
    fn test_config_load_invalid_format() -> Result<()> {
        let toml_content = r#"
            format = "rar"
        "#;
        let mut file = NamedTempFile::new()?;
        write!(file, "{}", toml_content)?;
        let err = Config::load(file.path()).unwrap_err();
        assert!(err.to_string().contains("不支持的压缩格式"));
        Ok(())
    }

    #[test]
    fn test_get_output_name_from_config() {
        let config = Config {
            format: "zip".to_string(),
            output_name: Some("my_custom_name".to_string()),
            suffix_systime: None,
            ignore: None,
            ignore_file: None,
            include: None,
            resolved_ignore_file_content: None,
            groups: Vec::new(),
        };
        assert_eq!(config.get_output_name(), "my_custom_name");
    }

    #[test]
    fn test_get_output_name_default() {
        let config = Config::default();
        // 假设当前目录名不是 "archive"，这里需要一个更健壮的测试，可能需要模拟当前目录
        // 为了测试目的，我们只检查它不是 None 并且不是空字符串
        let output_name = config.get_output_name();
        assert!(!output_name.is_empty());
        assert_ne!(output_name, "archive"); // 除非当前目录是根目录，否则不会是 "archive"
    }

    #[test]
    fn test_get_ignore_rules_from_config() {
        let config = Config {
            format: "zip".to_string(),
            output_name: None,
            suffix_systime: None,
            ignore: Some(vec!["rule1".to_string(), "rule2".to_string()]),
            ignore_file: None,
            include: None,
            resolved_ignore_file_content: None,
            groups: Vec::new(),
        };
        let rules = config.get_ignore_rules();
        assert!(rules.contains(&"rule1".to_string()));
        assert!(rules.contains(&"rule2".to_string()));
        assert_eq!(rules.len(), 2);
    }

    #[test]
    fn test_get_ignore_rules_from_resolved_file_content() {
        let mut config_with_file_content = Config {
            format: "zip".to_string(),
            output_name: None,
            suffix_systime: None,
            ignore: None,
            ignore_file: None,
            include: None,
            resolved_ignore_file_content: None,
            groups: Vec::new(),
        };
        config_with_file_content.resolved_ignore_file_content =
            Some("# 注释\nrule_from_file1\n\nrule_from_file2".to_string());
        let rules = config_with_file_content.get_ignore_rules();
        assert!(rules.contains(&"rule_from_file1".to_string()));
        assert!(rules.contains(&"rule_from_file2".to_string()));
        assert_eq!(rules.len(), 2);
    }

    #[test]
    fn test_get_ignore_rules_priority() {
        let mut config = Config {
            format: "zip".to_string(),
            output_name: None,
            suffix_systime: None,
            ignore: Some(vec![
                "rule_from_config".to_string(),
                "common_rule".to_string(),
            ]),
            ignore_file: None,
            include: None,
            resolved_ignore_file_content: None,
            groups: Vec::new(),
        };
        config.resolved_ignore_file_content = Some("rule_from_file\ncommon_rule".to_string());
        let rules = config.get_ignore_rules();
        assert!(rules.contains(&"rule_from_config".to_string()));
        assert!(rules.contains(&"rule_from_file".to_string()));
        assert!(rules.contains(&"common_rule".to_string()));
        assert_eq!(rules.len(), 3); // "common_rule" 不会重复
    }

    #[test]
    fn test_get_ignore_rules_with_include() {
        let mut config = Config {
            format: "zip".to_string(),
            output_name: None,
            suffix_systime: None,
            ignore: Some(vec!["*.log".to_string(), "logs/".to_string()]),
            ignore_file: None,
            include: Some(vec![
                "important.log".to_string(),
                "logs/keep.txt".to_string(),
            ]),
            resolved_ignore_file_content: None,
            groups: Vec::new(),
        };
        config.resolved_ignore_file_content = Some("temp/".to_string());
        // 忽略规则不包含白名单条目
        assert_eq!(
            config.get_ignore_rules(),
            vec![
                "*.log".to_string(),
                "logs/".to_string(),
                "temp/".to_string(),
            ]
        );
        // 白名单单独获取，自动去 `!` 前缀
        assert_eq!(
            config.get_include_patterns(),
            vec!["important.log".to_string(), "logs/keep.txt".to_string()]
        );
    }

    #[test]
    fn test_get_ignore_rules_include_strips_bang() {
        let config = Config {
            format: "zip".to_string(),
            output_name: None,
            suffix_systime: None,
            ignore: Some(vec!["target/".to_string()]),
            ignore_file: None,
            // 用户自己写了 `!` 也不会重复取反
            include: Some(vec!["!target/keep.txt".to_string()]),
            resolved_ignore_file_content: None,
            groups: Vec::new(),
        };
        assert_eq!(
            config.get_include_patterns(),
            vec!["target/keep.txt".to_string()]
        );
        assert_eq!(config.get_ignore_rules(), vec!["target/".to_string()]);
    }

    #[test]
    fn test_expand_time_tokens() {
        // 时间 token 展开为 20261120 141530 之类的数字串, 长度可精确断言
        assert_eq!(Config::expand_time_tokens("_YYYYMMDDHHMMSS_x").len(), 1 + 14 + 2);
        assert_eq!(Config::expand_time_tokens("_YYYYMMDDHHMM_x").len(), 1 + 12 + 2);
        assert_eq!(Config::expand_time_tokens("_YYYYMMDDHH_x").len(), 1 + 10 + 2);
        assert_eq!(Config::expand_time_tokens("_YYYYMMDD_x").len(), 1 + 8 + 2);
        // 纯文字不含 token: 原样保留 (含中文)
        assert_eq!(
            Config::expand_time_tokens("_代码+dxf"),
            "_代码+dxf"
        );
        // strftime 风格
        let s = Config::expand_time_tokens("%Y%m%d_%H%M%S");
        assert_eq!(s.len(), 8 + 1 + 6); // 20261120_140530
        assert!(s.chars().next().unwrap().is_ascii_digit());
        // 无后缀字段时 output_name 原样
        let mut config = Config {
            format: "zip".to_string(),
            output_name: Some("sparrow".to_string()),
            suffix_systime: None,
            ignore: None,
            ignore_file: None,
            include: None,
            resolved_ignore_file_content: None,
            groups: Vec::new(),
        };
        assert_eq!(config.get_output_name(), "sparrow");
        // 后缀展开并追加
        config.suffix_systime = Some("_YYYYMMDD_代码+dxf".to_string());
        let name = config.get_output_name();
        assert!(name.starts_with("sparrow_") && name.ends_with("_代码+dxf"));
        assert_eq!(name.len(), "sparrow_".len() + 8 + "_代码+dxf".len());
    }

    #[test]
    fn test_config_load_groups() -> Result<()> {
        let toml_content = r#"
            format = "zip"
            output_name = "bundle"
            [[group]]
            to_zip = "代码/A项目"
            from_dir_base = "proj_a"
            ignore = ["target/"]
            include = ["*.rs"]

            [[group]]
            to_zip = "B项目代码"
            from_dir_base = "C:/data/proj_b"
        "#;
        let mut file = NamedTempFile::new()?;
        write!(file, "{}", toml_content)?;
        let config = Config::load(file.path())?;

        assert_eq!(config.groups.len(), 2);
        assert_eq!(config.groups[0].to_zip, "代码/A项目");
        assert_eq!(config.groups[0].from_dir_base, "proj_a");
        assert_eq!(
            config.groups[0].ignore,
            Some(vec!["target/".to_string()])
        );
        assert_eq!(config.groups[1].include, None);
        Ok(())
    }

    #[test]
    fn test_config_groups_validation_errors() {
        // to_zip 为空
        let toml = "format = \"zip\"\n[[group]]\nto_zip = \"\"\nfrom_dir_base = \"x\"\n";
        let mut file = tempfile::Builder::new().suffix(".toml").tempfile().unwrap();
        std::io::Write::write_all(&mut file, toml.as_bytes()).unwrap();
        let err = Config::load(file.path()).unwrap_err();
        assert!(err.to_string().contains("to_zip 不能为空"));

        // to_zip 重复
        let toml = "format = \"zip\"\n[[group]]\nto_zip = \"A\"\nfrom_dir_base = \"x\"\n\n[[group]]\nto_zip = \"A\"\nfrom_dir_base = \"y\"\n";
        let mut file = tempfile::Builder::new().suffix(".toml").tempfile().unwrap();
        std::io::Write::write_all(&mut file, toml.as_bytes()).unwrap();
        let err = Config::load(file.path()).unwrap_err();
        assert!(err.to_string().contains("to_zip 重复"));

        // from_dir_base 为空
        let toml = "format = \"zip\"\n[[group]]\nto_zip = \"A\"\nfrom_dir_base = \"\"\n";
        let mut file = tempfile::Builder::new().suffix(".toml").tempfile().unwrap();
        std::io::Write::write_all(&mut file, toml.as_bytes()).unwrap();
        let err = Config::load(file.path()).unwrap_err();
        assert!(err.to_string().contains("from_dir_base 不能为空"));
    }

    #[test]
    fn test_group_rules_fallback_and_priority() {
        let mut config = Config {
            format: "zip".to_string(),
            output_name: None,
            suffix_systime: None,
            ignore: Some(vec![".git/".to_string(), "*.log".to_string()]),
            ignore_file: None,
            include: Some(vec!["keep.txt".to_string()]),
            resolved_ignore_file_content: None,
            groups: Vec::new(),
        };
        config.resolved_ignore_file_content = Some("from_file/".to_string());

        let group = GroupConfig {
            to_zip: "A".to_string(),
            from_dir_base: ".".to_string(),
            ignore: Some(vec!["target/".to_string()]),
            include: Some(vec!["*.rs".to_string()]),
            ignore_file: None,
            resolved_ignore_file_content: None,
            resolved_ignore_file_path: None,
        };
        // 组级规则优先，全局规则兜底 (有序去重)
        assert_eq!(
            config.get_group_ignore_rules(&group),
            vec![
                "target/".to_string(),
                ".git/".to_string(),
                "*.log".to_string(),
                "from_file/".to_string(),
            ]
        );
        // 组级 include 覆盖全局
        assert_eq!(
            config.get_group_include_patterns(&group),
            vec!["*.rs".to_string()]
        );

        // 未配置组级规则时回退到全局
        let bare = GroupConfig {
            to_zip: "B".to_string(),
            from_dir_base: ".".to_string(),
            ignore: None,
            include: None,
            ignore_file: None,
            resolved_ignore_file_content: None,
            resolved_ignore_file_path: None,
        };
        assert_eq!(
            config.get_group_include_patterns(&bare),
            vec!["keep.txt".to_string()]
        );
        assert_eq!(
            config.get_group_ignore_rules(&bare),
            vec![".git/".to_string(), "*.log".to_string(), "from_file/".to_string()]
        );
    }

    #[test]
    fn test_group_ignore_file_resolved_from_dir_base() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let proj = dir.path().join("proj");
        std::fs::create_dir(&proj)?;
        std::fs::write(proj.join(".gitignore"), "# 注释\nsecret.txt\nbuild/\n")?;

        let base_str = proj.to_string_lossy().replace('\\', "/");
        let toml_content = format!(
            r#"
            format = "zip"
            [[group]]
            to_zip = "A"
            from_dir_base = "{b}"
            ignore_file = "./.gitignore"
        "#,
            b = base_str
        );
        let config_path = dir.path().join("pack.toml");
        std::fs::write(&config_path, &toml_content)?;
        let config = Config::load(&config_path)?;

        assert_eq!(config.groups.len(), 1);
        let group = &config.groups[0];
        // 组级 ignore_file 内容已解析为规则 (配置未写全局 ignore，故只有这两条)
        let rules = config.get_group_ignore_rules(group);
        assert_eq!(
            rules,
            vec!["secret.txt".to_string(), "build/".to_string()]
        );
        Ok(())
    }

    #[test]
    fn test_resolve_group_base() {
        let config = Config::default();
        let group_abs = GroupConfig {
            to_zip: "A".to_string(),
            from_dir_base: "C:/data/proj".to_string(),
            ignore: None,
            include: None,
            ignore_file: None,
            resolved_ignore_file_content: None,
            resolved_ignore_file_path: None,
        };
        let group_rel = GroupConfig {
            to_zip: "B".to_string(),
            from_dir_base: "sub/proj".to_string(),
            ignore: None,
            include: None,
            ignore_file: None,
            resolved_ignore_file_content: None,
            resolved_ignore_file_path: None,
        };
        let config_dir = Path::new("G:/cfg");
        assert_eq!(
            config.resolve_group_base(&group_abs, config_dir),
            Path::new("C:/data/proj")
        );
        assert_eq!(
            config.resolve_group_base(&group_rel, config_dir),
            Path::new("G:/cfg").join("sub/proj")
        );
    }
}
