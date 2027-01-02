# maa-snapshot 规范

`Store` 管理一组只读快照和一个当前指向。调用方决定快照名称、内容和可供复用的来源。名称对 Store 没有版本或渠道含义。目录布局、文件索引格式和锁的实现见[设计](DESIGN.md)。

Store 管理的目录只允许通过快照接口写入。以下保证覆盖并发访问、操作失败、进程中断和旧版 Store 遗留的状态。调用方应保持已发布的快照不可变，Store 不负责修复外部改写的内容、权限或索引。

## 1. 读取与交接

- `Store::new(root)` 创建句柄，不访问磁盘。`store.current()` 返回 `Result<Option<Snapshot>>`。没有当前记录时返回 `Ok(None)`，记录无效或无法打开所指目录时返回错误。
- `snapshot.name()` 返回快照名称，`snapshot.path()` 返回只读目录。持有 `Snapshot` 期间，即使其他进程发布新快照或执行回收，读者仍能使用原目录。仅保存路径不能延长目录的生命周期。
- 跨进程交接时，原读者必须等接收方通过 `Snapshot::open(path)` 或对 `snapshot.lock_path()` 取得共享锁后，再释放自己的快照。
- `snapshot.index()` 返回 `Option<&Index>`。索引缺失或加载失败时返回 `None`，此快照仍可读取。索引为每个内容标识保留一个候选路径，不能用来枚举内容相同的所有文件。

## 2. 构建与复用

1. 调用方先取得需要的来源快照，再调用 `store.create()` 取得 `Writer` 和新的构建目录。持有 Writer 期间，对同一 Store 调用 `current()`、`create()`、`gc()` 或 `ensure_unused()` 都需等待。已有读者可以继续使用原快照。
2. 如果写入决定依赖先前观察到的当前快照，用 `writer.current()` 复核。此时再次调用同一 Store 的 `store.current()` 会等待自己释放写锁。
3. 用 `writer.write(path, blob, sources)` 写入普通文件，用 `writer.symlink(path, target)` 创建相对符号链接。条目使用相对路径，普通文件的路径还必须是有效的 UTF-8。不得经符号链接写入或占用根目录的 `usage.lock` 和 `files.index`。每个目标只能创建一次。链接目标可以稍后创建。
4. 来源可以跨 Store，按传入顺序查找。调用方不得修改复用文件的内容或权限，需要独立修改权限的文件应传入空的来源列表。
5. 通过 `writer.path()` 检查构建结果。新快照只包含本次写入的条目和管理文件，旧快照中未选中的文件不会自动保留。

### 普通文件的内容标识

```rust
pub trait Blob {
    fn id(&self) -> io::Result<ObjectId>;
    fn write_to(self, writer: &mut impl Write) -> io::Result<()>;
}

impl Writer<'_> {
    pub fn write(
        &mut self,
        path: &Path,
        blob: impl Blob,
        sources: &[&Snapshot],
    ) -> io::Result<()>;
}
```

`&[u8]` 已实现 `Blob`。自定义实现返回的 `ObjectId` 必须是 `write_to()` 所提供字节的 Git Blob SHA-1 OID。命中复用时不会调用 `write_to()`。调用方也可以通过 `index.get(&oid)` 查询文件在来源快照内的相对路径。

## 3. 发布与回收

`writer.publish(name)` 消耗 Writer。名称必须是合法的单个目录名，不能使用保留前缀 `.tmp-`。普通更新的结果如下。

| 场景 | 调用方可观察到的结果 |
| --- | --- |
| 发布成功 | 当前指向原子切换到完整的新快照，已取得的快照仍指向原目录 |
| `write` 或 `symlink` 失败 | 该 Writer 不能继续写入或发布 |
| 放弃 Writer 或切换前发布失败 | 当前指向保持不变，未完成的目录不会成为当前快照 |
| 同名目录是当前快照或仍有读者 | 返回 `AlreadyExists`，已有目录保持不变 |
| 发布成功后回收失败 | 发布仍成功，保留新的当前指向 |

`store.gc()` 只回收非当前且无人使用的目录，包括进程中断留下的构建目录。单独调用时，检查或删除失败会返回错误。

## 4. 离线清除

`store.ensure_unused()` 只检查当时是否存在读者。取得 Writer 后，`writer.clear()` 会调用 `writer.ensure_unused()` 再次检查所有快照。存在读者时返回 `WouldBlock`，保留安装。清除成功后只保留 Writer 的构建目录，直到再次发布前都没有当前快照。之后即使放弃 Writer，也不会恢复已清除的安装。
