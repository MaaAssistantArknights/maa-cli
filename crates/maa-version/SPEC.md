# maa-version 规范

`maa-version` 定义 maa-cli 和 MaaCore 发布清单的 Serde 数据模型。清单的生产者和消费者共享以下字段和渠道名称。类型组织与解析方式见[设计](DESIGN.md)。

## 1. 发行清单

| 类型 | 字段 | 用途 |
| --- | --- | --- |
| `VersionManifest<D>` | `version: semver::Version`、`details: D` | 共享发行版本的解析规则 |
| `cli::Details` | `tag: String`、`commit: String`、`assets: Map<String, cli::Asset>` | 以编译目标三元组为键查找 CLI 安装包 |
| `cli::Asset` | `name: String`、`size: u64`、`sha256sum: String` | 提供文件名、长度和十六进制摘要 |
| `core::Details` | `assets: Vec<core::Asset>` | 保留 MaaCore 清单中的资产列表，由调用方按文件名选择 |
| `core::Asset` | `name: String`、`size: u64`、`browser_download_url: String`、`mirrors: Vec<String>` | 保留下载地址和镜像列表，缺少 `mirrors` 时使用空列表 |

`VersionManifest<D>` 支持序列化和反序列化。读取 `version` 时接受一个可选的小写 `v` 前缀，其余部分必须是有效的语义化版本，否则整份清单解析失败。序列化时输出无前缀版本。`cli::Details::tag` 保留原文。

清单解析只检查字段结构和版本格式。调用方负责选择平台、判断是否更新、解析下载地址和校验资产内容。

## 2. CLI 发行渠道

`cli::Channel` 默认为 `Stable`，排序为 `Stable < Beta < Nightly`。`as_str()`、`Display` 和序列化使用规范名称，`index_file()` 返回清单文件名。

| 变体 | 规范名称 | 清单文件 |
| --- | --- | --- |
| `Stable` | `stable` | `stable.json` |
| `Beta` | `beta` | `beta.json` |
| `Nightly` | `nightly` | `nightly.json` |

Serde 还接受 `Stable`、`Beta` 和 `Nightly`。旧名称 `alpha`、`Alpha` 均解析为 `Nightly`。启用 `clap` 后命令行也接受 `alpha` 别名，启用 `schema` 后配置 Schema 包含所有 Serde 接受的名称。
