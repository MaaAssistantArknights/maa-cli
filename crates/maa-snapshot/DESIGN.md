# maa-snapshot 设计

调用顺序、读者的使用期限和失败时的保证见[快照契约](SPEC.md)。本文说明这些保证如何通过目录、文件锁和索引实现。

## 1. 职责与组成

`maa-snapshot` 按调用方指定的路径和内容构建一个新的只读目录，尽可能复用已有文件，再安全地切换当前指向。它无需知道文件的下载渠道、所属组件或发行版本。用同一组路径和内容构建快照，无论能否复用，读者看到的文件集合都应相同。

[根模块](src/lib.rs) 管理目录和锁，[index](src/index.rs) 定义文件内容接口并读取索引。单文件替换和复用交给 [maa-fs](../maa-fs/DESIGN.md)。

| 类型 | 持有的状态 | 生命周期 |
| --- | --- | --- |
| `Store` | 根目录路径 | `Store::new(root)` 只保存路径，`root()` 返回它。构造时不访问磁盘 |
| `Snapshot` | 名称、路径、共享锁、`OnceLock<Option<Index>>` | 打开后独立持有目录，不借用 Store |
| `Writer<'a>` | 借用的 Store、独占锁、`TempDir`、索引写缓冲区和失败标记 | `create()` 一次取得锁并建目录，`publish(self, name)` 消耗写者 |
| `Blob`、`ObjectId` | 内容提供者和对应的文件标识 | 先取得标识，只在需要写入时消耗内容提供者 |
| `Index` | 从文件标识到相对路径的映射 | 只读快照首次查询时创建，随快照释放 |

## 2. 目录与当前指向

`Store` 将已发布的只读目录放在 `snapshots/` 下，纯文本文件 `current` 保存当前目录名。调用方通过 `writer.publish(name)` 命名快照，之后可以用 `snapshot.name()` 取回该名称。Store 不解释名称的业务含义，也不另存来源或版本字段。

读写时都要检查名称是合法的单个路径组件，拒绝空串、`.`、`..` 和包含路径分隔符等非法输入。前缀 `.tmp-` 保留给构建中的临时目录。

例如调用方发布 `6.24.0` 后，`current` 保存新名称，已有读者仍可读取 `snapshots/6.23.0/`。

```text
core/
├── current
├── update.lock
└── snapshots/
    ├── 6.23.0/
    │   ├── usage.lock
    │   ├── files.index
    │   ├── lib/
    │   └── resource/
    └── 6.24.0/
        ├── usage.lock
        ├── files.index
        ├── lib/
        └── resource/
```

## 3. 并发读写

打开 Store 不加锁。每个 Store 使用两层跨进程文件锁，分别保护当前指向和具体的快照目录。

| 锁文件 | 共享锁 | 独占锁 |
| --- | --- | --- |
| Store 的 `update.lock` | `store.current()` 在读取指向和打开快照期间持有 | Writer 从创建到发布或释放期间持有，`store.gc()` 在回收期间持有 |
| 快照目录的 `usage.lock` | 每个 `Snapshot` 在整个存活期间持有 | 修复或回收前尝试取得，遇到读者时不等待 |

`store.current()` 先取得 Store 共享锁，读取 `current`，再取得目标目录的共享锁，随后释放 Store 共享锁。已有读者只持有目录锁，可以在 Writer 构建和发布期间继续读取原目录。跨进程移交时，接收方应在原持有者释放前取得同一目录的共享锁。

Writer 或 GC 持有 Store 独占锁时，新调用的 `store.current()`、`store.create()` 和 `store.gc()` 都要等待。Writer 通过 `writer.current()` 复核当前指向，避免调用 `store.current()` 重复申请同一把锁。

## 4. 发布与回收

Writer 在 `snapshots/` 下创建临时目录，确保发布时能在同一文件系统内重命名。每次写入前先设置失败标记。普通文件写入或复用成功且索引记录已追加，或符号链接创建成功后，Writer 才清除标记。这样即使调用方捕获写入错误，Writer 仍会拒绝发布残缺的目录。

调用方检查新目录后调用 `writer.publish(name)`。Writer 先刷新索引并将目录移到最终位置，再原子替换 `current`。普通更新在切换前失败时，原有 `current` 保持不变。未发布的 Writer 在释放时清理临时目录。

若同名目录已经存在，Writer 在写锁内检查当前指向和该目录的使用锁。只有既非当前快照又没有读者的同名目录才可删除重建。例如进程在重命名目录之后、切换 `current` 之前退出，重试时可以使用同一名称。

发布后的回收沿用 Writer 已持有的 Store 独占锁。GC 扫描 `snapshots/`，跳过当前目录和仍有读者的目录，只回收能确认无人使用的其他目录。进程异常退出留下的目录也按同一规则处理，无需判断它是否写完。

快照目录由 Store 统一管理，快照发布后内容保持不变。若外部修改权限导致旧目录无法删除，GC 不尝试改回权限或强制删除。发布和单独调用 `store.gc()` 共用回收逻辑，只有发布路径会将切换后的回收错误记为警告。

## 5. 路径与符号链接

条目路径必须是非空的相对路径，不能占用根目录下的 `usage.lock` 和 `files.index`。Writer 逐层创建缺失的父目录，拒绝经符号链接写入。所有目标只能创建一次，避免后续写入改动已经复用的文件或让索引指向错误内容。

`symlink(path, target)` 立即创建链接，目标可以稍后写入。相对目标可以先通过 `..` 回到已检查过的父目录，不能越出根目录。进入新的具名组件后不再接受 `..`，因为该组件本身可能是链接。链接不参与普通文件复用。

## 6. 文件写入与复用

`maa-snapshot` 使用 `gix_hash::ObjectId`，统一采用 Git Blob 的 SHA-1 OID。归档字节通过 `gix-object` 按 Git Blob 格式计算，Git 树条目可以直接提供已有的 Blob OID。Writer 只用单个文件的 Blob OID 查找相同内容。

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

字节切片和 CLI 封装的惰性 Git Blob 都能作为写入来源。Writer 先取得 OID，只按顺序查询调用方通过 `sources` 传入的已发布快照。所有来源都未命中时，Writer 创建文件并调用 `write_to`。因此 Git 复用命中时无需从对象库加载 Blob 内容。归档通常先读取选中的文件才能知道 OID，命中时省去的是重新写入。

## 7. 索引格式与加载

每个快照都有自己的 `files.index`，包括从 Git 创建的快照。索引覆盖通过 Writer 安装的全部普通文件，无需按 `lib/` 和 `resource/` 拆分。查询已发布的快照也无需访问 Git 仓库。

Writer 用 `BufWriter<File>` 顺序写入 `files.index`。每成功写入或复用一个普通文件，就依次追加 20 字节的原始 OID、相对于快照根目录的 UTF-8 路径和一个 NUL 字节。不同路径即使 OID 相同也各占一条记录。发布前必须成功执行 `flush()`，无需重新遍历文件或序列化整张表。

只读快照在第一次调用 `snapshot.index()` 时加载整份索引，构建并缓存从 OID 到相对路径的 `HashMap<ObjectId, PathBuf>`。OID 是唯一的查询键。同一 OID 对应多个路径时，内存中只保留一个路径，即使这些路径分属 `lib/` 和 `resource/`。索引缺失或加载失败时缓存 `None`，快照仍可正常读取。候选路径必须指向快照内的普通文件，没有可用候选时继续查询下一个来源。

Writer 不维护内存索引，也不从正在构建的快照内部复用文件。例如 `a.json` 和 `b.json` 内容相同且首次出现时，两个文件分别写入。下次更新时，两个目标路径都可以复用上一份快照中的同一个文件。这样构建期间只需顺序追加索引，不必为新快照额外保留整张表。

复用依赖已发布文件保持不可变。对于 Git 中只改名的文件，树条目和索引就足以确定复用来源，无需重新散列旧文件。

## 8. 旧布局

新旧布局共用 `maa-snapshot` 的读锁、写锁和目录回收逻辑。

1. `store.current()` 和 `writer.current()` 优先读取 `current`，仅当文件不存在时读取 `current.json` 的 `directory` 字段，打开 `versions/<directory>/`。若 `info` 是字符串，就将它用作快照名称，否则沿用目录名。Store 无需解析旧记录中的版本对象。
2. 无需更新时继续使用旧目录，保留原有记录。缺少 `files.index` 的旧快照仍可读取，只跳过文件复用。
3. 普通更新成功切换 `current` 后，Store 在同一把写锁内删除 `current.json` 并扫描 `versions/`。GC 跳过仍有读者的目录，回收无人使用的目录，包括缺少 `usage.lock` 的遗留目录。`versions/` 清空后一起删除。发布前失败时旧记录和目录保持不变。
