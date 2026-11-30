use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use walkdir::WalkDir;

use ztr_lib::compressor::{self, ArchiveEntry};
use ztr_lib::config::Config;
use ztr_lib::ignore_rules::IgnoreRules;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// 指定配置文件路径 (别名: --ztrtoml)
    #[arg(short, long, value_name = "FILE", visible_alias = "ztrtoml")]
    config: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// 初始化：创建默认配置文件 ztr.toml
    Init,
    /// 显示支持的压缩格式
    Show,
    /// 压缩指定目录
    Compress {
        /// 要压缩的目录路径，默认为当前目录
        #[arg(short, long, value_name = "PATH")]
        path: Option<PathBuf>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Init) => {
            Config::create_default_config_file(Some(&PathBuf::from("ztr.toml")))?;
            println!("默认配置文件 ztr.toml 已创建。");
        }
        Some(Commands::Show) => {
            println!("支持的压缩格式：");
            println!("- zip: 兼容性最好，几乎所有系统都支持");
            println!("- tar.gz: Linux 常用格式，压缩率适中");
            println!("- 7z: 压缩率最高，支持多种算法，但需要系统安装 7z 命令行工具");
        }
        Some(Commands::Compress { path }) => {
            let config_path = cli.config.unwrap_or_else(|| PathBuf::from("ztr.toml"));
            let config = Config::load(&config_path)
                .with_context(|| format!("无法加载配置文件: {}", config_path.display()))?;

            if !config.groups.is_empty() {
                // 多组模式: 每个 [[group]] 独立采集，按 name 挂到 zip 内目的录
                let config_dir = config_path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| PathBuf::from("."));
                run_group_mode(&config, &config_dir)?;
            } else {
                // 单目录模式 (原有行为)
                let base_dir =
                    path.unwrap_or_else(|| std::env::current_dir().expect("无法获取当前目录"));
                if !base_dir.is_dir() {
                    anyhow::bail!("要压缩的路径不是一个目录: {}", base_dir.display());
                }

                let all_files = collect_all_files(&base_dir)?;
                let ignore_rules = IgnoreRules::new(
                    &config.get_ignore_rules(),
                    &config.get_include_patterns(),
                    &base_dir,
                )?;
                let files_to_compress = ignore_rules.filter_files(all_files.into_iter())?;

                if files_to_compress.is_empty() {
                    println!("没有需要压缩的文件。");
                    return Ok(());
                }

                let entries = files_to_compress
                    .iter()
                    .map(|f| ArchiveEntry::from_disk(&base_dir, f))
                    .collect::<Result<Vec<_>>>()?;

                let output_archive_path =
                    compressor::compress_directory(&config, entries, &base_dir)?;
                println!("压缩文件已创建: {}", output_archive_path.display());
            }
        }
        None => {
            let config_path = cli.config.unwrap_or_else(|| PathBuf::from("ztr.toml"));
            if !config_path.exists() {
                println!("未找到配置文件 ztr.toml。您可以运行 `ztr init` 创建一个默认配置文件。");
                return Ok(());
            }
            let config = Config::load(&config_path)
                .with_context(|| format!("无法加载配置文件: {}", config_path.display()))?;

            // 多组模式: 每个 [[group]] 独立采集，按 name 挂到 zip 内目的录
            if !config.groups.is_empty() {
                let config_dir = config_path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| PathBuf::from("."));
                run_group_mode(&config, &config_dir)?;
                return Ok(());
            }

            let base_dir = std::env::current_dir().expect("无法获取当前目录");

            let all_files = collect_all_files(&base_dir)?;
            let ignore_rules = IgnoreRules::new(
                &config.get_ignore_rules(),
                &config.get_include_patterns(),
                &base_dir,
            )?;
            let files_to_compress = ignore_rules.filter_files(all_files.into_iter())?;

            if files_to_compress.is_empty() {
                println!("没有需要压缩的文件。");
                return Ok(());
            }

            let entries = files_to_compress
                .iter()
                .map(|f| ArchiveEntry::from_disk(&base_dir, f))
                .collect::<Result<Vec<_>>>()?;

            let output_archive_path =
                compressor::compress_directory(&config, entries, &base_dir)?;
            println!("压缩文件已创建: {}", output_archive_path.display());
        }
    }

    Ok(())
}

/// 多组 ("拣中药") 模式: 逐组采集文件并带上分组前缀，最后写入同一个归档。
///
/// - `config`: 已加载的配置 (含 groups)。
/// - `config_dir`: 配置文件所在目录，用于解析组 base 相对路径。
fn run_group_mode(config: &Config, config_dir: &Path) -> Result<()> {
    let mut entries: Vec<ArchiveEntry> = Vec::new();

    for group in &config.groups {
        let group_base = config.resolve_group_base(group, config_dir);
        if !group_base.is_dir() {
            anyhow::bail!(
                "[[group]] \"{}\" 的来源目录不存在: {}",
                group.to_zip,
                group_base.display()
            );
        }

        println!("组 [{}]: 来源目录 {}", group.to_zip, group_base.display());

        let all_files = collect_all_files(&group_base)?;
        let ignore_rules = IgnoreRules::new(
            &config.get_group_ignore_rules(group),
            &config.get_group_include_patterns(group),            &group_base,
        )?;
        let files = ignore_rules.filter_files(all_files.into_iter())?;
        // 用作组级 ignore_file 的文件本身不打包
        let files: Vec<_> = match &group.resolved_ignore_file_path {
            Some(ignored_path) => files
                .into_iter()
                .filter(|f| !paths_equal(f, ignored_path))
                .collect(),
            None => files,
        };

        println!("组 [{}]: 采集到 {} 个文件", group.to_zip, files.len());

        for file in files {
            entries.push(ArchiveEntry::with_prefix(&group.to_zip, &group_base, &file)?);
        }
    }

    if entries.is_empty() {
        println!("没有需要压缩的文件。");
        return Ok(());
    }

    // 输出归档放在配置文件所在目录
    let output_archive_path = compressor::compress_directory(config, entries, config_dir)?;
    println!("压缩文件已创建: {}", output_archive_path.display());
    Ok(())
}

/// 递归地收集指定目录中所有文件的路径。
fn collect_all_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path().to_path_buf();
        if path.is_file() {
            files.push(path);
        }
    }
    Ok(files)
}

/// 比较两个路径是否指向同一文件 (先尝试 canonicalize 消除 `.`/`..` 与大小写差异，
/// 失败则退化为字符串比较: Windows 大小写不敏感，分隔符归一化)。
fn paths_equal(a: &Path, b: &Path) -> bool {
    if let (Ok(ca), Ok(cb)) = (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        return ca == cb;
    }
    let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
    norm(a) == norm(b)
}
