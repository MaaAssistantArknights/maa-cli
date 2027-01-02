# maa-fs 设计

## 1. 文件的可见性

[调用契约](SPEC.md)按目标路径的可见性区分两种写入方式。读者随时可能打开的路径通过 [atomic](src/atomic.rs) 发布。调用方独占的新目录可以直接使用[根模块](src/lib.rs)的 `reuse`，等整个目录准备好后再对读者开放。

## 2. 原子发布

`write` 和 `write_from` 分别用 `write_all` 和 `io::copy` 填充文件。`copy` 打开源文件后调用 `write_from`。三者共用 `write_with` 的替换逻辑，因此复制内容时也沿用目标路径的权限规则。

`write_with` 和 `create_new_with` 通过内部枚举 `WriteMode` 选择发布方式，共用 `write_with_inner` 的准备过程。

1. `Replace` 通过 `resolve_symlink` 找到最终目标，`CreateNew` 直接使用传入的路径。
2. 在目标旁创建 `NamedTempFile`，让重命名留在同一文件系统内。Unix 上创建时指定常规文件权限，替换已有文件时再复制目标的权限位。
3. 调用 `fill` 并执行 `sync_all`，成功后关闭临时文件。此时内容已完整写入，目标路径仍未改变。
4. `Replace` 使用 `fs::rename`，这样在 Windows 上也能替换允许删除共享的打开文件。`CreateNew` 使用 `persist_noclobber`，将目标是否空闲的判断留到发布时，避免覆盖填充期间由其他写者创建的文件。

## 3. 文件复用

`reuse` 先用 `symlink_metadata` 筛选普通文件，避免把链接本身复制到新目录。随后按平台选择复用方式。

- macOS 先检查目标不存在，再用 `std::fs::copy` 让 APFS 有机会执行写时复制。此前在 APFS 上的快照测试中，克隆快于逐个创建硬链接。
- 其他平台优先创建硬链接。目标已存在时直接报错，其他链接错误可回退到 `File::create_new` 和流式复制，并复制权限。

硬链接共享权限，因此 `reuse` 不设置执行位。需要独立调整权限的文件应单独写入，再调用 `make_executable`。
