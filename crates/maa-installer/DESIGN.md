# maa-installer 设计

## 1. 职责与组成

`maa-installer` 提供 HTTP 下载、内容校验和归档读取。调用方选择版本与 URL，决定文件如何映射到目标路径、如何写入以及何时发布。下载和归档读取可以独立使用，例如调用方可以直接打开本地安装包。

| 模块 | 主要类型和入口 | 状态归属 |
| --- | --- | --- |
| [download](src/download/mod.rs) | `download`、`download_with_etag`、`remove_cached_file`、`Download` | `Download` 持有目标路径和文件锁，`path()` 借出路径 |
| [verify](src/verify.rs) | `Verifier`、`SizeVerifier`、`DigestVerifier<D>` | 每次传输拥有独立的校验状态 |
| [extract](src/extract.rs) | `Archive`、`Entries`、`Entry`、`EntryKind` | 归档拥有读取器，条目按需借用它 |
| [error](src/error.rs) | `Result<T>`、`Error`、`ErrorKind`、`WithDesc` | 错误保留类别、可选说明和底层错误 |

## 2. 下载与校验

`maa_installer::download` 提供两个函数，复用调用方的 `reqwest::Client`。调用方在发起下载前解析 GitHub Proxy 等配置，传入最终 URL。

```rust
pub async fn download(
    client: &Client,
    url: &str,
    dest: &Path,
    verifier: impl Verifier,
    progress: &ProgressBar,
) -> Result<Download>;

pub async fn download_with_etag(
    client: &Client,
    url: &str,
    dest: &Path,
    check_interval: Option<Duration>,
) -> Result<Download>;

pub fn remove_cached_file(path: &Path) -> io::Result<()>;
```

两个下载函数在发起请求前独占目标文件旁的 `<dest>.download.lock`。命中新鲜缓存时只持有共享锁，允许多个任务同时读取。锁冲突时立即返回 I/O 错误，不同目标可以并发下载。两个函数都返回 `Download`，调用方在使用文件期间持有它。例如 CLI 读完版本清单再释放锁，安装包则在安装成功并删除文件后释放锁。下载过程不持有 Store 写锁。

`maa cleanup` 按文件调用 `remove_cached_file`。安装包、`.partial`、`.partial.etag` 和 `.etag` 都使用对应目标的下载锁。清理时跳过正在使用的文件，继续清理其他目标，包括热更新目录内的文件。删除闲置锁文件时仍持有该锁。下载方取得锁后核对文件身份，避免误用已被清理的旧锁。

## 3. 安装包下载与断点续传

`download` 每次调用都发起下载，已有的 `dest` 不参与缓存判断。即使调用方提供了摘要，也不读取或校验已有的完整文件。是否需要下载安装包由 CLI 在检查更新时决定。

下载器以单个响应流写入 `.partial` 文件。传输中断时保留可续传的数据。`.partial.etag` 保存请求 URL 的 SHA-256 摘要和强 ETag。再次下载相同 URL 时用 `Range` 和 `If-Range` 请求余下部分。只有 `206` 的 ETag 一致且 `Content-Range` 从已有长度连续覆盖到文件末尾时才追加，否则重新获取完整文件。完整内容校验成功后原子替换 `dest`。校验失败时删除无效的 `.partial`，保留原有的 `dest`。

`Verifier` 的 `update(&mut self, data: &[u8])` 增量接收字节，`verify(self)` 返回校验结果。每次下载使用一份 `Verifier`。续传时用 `update_reader` 读取已有前缀并恢复校验状态，接收数据时逐块调用 `update`，最后调用 `verify(self)` 消耗校验器并返回结果。MaaCore 使用 `SizeVerifier`，CLI 自更新用元组组合 `SizeVerifier` 和 `DigestVerifier<Sha256>`。传入 `()` 时跳过内容校验，下载流程相同。

`SizeVerifier::new` 接受预期字节数。`verify::digest::DigestVerifier<D>` 通过 `new`、`from_slice` 或 `from_hex_str` 分别接受定长摘要、字节切片或十六进制字符串。元组把每个数据块交给两份校验器，无需重复读取文件。

断点续传自动生效。CLI 创建并结束 `indicatif::ProgressBar`，设置样式和显示名称。下载函数只更新总量和已完成字节数，静默调用可传入 `ProgressBar::hidden()`。进度消息和网络错误都应避免暴露签名 URL。

## 4. 跟踪远端变化的小文件

`download_with_etag` 用于版本清单和热更新文件。正文与 `.etag` 文件都存在且仍在检查间隔内时直接返回。超过间隔后用已有的 ETag 发送 `If-None-Match`，缺少可用缓存时直接请求正文。`304` 只更新检查时间，`200` 将完整响应读入内存，原子替换正文，再更新 ETag 或清理失效的旧 ETag。两次文件操作各自原子，不能保证正文和 ETag 作为一对同时切换。

此路径无需断点续传、预先指定的内容摘要或字节级进度条。批量更新时，CLI 每完成一次文件检查就推进一次进度，命中本地缓存、收到 `304` 和下载成功都计入完成数。

## 5. 归档读取

`maa_installer::extract` 统一读取 ZIP、TAR、TAR.GZ 和 TGZ。调用方逐个取得借用归档读取器的条目，先检查路径和类型，再决定是否读取内容。以 MirrorChyan 的资源包为例，CLI 可以在读取正文前跳过所有无关条目。

```rust
let mut archive = Archive::open(path)?;
let mut entries = archive.entries()?;
let mut data = Vec::new();
while let Some(mut entry) = entries.next_entry()? {
    if entry.kind() != EntryKind::File || !entry.path().starts_with("resource") {
        continue;
    }
    data.clear();
    entry.read_to_end(&mut data)?;
    writer.write(entry.path(), data.as_slice(), sources)?;
}
```

`Entry` 提供 `path()`、`kind()`、`size()` 和 `link_target()`。`EntryKind` 区分普通文件、目录和符号链接。普通文件实现 `Read`，调用方既可以用 `io::copy` 流式写入，也可以像上例一样只把当前文件读入内存以计算 OID。跳过 TAR.GZ 条目仍需推进解压流，但无需保存该条目的完整内容。

`Archive` 内部持有 ZIP 文件或流式 TAR 读取器。`Archive::entries()` 返回借用它的 `Entries`，`next_entry(&mut self)` 返回 `Result<Option<Entry<'_>>>`。ZIP 按目录中的序号打开文件，TAR 按流顺序推进。条目借用本次调用的游标，读完或放弃该条目后才能取得下一个，因此不能用允许同时持有多个条目的普通 `Iterator` 表达这个接口。

归档读取器检查条目路径，拒绝 TAR 硬链接和设备等不支持的条目。CLI 选择条目并映射路径，Writer 检查相对路径、拒绝已有目标和符号链接父目录。MaaCore 归档中的相对符号链接可以先于目标创建，MirrorChyan 只选普通文件。

## 6. 错误边界

`Error::kind()` 区分 `Io`、`Network`、`Extract`、`Verifier`、`Verify` 和 `Other`。例如预期摘要格式不合法属于 `Verifier`，传输完成后摘要不匹配属于 `Verify`。`WithDesc` 用于在返回错误时附加路径或操作说明。对含有凭据的请求，调用方只展示适合公开的诊断信息。
