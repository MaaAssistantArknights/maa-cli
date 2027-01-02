# maa-installer 规范

`maa-installer` 提供 HTTP 下载、内容校验和归档读取。三者可以独立使用。调用方决定要下载的版本、最终 URL、缓存位置和归档条目的去向。锁、续传和归档游标的实现见[设计](DESIGN.md)。

## 1. 下载与文件使用期限

`download` 模块的两个异步入口都借用调用方的 `reqwest::Client`。调用方须准备好目标目录，并为不同的缓存资源选择独立路径。下载器处理自身传输中断留下的文件，调用方不得自行改写下载中的数据和缓存标识。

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

成功时通过 `Download::path()` 取得文件路径。调用方在读取、解压和按需删除文件期间必须持有 `Download`。释放它会释放锁，文件仍留在磁盘上，除非调用方已将其删除。

同一目标允许多个读者同时命中检查间隔内的缓存。发起请求时需要独占目标，锁冲突立即返回 I/O 错误。不同目标可以并发下载。`remove_cached_file` 每次删除一个缓存文件或附属文件，目标正在使用时返回 `io::ErrorKind::WouldBlock`。

### 安装包

`download` 每次都发起请求。已有的完整目标文件不参与缓存判断。中断后再次请求相同 URL 时，若有可用的强 ETag 和未完成的数据，下载器会尝试续传。只有完整内容通过校验后才原子替换目标，失败时保留原有目标。

调用方负责 `indicatif::ProgressBar` 的样式、消息和生命周期。下载器更新已完成字节数和可知的总长度。静默下载可传入 `ProgressBar::hidden()`。

### 跟踪远端变化的小文件

`download_with_etag` 将响应正文读入内存。传入 `Some(interval)` 时，正文和 ETag 文件都存在且距上次检查不足指定间隔即可直接使用。传入 `None` 时每次都向远端检查。有可用的正文和 ETag 时使用条件请求。

收到有效的 `304` 时继续使用已有正文。`200` 先替换正文，再更新或移除 ETag。两次操作各自独立，更新 ETag 失败时正文可能已经改变。此接口不续传，也不要求预先知道文件摘要。

## 2. 内容校验

`verify::Verifier` 每次下载使用一个实例。`update(&mut self, data: &[u8])` 按文件顺序接收数据，续传时 `update_reader` 先读入已有前缀。`verify(self)` 消耗校验器并返回完整文件的校验结果。

| 校验器 | 输入与行为 |
| --- | --- |
| `SizeVerifier::new(expected)` | 预期字节数为 `u64` |
| `verify::digest::DigestVerifier<D>` | `new`、`from_slice`、`from_hex_str` 分别接受定长摘要、字节切片和十六进制字符串 |
| `(V1, V2)` | 同一份内容必须通过两项校验 |
| `()` | 跳过调用方指定的内容校验 |

## 3. 归档读取

`extract::Archive::open(path)` 按扩展名识别 `.zip`、`.tar`、`.tar.gz` 和 `.tgz`。`archive.entries()?` 返回顺序游标。流式 TAR 只能遍历一次。`entries.next_entry()?` 返回 `Option<Entry<'_>>`，到达末尾时返回 `None`。读取下一个条目前须结束对当前条目的借用，未读内容会跳过。

| `EntryKind` | `size()` | `Read` | `link_target()` |
| --- | --- | --- | --- |
| `File` | 解压后字节数 | 普通文件内容 | `None` |
| `Directory` | 0 | 空 | `None` |
| `Symlink` | 0 | 空 | 原始链接目标 |

`path()` 返回归档中的相对路径，`kind()` 返回条目类型。游标拒绝越出归档的路径和不支持的 TAR 条目，包括硬链接和设备文件。调用方负责筛选、映射和写入条目，并按映射后的位置验证符号链接目标。

## 4. 错误分类

`error::Error::kind()` 区分 `Io`、`Network`、`Extract`、`Verifier`、`Verify` 和 `Other`。预期摘要格式不合法属于 `Verifier`，下载内容不匹配属于 `Verify`。通过 `Read` 读取正文和调用 `remove_cached_file` 时直接返回标准 I/O 错误。
