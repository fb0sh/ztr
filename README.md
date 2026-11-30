# ZTR - 智能压缩工具

一个基于配置文件的智能压缩工具，支持多种压缩格式和灵活的文件取舍规则。核心特色是 **"拣中药"式多组打包**：手写 zip 内的目录骨架，再一一指定每个目录的内容从磁盘哪里抓取——配置文件放哪都行，跨盘搜集文件照方抓药。

## 🚀 功能特性

- **多格式支持**: ZIP、TAR.GZ、7Z 三种主流压缩格式
- **单目录模式**（传统）: 整棵目录树按原结构打包，gitignore 风格规则过滤
- **多组模式**（"拣中药"）: `[[group]]` 手写 zip 内目录骨架 + 各组独立指定磁盘来源与取舍规则
- **白名单强制包含**: `include` 命中的文件一定打包，任何 ignore 规则都压不过它
- **时间戳后缀**: 输出文件名可带时间模板，如 `_YYYYMMDDHHMM_备份`
- **进度显示**: 实时逐文件显示压缩进度（重定向到文件也能看到明细）
- **可复用库**: 核心功能封装为 Rust 库 `ztr_lib`

## 📦 安装

```bash
git clone <repository-url>
cd ztr
cargo build --release
```

编译产物: `target/release/ztr.exe` (Windows) / `target/release/ztr` (Linux/macOS)。

## 🛠️ 命令行用法

```bash
ztr                       # 无子命令: 读 ztr.toml 配置直接压缩（有 [[group]] 走多组模式）
ztr init                  # 在当前目录创建默认配置文件 ztr.toml
ztr show                  # 显示支持的压缩格式

ztr compress                              # 同 ztr（默认当前目录）
ztr compress -p 目录                       # 单目录模式: 压缩指定目录
ztr compress --ztrtoml 我的配置.ztrtoml    # 指定配置文件（长别名 --ztrtoml 等价于 --config）
ztr --ztrtoml 我的配置.ztrtoml            # 无子命令也可指定配置文件（推荐，F5/脚本友好）
```

## ⚙️ 配置文件

### 两种模式

| 模式 | 触发条件 | 行为 |
|------|----------|------|
| **单目录模式** | 配置里没有 `[[group]]` | 压缩扫描目录（当前目录或 `-p` 指定），按原结构打包 |
| **多组模式** | 配置里有 `[[group]]` | 逐组从各组来源采集文件，按 `to_zip` 前缀挂到 zip 内自定义骨架 |

### 路径解析基准（重要！）

| 路径项 | 相对谁解析 |
|--------|-----------|
| 组级 `from_dir_base`（相对路径时） | **配置文件所在目录** |
| 组级 `ignore_file`（如 `./.gitignore`） | 该组的 `from_dir_base` |
| 全局 `ignore_file` | **配置文件所在目录** |
| `output_name` 带路径时 | 直接使用；不带路径时输出到扫描目录（单目录模式）或**配置文件所在目录**（多组模式） |

> 所以 `.ztrtoml` 放任意位置都能用——它只是"药方"，无论从哪里启动 ztr，结果一致。

### 通配符语法

| 模式 | 说明 |
|------|------|
| `*` | 匹配任意字符，**不跨** `/`（如 `results*` 匹配目录名，`dir/*` 只含直接文件） |
| `**` | 跨任意层级（如 `dir/**` 收整棵子树，`**/*.svg` 收所有层级的 svg） |
| `?` | 单个字符 |
| `[abc]` | 字符集合 |
| `!` | 取反（ignore_file 文件里可用，后写的规则覆盖先写的） |

> 通配符匹配**区分大小写**（含 Windows），`Results` 和 `results` 是两个模式。

---

## 🥡 多组模式（"拣中药"打包）

### 一个能直接抄走的完整示例

```toml
# ========= 全局区 =========
format = "zip"                                 # zip / tar.gz / 7z
output_name = "C:/Users/Lusp/Desktop/tmp/bundle"  # 输出归档（可含路径，不带路径则输出到配置文件旁）
suffix_systime = "_YYYYMMDDHHMM_备份"           # 时间戳后缀（可省略）

# 全局兜底规则（各组未单独配置时生效；写了 [[group]] 时这些仍是"全局层"）
ignore = ["*.log", ".DS_Store"]
# ignore_file = "./.gitignore"                 # 全局忽略文件，相对配置文件所在目录

# ========= 组区（药方主体）=========
# 每组 = 一个来源基准 + 一个 zip 内目的录。组与组完全独立，可跨盘。

[[group]]
to_zip        = "所有项目/A项目/代码"          # ← 放到 zip 内哪里；支持任意层级 "N级/子级/孙级"
from_dir_base = "G:/back/share/sparrow/ss_eng" # ← 从磁盘哪个基准目录拿（绝对或相对配置文件）
ignore        = [".git/", "data/", "doc/", "scripts/"]   # 组级忽略规则
include       = [                              # 组级白名单：命中的必打包，优先级最高
    # 直接文件（相对 from_dir_base，不带基准目录前缀！）
    "Echo_Sentinel.dll",
    "hasp_windows_x64_30306.dll",
    "iNesting.exe",
    "nfp.data",
    # 某目录整棵子树
    "NestShare/**",
    # 深路径下只收 *.svg
    "a/b/c/d/*.svg",
]

[[group]]
to_zip        = "所有项目/B项目/文档"           # ← 多组可共享父级前缀（如 "所有项目/"），只要全路径不重复
from_dir_base = "D:/work/archive"              # 换个盘也行
ignore_file   = "./.gitignore"                 # 用来源目录自带的 .gitignore（相对 from_dir_base）
include       = ["results*/**", "manual/**/*.pdf"]

[[group]]
to_zip        = "临时文件"                     # ← 也可以只写一层，挂 zip 根目录，与多级组共存
from_dir_base = "素材库"                        # 相对路径 = 配置文件所在目录下的 素材库/
include       = ["**/*.svg"]                   # 所有层级的 svg
```

运行：

```bash
ztr --ztrtoml C:/Users/Lusp/Desktop/my-pack.ztrtoml
```

上述配置打出来的 zip 内结构（注意 `to_zip` 的多级前缀与共享父级）：

```
bundle_202611301430_备份.zip
└── 所有项目/                    ← 两组共享的父级前缀
    ├── A项目/
    │   └── 代码/
    │       ├── Echo_Sentinel.dll          ← 直接文件（相对 from_dir_base）
    │       ├── a/b/c/d/图1.svg            ← 深路径原样保留
    │       └── NestShare/...              ← 整棵子树
    └── B项目/
        └── 文档/
            ├── results_2026/...           ← results* 整棵子树
            └── manual/xxx.pdf
临时文件/                        ← 挂 zip 根目录的单层组
└── 素材1.svg
```

### 字段说明

| 字段 | 必填 | 说明 |
|------|------|------|
| `to_zip` | ✅ | zip 内目的录（归档前缀）。各组**不能重名**。分隔符统一为 `/`，首尾 `/`、`./` 自动清理 |
| `from_dir_base` | ✅ | 磁盘来源基准目录。绝对路径直接用；相对路径以**配置文件所在目录**为基准 |
| `ignore` | ❌ | 组级忽略规则。未配置时回退全局 `ignore` + 全局 `ignore_file` |
| `include` | ❌ | 组级白名单，**路径相对 from_dir_base**。未配置时回退全局 `include`；配置了则完全取代全局 |
| `ignore_file` | ❌ | 组级忽略文件，相对 `from_dir_base` 解析。文件不存在时静默跳过。**该文件本身不会被打包** |

### 规则合成顺序（文件里怎么排序都一样，这是内部固定顺序）

```
1. 组级 ignore 列表
2. 组级 ignore_file 内容（如 ./.gitignore）
3. 全局 ignore 列表
4. 全局 ignore_file 内容
        ↓ gitignore 语义：后面的规则可覆盖前面的（! 取反能"捞回"被忽略的）
5. include 白名单最后裁决：命中的文件绝对打包，任何规则压不过它
```

> 注意：`ignore = ["*"]` + `include = [...]` 是合法的"先忽略全部再拣选"写法，与只写 `include` 等价（白名单外本来就不打包）。

### 归档内路径 = `to_zip` + 相对 `from_dir_base` 的原始路径

```
from_dir_base = "ss_eng"，include = ["a/b/c/d/*.svg"]
        ↓
zip 内: SVG素材/a/b/c/d/图1.svg      ← a/b/c/d 结构原样保留
```

### 常用搭配速查

| 想要的效果 | include 写法 |
|-----------|-------------|
| 某目录整棵子树 | `"NestShare/**"` |
| 某目录的直接文件（不含子目录） | `"ss_eng根/*"` |
| 只收深路径下的 *.svg | `"a/b/c/d/*.svg"` |
| 所有层级的 *.svg | `"**/*.svg"` |
| results 开头的顶层子文件夹（整棵） | `"results*/**"` |
| results 开头子文件夹里的直接文件 | `"results*/*"` |
| 任意深度的 results* 文件夹 | `"**/results*/**"` |
| 散文件 + 散目录混选 | 列表里一行一条，命中任意一条即打包 |

### ⚠️ 注意事项

1. **include 不认绝对路径**：模式匹配的是"相对 `from_dir_base` 的路径"。要从别的盘拿文件，**再加一个 `[[group]]`**，把那个盘写进 `from_dir_base`。
2. **各组 `to_zip` 不能重名**：两组文件不能合流到同一个 zip 目录（未来可能放开）。
3. **白名单路径不带基准前缀**：`from_dir_base` 已经是 `ss_eng`，include 里就写 `"Echo_Sentinel.dll"`，不要再写 `"ss_eng/Echo_Sentinel.dll"`。
4. **`.gitignore` 不是自动生效的**：ztr 不主动读任何 `.gitignore`，必须显式写 `ignore_file`（组级或全局）才会读取。
5. **组级 `ignore_file` 指定的文件本身不入包**，避免把规则文件也打进归档。
6. **输出位置**：多组模式输出归档放在**配置文件所在目录**；想让 zip 去别处，在 `output_name` 里带路径。
7. **来源目录不存在会报错中止**（会提示组名和路径），配置前确认路径有效。

### 时间戳后缀 `suffix_systime`

支持紧凑 token（`YYYYMMDDHHMMSS`、`YYYYMMDDHHMM`、`YYYYMMDDHH`、`YYYYMMDD`、`YYYY`、`MM`、`DD`、`HH`，最长优先匹配）与 strftime 风格（`%Y %m %d %H %M %S`），其余字符原样保留：

```toml
suffix_systime = "_YYYYMMDDHHMM_代码+dxf"   # → _202611201446_代码+dxf
suffix_systime = "_%Y%m%d_%H%M%S"           # → _20261120_144630
```

---

## 📂 单目录模式（传统用法）

```toml
# ZTR 单目录模式配置文件

format = "zip"                       # zip / tar.gz / 7z
output_name = "my_archive"           # 可选，默认当前目录名

# 忽略规则列表 (gitignore 风格，与 ignore_file 内容合并)
ignore = [
    "target/",
    "data/",        # 目录名不带 / 前缀 = 任意深度都匹配；"/data/" 才锚定根目录
    "doc/",
    "docs/",
    "scripts/",
    "*.log",
    ".git/",
]

# 强制包含列表 (白名单，最高优先级)：被 ignore/.gitignore 忽略的文件也能打包
# `*` 不跨目录分隔符 → "目录名/*" 只含直接文件；"目录名/**" 收整棵子树
include = [
    "important.log",
    "doc/keep.txt",
]

# 忽略文件 (相对配置文件所在目录解析；文件不存在时静默跳过)
ignore_file = "./.gitignore"
```

运行方式：

```bash
ztr                        # 在配置所在目录运行
ztr compress -p 目标目录    # 压缩指定目录（配置仍读当前目录的 ztr.toml）
```

## 💡 典型场景示例

### 示例 1: "拣中药"——从多个项目抽代码合成一个交付包

见上文[多组模式完整示例](#🥡-多组模式拣中药打包)，复制改路径即用。

### 示例 2: 压缩 Rust 项目（排除编译产物）

```toml
format = "zip"
ignore = ["target/", "*.log"]
```

### 示例 3: 沿用 .gitignore 规则压缩 Node.js 项目

```toml
format = "zip"
output_name = "my-node-app"
ignore_file = "./.gitignore"
```

### 示例 4: 整个目录全部要，只排除少数东西

```toml
format = "tar.gz"
ignore = ["*.tmp", "Thumbs.db", "缓存/"]
```

## 🦀 作为 Rust 库使用

```rust
use std::path::PathBuf;
use walkdir::WalkDir;
use ztr_lib::compressor::{self, ArchiveEntry};
use ztr_lib::config::Config;
use ztr_lib::ignore_rules::IgnoreRules;

fn main() -> anyhow::Result<()> {
    let config_path = PathBuf::from("ztr.toml");
    let config = Config::load(&config_path)?;

    let base_dir = std::env::current_dir()?;
    let all_files: Vec<PathBuf> = WalkDir::new(&base_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.path().to_path_buf())
        .collect();

    let rules = IgnoreRules::new(
        &config.get_ignore_rules(),
        &config.get_include_patterns(),
        &base_dir,
    )?;
    let files = rules.filter_files(all_files.into_iter())?;

    // 条目 = 磁盘路径 + 归档内路径（可带分组前缀 ArchiveEntry::with_prefix）
    let entries = files
        .iter()
        .map(|f| ArchiveEntry::from_disk(&base_dir, f))
        .collect::<anyhow::Result<Vec<_>>>()?;
    compressor::compress_directory(&config, entries, &base_dir)?;
    Ok(())
}
```

更详细的库文档: `cargo doc --open`。

## 🔧 项目结构

```
ztr/
├── src/
│   ├── main.rs          # CLI 入口（单目录/多组模式分流）
│   ├── lib.rs           # 库入口
│   ├── config.rs        # 配置解析（含 [[group]]、时间戳后缀）
│   ├── compressor.rs    # 压缩实现（zip/tar.gz/7z，ArchiveEntry 归档路径映射）
│   └── ignore_rules.rs  # gitignore + 白名单规则
├── tests/
│   ├── e2e_whitelist.rs # 白名单端到端测试
│   └── e2e_groups.rs    # 多组模式端到端测试
├── Cargo.toml
├── ztr.toml             # 默认配置示例
└── README.md
```

### 依赖库

`clap` `serde` `toml` `zip` `tar` `flate2` `sevenz-rust` `ignore` `globset` `time` `indicatif` `anyhow` `walkdir`

## 📄 许可证

本项目采用 MIT 许可证。详见 [LICENSE](LICENSE) 文件。

## 🤝 贡献与反馈

欢迎提交 Issue 和 Pull Request！

---

**ZTR** - 照方抓药，一键打包！ 🎉
