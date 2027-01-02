# maa-installer 设计

## 1. 模块与状态

[调用契约](SPEC.md)把下载、校验与归档读取分开。下载器输出受锁保护的路径，归档读取器也可以直接打开本地文件。这样读取器无需依赖 HTTP 客户端，下载器也无需了解归档结构或安装布局。

| 模块 | 主要类型和入口 | 状态归属 |
| --- | --- | --- |
| [download](src/download/mod.rs) | `download`、`download_with_etag`、`remove_cached_file`、`Download` | `Download` 持有目标路径和文件锁，`path()` 借出路径 |
| [verify](src/verify.rs) | `Verifier`、`SizeVerifier`、`DigestVerifier<D>` | 每次传输拥有独立的校验状态 |
| [extract](src/extract.rs) | `Archive`、`Entries`、`Entry`、`EntryKind` | 归档拥有读取器，条目按需借用它 |
| [error](src/error.rs) | `Result<T>`、`Error`、`ErrorKind`、`WithDesc` | 错误保留类别、可选说明和底层错误 |

## 2. 下载与清理的互斥

锁存放在目标旁的 `<dest>.download.lock` 中。正文会在发布时被替换，独立的锁文件使发布前后的读写者仍能锁住同一个对象。`Download` 同时保存路径和锁句柄，使使用期限覆盖下载结束后的文件读取。

`remove_cached_file` 从 `.partial`、`.partial.etag` 或 `.etag` 路径推导出同一把目标锁，在持有独占锁时删除指定文件和闲置锁文件。清理可能发生在另一进程打开锁文件和取得锁之间，因此 `lock_file` 取得锁后用 `same_file::Handle` 核对路径仍指向所持有的文件。

## 3. 安装包续传

安装包在传输期间逐块写入 `.partial`。旁边的 `.partial.etag` 保存请求 URL 的 SHA-256 摘要和强 ETag。摘要将 ETag 限定在原 URL 下，同时避免把签名 URL 写入磁盘。重新开始下载时先截断旧数据，再保存新标识，避免中断后把旧前缀与新响应关联起来。

1. `request` 请求 `identity` 编码，让本地字节偏移与远端表示一致。已有前缀且标识可用时，发送 `Range` 和 `If-Range`。
2. `valid_range` 检查 `206` 的 ETag、起始偏移、结束位置和响应长度。只有响应从已有前缀末尾连续覆盖到文件末尾时才追加。无效的 `206` 或 `416` 会触发完整请求，服务端直接返回 `200` 时复用该响应从头写入。
3. 续传时校验器先读入已有前缀。每个新数据块只需写入一次，同时更新校验器和进度。元组校验器把同一块字节交给两个成员，长度和摘要可以在同一轮传输中校验。
4. 写完后检查已知长度并调用 `verify`。长度或内容不匹配时删除无效的临时文件，校验成功后用重命名发布完整文件。

## 4. 小文件缓存

[条件请求](src/download/etag.rs)跟踪会变化的远端内容。这里使用 ETag 判断本地正文能否继续使用，安装包续传则用强 ETag 判断两段数据能否拼接。

检查间隔以 `.etag` 文件的修改时间为准。命中新鲜缓存只需共享锁，否则释放共享锁，在独占锁下重新读取可用的 ETag 并设置 `If-None-Match`。收到有效的 `304` 时尝试刷新检查时间。收到 `200` 时先收齐正文，再通过 [maa-fs](../maa-fs/SPEC.md) 原子写入，最后更新 ETag 或清理旧标识。网络中断不会把半份响应写进缓存。

## 5. 借用归档的条目

`Archive` 持有 `Reader`，`Entries` 持有借用它的 `Cursor`。ZIP 按目录序号打开文件，TAR 按流顺序推进，压缩 TAR 在流外套一层 `GzDecoder`。两种格式都通过 `next_entry(&mut self)` 将条目的生命周期绑定到本次游标借用，防止同时持有多个共享底层读取器的条目。

```rust
let mut archive = Archive::open(path)?;
let mut entries = archive.entries()?;
while let Some(mut entry) = entries.next_entry()? {
    if entry.kind() == EntryKind::File && entry.path() == wanted {
        io::copy(&mut entry, &mut output)?;
        break;
    }
}
```

普通文件正文由 `Contents::File` 按需读取。跳过 TAR.GZ 条目仍需推进解压流，无需保存整个文件。TAR 链接目标来自条目头，ZIP 链接目标存放在数据流中，因此构造 ZIP 符号链接条目时会限长读取目标，供 `link_target()` 直接借用。
