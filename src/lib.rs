//! `ztr_lib` 是一个可配置的压缩工具库，支持多种压缩格式（zip, tar.gz, 7z），
//! 并能根据配置忽略指定文件和目录。
//!
//! 主要功能包括：
//! - 从配置文件加载压缩配置。
//! - 根据 Gitignore 风格的规则过滤文件。
//! - 支持多种压缩格式进行文件压缩。
//!
//! # 示例
//!
//! ```no_run
//! use ztr_lib::config::Config;
//! use ztr_lib::compressor;
//! use std::path::PathBuf;
//!
//! fn main() -> anyhow::Result<()> {
//!     let config_path = PathBuf::from("ztr.toml");
//!     let config = Config::load(&config_path)?;
//!
//!     let current_dir = std::env::current_dir()?;
//!     let all_files: Vec<PathBuf> = walkdir::WalkDir::new(&current_dir)
//!         .into_iter()
//!         .filter_map(|e| e.ok())
//!         .filter(|e| e.path().is_file())
//!         .map(|e| e.path().to_path_buf())
//!         .collect();
//!
//!     let rules = ztr_lib::ignore_rules::IgnoreRules::new(
//!         &config.get_ignore_rules(),
//!         &config.get_include_patterns(),
//!         &current_dir,
//!     )?;
//!     let files = rules.filter_files(all_files.into_iter())?;
//!
//!     let entries = files
//!         .iter()
//!         .map(|f| compressor::ArchiveEntry::from_disk(&current_dir, f))
//!         .collect::<anyhow::Result<Vec<_>>>()?;
//!     compressor::compress_directory(&config, entries, &current_dir)?;
//!
//!     Ok(())
//! }
//! ```
pub mod compressor;
pub mod config;
pub mod ignore_rules;
