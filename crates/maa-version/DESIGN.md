# maa-version 设计

## 1. 职责

`maa-version` 定义 maa-cli 和 MaaCore 发布清单的 Serde 数据模型，供清单的生产者和消费者共享。调用方负责请求清单、选择平台、比较版本和校验下载结果。

## 2. 清单结构

[根模块](src/lib.rs) 提供 `VersionManifest<D>`。两种清单的外层字段一致，`details` 中的资产组织方式不同。用类型参数 `D` 保留各自的字段和查询方式，调用方在反序列化时就知道要读取哪种清单。

| 类型 | 字段 | 用途 |
| --- | --- | --- |
| `VersionManifest<D>` | `version: semver::Version`、`details: D` | 共享发行版本的解析规则 |
| `cli::Details` | `tag`、`commit`、`assets: Map<String, cli::Asset>` | 以编译目标三元组为键查找 CLI 安装包 |
| `cli::Asset` | `name`、`size: u64`、`sha256sum` | 提供文件名、长度和十六进制摘要 |
| `core::Details` | `assets: Vec<core::Asset>` | 保留 MaaCore 清单中的资产列表，由调用方按文件名选择 |
| `core::Asset` | `name`、`size: u64`、`browser_download_url`、`mirrors` | 保留下载地址和镜像列表，缺少 `mirrors` 时使用空列表 |

`cli::Map` 重导出 `BTreeMap`。清单支持 `Serialize` 和 `Deserialize`。读取 `version` 时先去掉可选的小写 `v` 前缀，再交给 `semver::Version::parse`。无法解析时整个清单读取失败。`tag` 保留发布方给出的原文，因此拼接下载路径时无需从解析后的版本反推标签。

## 3. 渠道 API

`cli::Channel` 只描述 maa-cli 的发行渠道。枚举按稳定性从高到低声明，默认值为 `Stable`。`as_str()` 和 `Display` 返回规范名称，`index_file()` 返回对应清单的文件名。

| 变体 | 规范名称 | 清单文件 |
| --- | --- | --- |
| `Stable` | `stable` | `stable.json` |
| `Beta` | `beta` | `beta.json` |
| `Nightly` | `nightly` | `nightly.json` |

Serde 接受旧渠道名 `alpha` 和已有的首字母大写写法，序列化统一输出规范名称。`clap` 特性提供命令行枚举，`schema` 特性提供配置 Schema。只读写清单的调用方无需启用这些特性。

## 4. 调用示例

```rust
let manifest: VersionManifest<cli::Details> = serde_json::from_reader(file)?;
let asset = manifest.details.assets.get(target);
```

MaaCore 调用方使用 `VersionManifest<core::Details>` 并遍历 `assets`。Git 资源树和 MirrorChyan 服务的更新规则由 [CLI 安装模块](../maa-cli/DESIGN.md) 处理。
