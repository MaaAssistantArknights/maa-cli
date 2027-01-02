# maa-version 设计

## 1. 清单结构

[根模块](src/lib.rs)用 `VersionManifest<D>` 表达两种[发行清单](SPEC.md)共有的外层结构。调用方在反序列化之前已经知道清单种类，因此直接用 `D` 指定对应的 `Details`，无需给 JSON 添加类型标签。

`cli::Details` 用 `cli::Map` 重导出的 `BTreeMap` 按目标三元组索引安装包，生成清单时键的顺序也保持稳定。

```rust
let manifest: VersionManifest<cli::Details> = serde_json::from_reader(file)?;
let asset = manifest.details.assets.get(target);
```

`core::Details` 用 `Vec` 保留上游资产的排列顺序，方便调用方按文件名筛选。`mirrors` 通过 Serde 的 `default` 处理缺失值。

## 2. 版本与渠道

`deserialize_version` 只处理版本前缀，其余解析和比较交给 `semver::Version`。单独保留发布标签使调用方能按原文构造下载路径，无需从版本号反推标签。

`cli::Channel` 通过变体声明顺序派生排序，通过 Serde 别名读取旧配置。`Display` 复用 `as_str()`。命令行解析和配置 Schema 分别通过 `clap` 与 `schema` 特性启用，只读写清单的调用方无需引入这些依赖。
