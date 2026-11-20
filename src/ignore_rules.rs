use anyhow::{Context, Result};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::path::{Path, PathBuf};

/// 管理文件和目录的忽略规则与白名单规则。
///
/// - 忽略规则: 使用 Gitignore 语法匹配路径。
/// - 白名单规则 (`include`): 使用 glob 精确匹配文件的相对路径
///   (`*` 不跨目录分隔符, `**` 跨目录), 白名单优先级高于忽略规则。
pub struct IgnoreRules {
    gitignore: Gitignore,
    include_globs: GlobSet,
    base_dir: PathBuf,
}

impl IgnoreRules {
    /// 创建新的 `IgnoreRules` 实例。
    ///
    /// # 参数
    /// - `rules`: 忽略规则的字符串切片 (Gitignore 语法)。
    /// - `include_patterns`: 白名单 glob 模式列表 (匹配文件的相对路径)。
    /// - `base_dir`: 基础目录，所有路径都将相对于此目录进行匹配。
    ///
    /// # 返回
    /// `Result<Self>`: 成功时返回 `IgnoreRules` 实例，失败时返回错误信息。
    pub fn new(rules: &[String], include_patterns: &[String], base_dir: &Path) -> Result<Self> {
        let mut builder = GitignoreBuilder::new(base_dir);

        for rule in rules {
            builder
                .add_line(None, rule)
                .with_context(|| format!("无效的忽略规则: {}", rule))?;
        }

        let gitignore = builder.build().with_context(|| "构建忽略规则失败")?;

        let mut glob_builder = GlobSetBuilder::new();
        for pattern in include_patterns {
            let normalized = pattern.trim().replace('\\', "/");
            let glob = GlobBuilder::new(&normalized)
                .literal_separator(true) // `*` 不跨目录分隔符
                .build()
                .with_context(|| format!("无效的白名单模式: {}", pattern))?;
            glob_builder.add(glob);
        }
        let include_globs = glob_builder.build().with_context(|| "构建白名单规则失败")?;

        Ok(Self {
            gitignore,
            include_globs,
            base_dir: base_dir.to_path_buf(),
        })
    }

    /// 检查给定的路径是否应该被忽略。
    ///
    /// 白名单优先: 文件路径精确命中白名单模式时不被忽略；
    /// 否则按 Gitignore 规则判断 (包括被忽略目录内的文件)。
    ///
    /// # 参数
    /// - `path`: 要检查的路径。
    /// - `is_dir`: 指示路径是否是目录。
    ///
    /// # 返回
    /// `bool`: 如果路径应该被忽略，则返回 `true`，否则返回 `false`。
    pub fn should_ignore(&self, path: &Path, is_dir: bool) -> bool {
        let relative_path = match path.strip_prefix(&self.base_dir) {
            Ok(p) => p,
            Err(_) => return false, // 如果无法获取相对路径，则不忽略
        };

        // 白名单优先 (目录不做白名单匹配, 白名单只针对文件)
        if !is_dir {
            let rel_str = relative_path.to_string_lossy().replace('\\', "/");
            if self.include_globs.is_match(&rel_str) {
                return false;
            }
        }

        self.gitignore
            .matched_path_or_any_parents(relative_path, is_dir)
            .is_ignore()
    }

    /// 过滤给定的文件路径列表，移除所有应该被忽略的文件。
    ///
    /// # 参数
    /// - `files_to_filter`: 一个包含文件路径的迭代器。
    ///
    /// # 返回
    /// `Result<Vec<PathBuf>>`: 包含所有不被忽略的文件路径的向量。
    pub fn filter_files<I>(&self, files_to_filter: I) -> Result<Vec<PathBuf>>
    where
        I: Iterator<Item = PathBuf>,
    {
        let mut files = Vec::new();
        for path in files_to_filter {
            if !self.should_ignore(&path, path.is_dir()) {
                files.push(path);
            }
        }
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_ignore_rules_creation() -> Result<()> {
        let dir = tempdir()?;
        let base_dir = dir.path();
        let rules = vec!["*.txt".to_string(), "temp_dir/".to_string()];
        let ignore_rules = IgnoreRules::new(&rules, &[], base_dir)?;

        assert!(!ignore_rules.should_ignore(&base_dir.join("file.rs"), false));
        assert!(ignore_rules.should_ignore(&base_dir.join("file.txt"), false));
        assert!(ignore_rules.should_ignore(&base_dir.join("temp_dir"), true));
        assert!(!ignore_rules.should_ignore(&base_dir.join("another_dir"), true));

        Ok(())
    }

    #[test]
    fn test_filter_files() -> Result<()> {
        let dir = tempdir()?;
        let base_dir = dir.path();

        // Create some files and directories
        fs::write(base_dir.join("file1.txt"), "content")?;
        fs::write(base_dir.join("file2.rs"), "content")?;
        fs::create_dir(base_dir.join("ignore_me"))?;
        fs::write(base_dir.join("ignore_me/file3.txt"), "content")?;
        fs::write(base_dir.join("ignore_me/file4.rs"), "content")?;

        let rules = vec!["*.txt".to_string(), "ignore_me/".to_string()];
        let ignore_rules = IgnoreRules::new(&rules, &[], base_dir)?;

        let all_files = vec![
            base_dir.join("file1.txt"),
            base_dir.join("file2.rs"),
            base_dir.join("ignore_me"),
            base_dir.join("ignore_me/file3.txt"),
            base_dir.join("ignore_me/file4.rs"),
        ];

        let files = ignore_rules.filter_files(all_files.into_iter())?;

        assert_eq!(files.len(), 1);
        assert!(files.contains(&base_dir.join("file2.rs")));
        assert!(!files.contains(&base_dir.join("file1.txt")));
        assert!(!files.contains(&base_dir.join("ignore_me/file3.txt")));
        assert!(!files.contains(&base_dir.join("ignore_me/file4.rs")));

        Ok(())
    }

    #[test]
    fn test_should_ignore_nested_dir() -> Result<()> {
        let dir = tempdir()?;
        let base_dir = dir.path();

        fs::create_dir_all(base_dir.join("src/components"))?;
        fs::write(base_dir.join("src/components/foo.txt"), "content")?;
        fs::write(base_dir.join("src/components/bar.js"), "content")?;

        let rules = vec!["src/components/".to_string()];
        let ignore_rules = IgnoreRules::new(&rules, &[], base_dir)?;

        assert!(ignore_rules.should_ignore(&base_dir.join("src/components"), true));
        assert!(ignore_rules.should_ignore(&base_dir.join("src/components/foo.txt"), false));
        assert!(ignore_rules.should_ignore(&base_dir.join("src/components/bar.js"), false));

        Ok(())
    }

    #[test]
    fn test_dir_ignore_rule_applies_to_files_inside() -> Result<()> {
        let dir = tempdir()?;
        let base_dir = dir.path();

        fs::create_dir_all(base_dir.join("ss_eng/sub"))?;
        fs::write(base_dir.join("ss_eng/a.txt"), "content")?;
        fs::write(base_dir.join("ss_eng/sub/deep.txt"), "content")?;

        // .gitignore 中的目录忽略规则应让目录内所有文件也被忽略
        let rules = vec!["ss_eng/".to_string()];
        let ignore_rules = IgnoreRules::new(&rules, &[], base_dir)?;
        assert!(ignore_rules.should_ignore(&base_dir.join("ss_eng/a.txt"), false));
        assert!(ignore_rules.should_ignore(&base_dir.join("ss_eng/sub/deep.txt"), false));

        // 白名单能取回被忽略目录中的文件
        let rules = vec!["ss_eng/".to_string()];
        let include = vec!["ss_eng/a.txt".to_string()];
        let ignore_rules = IgnoreRules::new(&rules, &include, base_dir)?;
        assert!(!ignore_rules.should_ignore(&base_dir.join("ss_eng/a.txt"), false));
        assert!(ignore_rules.should_ignore(&base_dir.join("ss_eng/sub/deep.txt"), false));

        Ok(())
    }

    #[test]
    fn test_include_star_does_not_match_subdirs() -> Result<()> {
        let dir = tempdir()?;
        let base_dir = dir.path();

        fs::create_dir_all(base_dir.join("other/sub/deeper"))?;
        fs::write(base_dir.join("other/f1.txt"), "content")?;
        fs::write(base_dir.join("other/sub/deep.txt"), "content")?;
        fs::write(base_dir.join("other/sub/deeper/x.txt"), "content")?;

        // `dir/*` 只匹配直接文件, 不含子文件夹内容
        let rules = vec!["other/".to_string()];
        let include = vec!["other/*".to_string()];
        let ignore_rules = IgnoreRules::new(&rules, &include, base_dir)?;

        assert!(!ignore_rules.should_ignore(&base_dir.join("other/f1.txt"), false));
        assert!(ignore_rules.should_ignore(&base_dir.join("other/sub/deep.txt"), false));
        assert!(ignore_rules.should_ignore(&base_dir.join("other/sub/deeper/x.txt"), false));
        // `**` 跨目录: 可匹配任意深度
        let include = vec!["other/**".to_string()];
        let ignore_rules = IgnoreRules::new(&rules, &include, base_dir)?;
        assert!(!ignore_rules.should_ignore(&base_dir.join("other/sub/deep.txt"), false));
        assert!(!ignore_rules.should_ignore(&base_dir.join("other/sub/deeper/x.txt"), false));

        Ok(())
    }

    #[test]
    fn test_include_glob_wildcard() -> Result<()> {
        let dir = tempdir()?;
        let base_dir = dir.path();

        fs::create_dir_all(base_dir.join("secrets"))?;
        fs::write(base_dir.join("secrets/api.key"), "content")?;
        fs::write(base_dir.join("secrets/db.key"), "content")?;
        fs::write(base_dir.join("secrets/note.txt"), "content")?;

        let rules = vec!["secrets/".to_string()];
        let include = vec!["secrets/*.key".to_string()];
        let ignore_rules = IgnoreRules::new(&rules, &include, base_dir)?;

        assert!(!ignore_rules.should_ignore(&base_dir.join("secrets/api.key"), false));
        assert!(!ignore_rules.should_ignore(&base_dir.join("secrets/db.key"), false));
        assert!(ignore_rules.should_ignore(&base_dir.join("secrets/note.txt"), false));

        Ok(())
    }

    #[test]
    fn test_include_whitelist_overrides_ignore() -> Result<()> {
        let dir = tempdir()?;
        let base_dir = dir.path();

        fs::create_dir_all(base_dir.join("logs"))?;
        fs::write(base_dir.join("logs/app.log"), "content")?;
        fs::write(base_dir.join("logs/keep.txt"), "content")?;
        fs::write(base_dir.join("error.log"), "content")?;
        fs::write(base_dir.join("important.log"), "content")?;
        fs::write(base_dir.join("main.rs"), "content")?;

        let rules = vec!["*.log".to_string(), "logs/".to_string()];
        let include = vec!["important.log".to_string(), "logs/keep.txt".to_string()];
        let ignore_rules = IgnoreRules::new(&rules, &include, base_dir)?;
        let files = ignore_rules.filter_files(
            vec![
                base_dir.join("logs/app.log"),
                base_dir.join("logs/keep.txt"),
                base_dir.join("error.log"),
                base_dir.join("important.log"),
                base_dir.join("main.rs"),
            ]
            .into_iter(),
        )?;

        assert!(files.contains(&base_dir.join("important.log")));
        assert!(files.contains(&base_dir.join("logs/keep.txt")));
        assert!(files.contains(&base_dir.join("main.rs")));
        assert!(!files.contains(&base_dir.join("logs/app.log")));
        assert!(!files.contains(&base_dir.join("error.log")));

        Ok(())
    }
}
