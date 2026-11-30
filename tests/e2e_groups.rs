//! "拣中药" 多组打包模式的端到端测试:
//! 验证每个 [[group]] 从不同来源目录采集文件，并按 name 前缀挂到 zip 内目的录。

use std::fs;
use std::io::Read;

use tempfile::tempdir;
use zip::ZipArchive;

use ztr_lib::compressor::{self, ArchiveEntry};
use ztr_lib::config::Config;
use ztr_lib::ignore_rules::IgnoreRules;

#[test]
fn e2e_group_mode_zip_layout() -> anyhow::Result<()> {
    let root = tempdir()?;
    let root = root.path();

    // 两个来源目录，路径互不相干
    let src_a = root.join("srcs").join("proj_a");
    let src_b = root.join("elsewhere").join("proj_b");
    fs::create_dir_all(src_a.join("sub"))?;
    fs::create_dir_all(&src_b)?;

    fs::write(src_a.join("main.rs"), "fn main() {}")?;
    fs::write(src_a.join("sub").join("util.rs"), "pub fn u() {}")?;
    fs::write(src_a.join("junk.log"), "log")?; // 应被全局 ignore 兜底规则忽略
    fs::write(src_b.join("README.md"), "# b")?;
    fs::write(src_b.join("secret.txt"), "x")?; // 组级 ignore 应忽略

    let config_file = root.join("pack.ztr.toml");
    let config_dir_str = root.to_string_lossy().replace('\\', "/");
    let toml_content = format!(
        r#"
format = "zip"
output_name = "bundle"
ignore = ["*.log"]

[[group]]
to_zip = "A项目代码"
from_dir_base = "{c}/srcs/proj_a"
ignore = ["target/"]

[[group]]
to_zip = "B项目文档"
from_dir_base = "{c}/elsewhere/proj_b"
ignore = ["secret.txt"]
"#,
        c = config_dir_str
    );
    fs::write(&config_file, &toml_content)?;

    let config = Config::load(&config_file)?;
    assert_eq!(config.groups.len(), 2);

    let config_dir = root;
    let mut entries: Vec<ArchiveEntry> = Vec::new();
    for group in &config.groups {
        let group_base = config.resolve_group_base(group, config_dir);
        assert!(group_base.is_dir(), "来源目录应存在: {}", group_base.display());

        let all_files: Vec<_> = walkdir::WalkDir::new(&group_base)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file())
            .map(|e| e.path().to_path_buf())
            .collect();
        let rules = IgnoreRules::new(
            &config.get_group_ignore_rules(group),
            &config.get_group_include_patterns(group),
            &group_base,
        )?;
        for file in rules.filter_files(all_files.into_iter())? {
            entries.push(ArchiveEntry::with_prefix(&group.to_zip, &group_base, &file)?);
        }
    }

    let out_dir = root.join("out");
    fs::create_dir(&out_dir)?;
    let out_path = compressor::compress_directory(&config, entries, &out_dir)?;
    assert!(out_path.is_file());

    // 校验 zip 内目录结构
    let mut zip = ZipArchive::new(fs::File::open(&out_path)?)?;
    let mut names: Vec<String> = (0..zip.len())
        .map(|i| zip.by_index(i).unwrap().name().to_string())
        .collect();
    names.sort();

    let expected = [
        "A项目代码/main.rs",
        "A项目代码/sub/util.rs",
        "B项目文档/README.md",
    ];
    assert_eq!(names, expected, "zip 内应为自定义骨架结构");

    // 抽查内容正确性
    let mut f = zip.by_name("A项目代码/sub/util.rs")?;
    let mut content = String::new();
    f.read_to_string(&mut content)?;
    assert_eq!(content, "pub fn u() {}");

    Ok(())
}

#[test]
fn e2e_prefix_leaves_single_mode_untouched() -> anyhow::Result<()> {
    // 无前缀的单目录模式: 归档路径 = 相对 base_dir 的路径
    let root = tempdir()?;
    let root = root.path();
    let base = root.join("src");
    fs::create_dir_all(&base)?;
    fs::write(base.join("a.txt"), "1")?;

    let config_path = root.join("ztr.toml");
    fs::write(&config_path, "format = \"zip\"\n")?;
    let config = Config::load(&config_path)?;
    let entry = ArchiveEntry::from_disk(&base, &base.join("a.txt"))?;
    assert_eq!(entry.arc, "a.txt");

    let prefixed = ArchiveEntry::with_prefix("A项目", &base, &base.join("a.txt"))?;
    assert_eq!(prefixed.arc, "A项目/a.txt");
    Ok(())
}
