//! 端到端验证: include 白名单能覆盖 .gitignore 忽略规则
use std::fs;
use std::io::Write;
use tempfile::tempdir;
use ztr_lib::config::Config;
use ztr_lib::ignore_rules::IgnoreRules;

#[test]
fn e2e_include_overrides_gitignore() -> anyhow::Result<()> {
    let dir = tempdir()?;
    let base = dir.path();
    fs::create_dir_all(base.join("logs"))?;
    fs::write(base.join("a.txt"), "a")?;
    fs::write(base.join("secret.key"), "secret")?;
    fs::write(base.join("logs/keep.txt"), "keep")?;
    fs::write(base.join("logs/app.log"), "log")?;
    let mut gi = fs::File::create(base.join(".gitignore"))?;
    writeln!(gi, "secret.key")?;
    writeln!(gi, "logs/")?;
    writeln!(gi, "*.log")?;
    let mut toml_f = fs::File::create(base.join("ztr.toml"))?;
    writeln!(
        toml_f,
        "format = \"zip\"\nignore_file = \"./.gitignore\"\ninclude = [\"secret.key\", \"logs/keep.txt\"]"
    )?;

    let config = Config::load(base.join("ztr.toml"))?;
    // ignore_file 相对路径必须基于配置文件所在目录解析，即使 cwd 不同
    let gi_content = config.resolved_ignore_file_content.clone();
    assert_eq!(gi_content.as_deref(), Some("secret.key\nlogs/\n*.log\n"));

    let rules = IgnoreRules::new(&config.get_ignore_rules(), &config.get_include_patterns(), base)?;
    assert!(!rules.should_ignore(&base.join("a.txt"), false));
    assert!(!rules.should_ignore(&base.join("secret.key"), false), "include 应覆盖 .gitignore");
    assert!(!rules.should_ignore(&base.join("logs/keep.txt"), false), "include 应覆盖 logs/ 目录忽略");
    assert!(rules.should_ignore(&base.join("logs/app.log"), false), "*.log 仍应被忽略");
    Ok(())
}
