use crate::config::Config;
use anyhow::{Context, Result};
use indicatif::{ProgressBar, ProgressStyle};
use std::fs::File;
use std::path::{Path, PathBuf};

/// 一个待写入压缩包的条目。
///
/// - `disk`: 文件在磁盘上的真实路径 (第 1 类路径: 来源)。
/// - `arc`: 该文件在压缩包内部的路径 (第 2 类路径: 目的录)，
///   统一使用 `/` 分隔符，可携带分组前缀 (如 "A项目代码/src/main.rs")。
#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    pub disk: PathBuf,
    pub arc: String,
}

impl ArchiveEntry {
    /// 由磁盘路径与其相对 `base_dir` 的关系构造条目 (无分组前缀的单目录模式)。
    pub fn from_disk(base_dir: &Path, file_path: &Path) -> Result<Self> {
        let relative = file_path
            .strip_prefix(base_dir)
            .with_context(|| format!("计算相对路径失败: {}", file_path.display()))?;
        let arc = relative.to_string_lossy().replace("\\", "/");
        Ok(Self {
            disk: file_path.to_path_buf(),
            arc,
        })
    }

    /// 由磁盘路径 + 分组前缀构造条目 (多组模式)。
    pub fn with_prefix(prefix: &str, base_dir: &Path, file_path: &Path) -> Result<Self> {
        let mut entry = Self::from_disk(base_dir, file_path)?;
        entry.arc = format!("{}/{}", prefix, entry.arc);
        Ok(entry)
    }
}

/// 根据配置将条目列表压缩为归档文件。
///
/// # 参数
/// - `config`: 压缩配置。
/// - `entries`: 待压缩条目列表 (磁盘路径 + 归档内路径)。
/// - `output_dir`: 输出归档文件所在目录。
///
/// # 返回
/// `Result<PathBuf>`: 成功时返回输出文件的路径，失败时返回错误信息。
pub fn compress_directory(
    config: &Config,
    entries: Vec<ArchiveEntry>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let output_name = config.get_output_name();
    let output_path = match config.format.as_str() {
        "zip" => output_dir.join(format!("{}.zip", output_name)),
        "tar.gz" => output_dir.join(format!("{}.tar.gz", output_name)),
        "7z" => output_dir.join(format!("{}.7z", output_name)),
        _ => anyhow::bail!("不支持的压缩格式: {}", config.format),
    };

    println!("输出文件: {}", output_path.display());
    println!("压缩格式: {}", config.format);

    let entries = entries;

    if entries.is_empty() {
        println!("没有需要压缩的文件。");
        return Ok(output_path);
    }

    println!("找到 {} 个文件要压缩", entries.len());

    // 创建进度条
    let pb = ProgressBar::new(entries.len() as u64);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} {msg}")
            .unwrap()
            .progress_chars("#>-"),
    );
    pb.set_message("正在压缩...");

    // 根据格式选择压缩方法
    let result = match config.format.as_str() {
        "zip" => compress_zip(&entries, &output_path, &pb),
        "tar.gz" => compress_tar_gz(&entries, &output_path, &pb),
        "7z" => compress_7z(&entries, &output_path, &pb),
        _ => anyhow::bail!("不支持的压缩格式: {}", config.format),
    };

    pb.finish_with_message("压缩完成");

    match result {
        Ok(_) => {
            println!("✓ 压缩完成: {}", output_path.display());

            // 显示文件大小
            if let Ok(metadata) = std::fs::metadata(&output_path) {
                let size = metadata.len();
                if size > 1024 * 1024 {
                    println!("文件大小: {:.2} MB", size as f64 / (1024.0 * 1024.0));
                } else if size > 1024 {
                    println!("文件大小: {:.2} KB", size as f64 / 1024.0);
                } else {
                    println!("文件大小: {} bytes", size);
                }
            }
        }
        Err(e) => {
            println!("✗ 压缩失败: {}", e);
            return Err(e);
        }
    }

    Ok(output_path)
}

/// 将条目列表压缩为 ZIP 格式。
///
/// # 参数
/// - `entries`: 待压缩条目列表。
/// - `output_path`: 输出 ZIP 文件的路径。
/// - `pb`: 进度条。
///
/// # 返回
/// `Result<()>`: 成功时返回 `Ok(())`，失败时返回错误信息。
pub fn compress_zip(entries: &[ArchiveEntry], output_path: &Path, pb: &ProgressBar) -> Result<()> {
    use std::io::Write;
    use zip::{ZipWriter, write::FileOptions};

    let file = File::create(output_path).context("创建ZIP文件失败")?;
    let mut zip = ZipWriter::new(file);

    for entry in entries {
        pb.set_message(entry.arc.clone());
        let pb = pb.clone();
        pb.suspend(|| println!("正在压缩: {}", entry.arc));
        pb.inc(1);

        let mut file = File::open(&entry.disk)
            .with_context(|| format!("打开文件失败: {}", entry.disk.display()))?;

        zip.start_file(entry.arc.as_str(), FileOptions::default())
            .with_context(|| format!("添加文件到ZIP失败: {}", entry.disk.display()))?;

        let mut buffer = Vec::new();
        std::io::copy(&mut file, &mut buffer)
            .with_context(|| format!("读取文件失败: {}", entry.disk.display()))?;

        zip.write_all(&buffer)
            .with_context(|| format!("写入ZIP失败: {}", entry.disk.display()))?;
    }

    zip.finish().context("完成ZIP写入失败")?;

    Ok(())
}

/// 将条目列表压缩为 TAR.GZ 格式。
///
/// # 参数
/// - `entries`: 待压缩条目列表。
/// - `output_path`: 输出 TAR.GZ 文件的路径。
/// - `pb`: 进度条。
///
/// # 返回
/// `Result<()>`: 成功时返回 `Ok(())`，失败时返回错误信息。
pub fn compress_tar_gz(
    entries: &[ArchiveEntry],
    output_path: &Path,
    pb: &ProgressBar,
) -> Result<()> {
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use tar::Builder;

    let file = File::create(output_path).context("创建TAR.GZ文件失败")?;
    let gz_encoder = GzEncoder::new(file, Compression::default());
    let mut tar = Builder::new(gz_encoder);

    for entry in entries {
        pb.set_message(entry.arc.clone());
        let pb = pb.clone();
        pb.suspend(|| println!("正在压缩: {}", entry.arc));
        pb.inc(1);

        tar.append_path_with_name(&entry.disk, entry.arc.as_str())
            .with_context(|| format!("添加文件到TAR失败: {}", entry.disk.display()))?;
    }

    tar.finish().context("完成TAR.GZ写入失败")?;

    Ok(())
}

/// 将条目列表压缩为 7Z 格式。
///
/// # 参数
/// - `entries`: 待压缩条目列表。
/// - `output_path`: 输出 7Z 文件的路径。
/// - `pb`: 进度条。
///
/// # 返回
/// `Result<()>`: 成功时返回 `Ok(())`，失败时返回错误信息。
pub fn compress_7z(entries: &[ArchiveEntry], output_path: &Path, pb: &ProgressBar) -> Result<()> {
    use sevenz_rust::{SevenZArchiveEntry, SevenZWriter};
    use std::io::Read;

    let mut sz_writer = SevenZWriter::create(output_path).context("创建7Z文件失败")?;

    for entry in entries {
        pb.set_message(entry.arc.clone());
        let pb = pb.clone();
        pb.suspend(|| println!("正在压缩: {}", entry.arc));
        pb.inc(1);

        if entry.disk.is_file() {
            let mut file = File::open(&entry.disk)
                .with_context(|| format!("打开文件失败: {}", entry.disk.display()))?;
            let mut content = Vec::new();
            file.read_to_end(&mut content)
                .with_context(|| format!("读取文件内容失败: {}", entry.disk.display()))?;

            let mut archive_entry = SevenZArchiveEntry::default();
            archive_entry.name = entry.arc.clone();
            archive_entry.size = content.len() as u64;

            sz_writer
                .push_archive_entry(archive_entry, Some(content.as_slice()))
                .with_context(|| format!("添加文件到7Z失败: {}", entry.disk.display()))?;
        }
    }

    sz_writer.finish().context("完成7Z写入失败")?;

    Ok(())
}
