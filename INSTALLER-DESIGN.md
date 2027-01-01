# 安装与更新设计

本文说明安装、更新和快照管理的职责与并发约定。

## 1. 职责边界

同一份资源既可能随 MaaCore 安装包发布，也可能来自 Git 或 MirrorChyan。安装时，`maa-cli` 决定需要哪些文件、放在哪里、允许从哪里复用。归档和 Git 分别提供文件内容，快照统一负责按内容复用文件并发布整个目录。

| 模块 | 职责 |
| --- | --- |
| `maa-cli` | 选择渠道和平台、解释和比较版本、决定检查间隔、重写 GitHub 下载地址、映射路径、选择复用来源、验证安装结果、展示进度 |
| `maa-version` | 定义版本清单的数据结构 |
| `maa-installer` | HTTP 下载、ETag 缓存、内容校验、归档读取 |
| `maa-git-fetch` | 初始化或复用裸仓库，通过系统 Git 或 gix 获取目标提交 |
| `maa-snapshot` | 构建只读目录快照、切换当前指向、保护读者、兼容旧快照布局、回收闲置目录、维护文件索引和复用文件 |
| `maa-fs` | 原子文件操作、不可变文件复用、设置可执行权限 |

`maa-git-fetch` 和 `maa-installer` 是两个独立的 crate，都无需了解快照的目录布局。`maa-cli` 直接使用清单中的版本和安装包信息，`maa-installer` 不再要求调用方实现 `Manifest`、`Asset`，也不再提供编排安装流程的 `Installer`。

`maa-installer` 的公开模块为 `download`、`verify`、`extract` 和 `error`。下载、校验和归档读取沿用 `error` 中的 `Result`、`Error` 和 `ErrorKind`，调用方可以区分网络、文件读写、校验器构造、内容校验和归档读取错误。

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

两个下载函数在发起请求前独占目标文件旁的 `<dest>.download.lock`。目标正在使用时立即返回 I/O 错误，不同目标可以并发下载。两个函数都返回 `Download`，调用方在使用文件期间持有它。例如 CLI 读完版本清单再释放锁，安装包则在安装成功并删除文件后释放锁。下载过程不持有 Store 写锁。

`maa cleanup` 按文件调用 `remove_cached_file`。安装包、`.partial`、`.partial.etag` 和 `.etag` 都使用对应目标的下载锁。清理时跳过正在使用的文件，继续清理其他目标，包括热更新目录内的文件。删除闲置锁文件时仍持有该锁。下载方取得锁后核对文件身份，避免误用已被清理的旧锁。

### 安装包下载与断点续传

`download` 每次调用都发起下载，已有的 `dest` 不参与缓存判断。即使调用方提供了摘要，也不读取或校验已有的完整文件。是否需要下载安装包由 CLI 在检查更新时决定。

下载器以单个响应流写入 `.partial` 文件。传输中断时保留可续传的数据。`.partial.etag` 保存请求 URL 的 SHA-256 摘要和强 ETag。再次下载相同 URL 时用 `Range` 和 `If-Range` 请求余下部分。只有 `206` 的 ETag 一致且 `Content-Range` 从已有长度连续覆盖到文件末尾时才追加，否则重新获取完整文件。完整内容校验成功后原子替换 `dest`。校验失败时删除无效的 `.partial`，保留原有的 `dest`。

每次下载使用一份 `Verifier`。续传时用 `update_reader` 读取已有前缀并恢复校验状态，接收数据时逐块调用 `update`，最后调用 `verify(self)` 消耗校验器并返回结果。MaaCore 使用 `SizeVerifier`，CLI 自更新用元组组合 `SizeVerifier` 和 `DigestVerifier<Sha256>`。传入 `()` 时跳过内容校验，下载流程相同。

MaaCore 安装成功或 CLI 自更新成功后，调用方删除对应安装包。MirrorChyan 的安装包随临时目录清理。版本清单和热更新文件继续使用独立的 ETag 缓存。

断点续传自动生效。旧配置 `core.test_time` 和命令行 `--test-time` 仍可解析，设置值不影响下载。下载接口不提供镜像测速、并行分段或独立的 Builder。CLI 创建并结束 `indicatif::ProgressBar`，设置样式和显示名称。下载函数只更新总量和已完成字节数，静默调用可传入 `ProgressBar::hidden()`。进度消息和网络错误都应避免暴露签名 URL。

### 跟踪远端变化的小文件

`download_with_etag` 用于版本清单和热更新文件。正文与 `.etag` 文件都存在且仍在检查间隔内时直接返回。超过间隔后用已有的 ETag 发送 `If-None-Match`，缺少可用缓存时直接请求正文。`304` 只更新检查时间，`200` 将完整响应读入内存，原子替换正文，再更新 ETag 或清理失效的旧 ETag。两次文件操作各自原子，不能保证正文和 ETag 作为一对同时切换。

此路径无需断点续传、预先指定的内容摘要或字节级进度条。批量更新时，CLI 每完成一次文件检查就推进一次进度，命中本地缓存、收到 `304` 和下载成功都计入完成数。

## 3. 归档读取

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

归档读取器检查条目路径，拒绝 TAR 硬链接和设备等不支持的条目。CLI 选择条目并映射路径，Writer 检查相对路径、拒绝已有目标和符号链接父目录。MaaCore 归档中的相对符号链接可以先于目标创建，MirrorChyan 只选普通文件。

## 4. 快照生命周期

### 具名目录与当前指向

`maa-snapshot` 管理具名的只读目录。`Store` 将已发布的快照放在 `snapshots/` 下，纯文本文件 `current` 保存当前目录名。读写时都要检查名称是合法的单个路径组件，拒绝空串、`.`、`..` 和包含路径分隔符等非法输入。名称的业务含义由调用方解释，快照层不保存或解析版本信息。

CLI 直接用版本标签作为目录名。例如升级后 `current` 保存 `6.24.0`，旧任务仍可读取 `snapshots/6.23.0/`。只有构建中的临时目录使用随机名称，前缀 `.tmp-` 保留给这些目录。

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

### Store、Snapshot 与 Writer

`Snapshot` 持有名称、目录路径、共享锁和按需加载的索引。切换 `current` 不会改变已取得的 `Snapshot` 所指向的目录。

| 操作 | 行为 |
| --- | --- |
| `store.current()` | 返回 `Result<Option<Snapshot>>`。仅当 `current` 和 `current.json` 都不存在时返回 `None`，记录无效或指向缺失目录时报告错误 |
| `store.create()` | 取得 Store 独占锁，立即创建临时目录并返回 `Writer` |
| `Snapshot::open(path)` | 按路径打开已有快照，取得其 `usage.lock` 的共享锁 |
| `snapshot.name()` | 返回发布时指定的目录名。读取旧布局时优先使用字符串形式的 `info`，否则返回目录名 |
| `snapshot.path()` | 在持有快照期间访问其只读目录 |
| `snapshot.lock_path()` | 供 daemon 和 worker 接手目录锁 |
| `snapshot.index()` | 首次查询时加载文件索引，返回 `Option<&Index>` |
| `writer.current()` | 在已持有的 Store 独占锁下读取当前快照，供调用方复核更新决定 |
| `writer.path()` | 供调用方检查尚未发布的目录 |
| `writer.write(path, blob, sources)` | 写入或复用普通文件，成功后向索引追加一条记录 |
| `writer.symlink(path, target)` | 创建相对符号链接，不写入普通文件索引 |
| `writer.publish(name)` | 接收 `&str`，刷新索引写缓冲区，将临时目录发布为 `snapshots/<name>/`，原子更新 `current`，随后尝试回收旧目录 |
| `store.age()`、`store.confirm(checked)` | 查询检查间隔，在锁内核对指向、刷新时间并尝试回收 |
| `store.ensure_unused()`、`writer.ensure_unused()` | 在下载前和清除旧安装前检查已有快照是否仍在使用 |
| `writer.clear()` | 确认所有快照无人使用，移除 `current` 并清理旧目录，保留 Writer 的临时目录 |
| `store.gc()` | 独立回收非当前且无人使用的快照目录 |

### 并发读写

打开 Store 不加锁。每个 Store 使用两层跨进程文件锁，分别保护当前指向和具体的快照目录。

| 锁文件 | 共享锁 | 独占锁 |
| --- | --- | --- |
| Store 的 `update.lock` | `store.current()` 在读取指向和打开快照期间持有 | Writer 从创建到发布或释放期间持有，`store.gc()` 在回收期间持有 |
| 快照目录的 `usage.lock` | 每个 `Snapshot` 在整个存活期间持有 | 修复或回收前尝试取得，遇到读者时不等待 |

`store.current()` 先取得 Store 共享锁，读取 `current`，再取得目标目录的共享锁，随后释放 Store 共享锁。已有读者只持有目录锁，可以在 Writer 构建和发布期间继续读取原目录。跨进程移交时，接收方应在原持有者释放前取得同一目录的共享锁。

Writer 或 GC 持有 Store 独占锁时，新调用的 `store.current()`、`store.create()` 和 `store.gc()` 都要等待。Writer 通过 `writer.current()` 复核当前指向，避免调用 `store.current()` 重复申请同一把锁。

### 发布与回收

Writer 同时持有 Store 独占锁和新目录，无需调用方再创建或传递 `Staging`。普通更新在发布前的写入、索引生成或安装结果检查失败时，原有 `current` 保持不变。未发布的 Writer 在释放时清理新目录。

若同名目录是当前快照或仍有读者，发布返回 `AlreadyExists`，保留原有目录和指向。其余同名快照可在写锁内回收后重建。例如进程在重命名目录之后、切换 `current` 之前退出，重试时可以使用同一名称。Git 发布分支回退也遵守这条规则。写入失败的 Writer 不能发布。

发布后的回收沿用 Writer 已持有的 Store 独占锁。GC 扫描 `snapshots/`，跳过当前目录和仍有读者的目录，只回收能确认无人使用的其他目录。进程异常退出留下的目录也按同一规则处理，无需判断它是否写完。回收失败不会撤销已完成的切换。

## 5. 文件索引与复用

### 内容标识

`maa-snapshot` 使用 `gix_hash::ObjectId`，统一采用 Git Blob 的 SHA-1 OID。归档字节通过 `gix-object` 按 Git Blob 格式计算，Git 树条目可以直接提供已有的 Blob OID。资源树的 OID 用于判定版本，单个 Blob 的 OID 用于复用文件。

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

### 每个快照一份索引

每个快照都有自己的 `files.index`，包括从 Git 创建的快照。索引覆盖通过 Writer 安装的全部普通文件，无需按 `lib/` 和 `resource/` 拆分。查询已发布的快照也无需访问 Git 仓库。

Writer 用 `BufWriter<File>` 顺序写入 `files.index`。每成功写入或复用一个普通文件，就依次追加 20 字节的原始 OID、相对于快照根目录的 UTF-8 路径和一个 NUL 字节。不同路径即使 OID 相同也各占一条记录。两个归档条目映射到同一目标路径属于安装错误。即使内容相同或可复用，第二次写入也会失败，整个快照不能发布。发布前必须成功执行 `flush()`，无需重新遍历文件或序列化整张表。

只读快照在第一次调用 `snapshot.index()` 时加载整份索引，构建并缓存从 OID 到相对路径的 `HashMap<ObjectId, PathBuf>`。OID 是唯一的查询键。同一 OID 对应多个路径时，内存中只保留一个路径，即使这些路径分属 `lib/` 和 `resource/`。索引缺失或加载失败时缓存 `None`，快照仍可正常读取。候选路径必须指向快照内的普通文件，没有可用候选时继续查询下一个来源。

Writer 不维护内存索引，也不从正在构建的快照内部复用文件。例如 `a.json` 和 `b.json` 内容相同且首次出现时，两个文件分别写入。下次更新时，两个目标路径都可以复用上一份快照中的同一个文件。快照内部去重的额外收益仅限于来源快照中没有的重复内容，不值得为每次构建保留整张表。

### 来源选择与文件系统操作

CLI 指定允许复用的来源快照及其优先级。`lib/` 和 `resource/` 只决定安装位置，复用时不区分动态库和资源文件。只要内容相同、文件不可变且权限兼容，就可以跨目录、跨 Store 复用。

MaaCore 和 MaaResource 可以互相提供文件。CLI 在创建目标 Writer 前取得所有需要的来源快照，复用期间只持有各来源目录的共享锁。这样两个更新同时进行时，双方都无需在持有一个 Store 独占锁时再等待另一个 Store 的共享锁。

单文件原子操作位于 `maa_fs::atomic`。`maa_fs::reuse(src, dest)` 为不可变普通文件创建新的目标路径，不能覆盖已有目标。

- macOS 使用 `std::fs::copy`，利用 APFS 的写时复制。已有的 APFS 快照文件测试中，克隆比逐个创建硬链接更快。
- Linux 和 Windows 优先使用硬链接，无法建立硬链接时回退到复制。回退同样要遵守目标不存在的约束。

复用结果可能与来源共享 inode。调用方不能在复用后修改内容或权限。需要单独设置可执行位的文件由调用方独立写入，再调用 `maa_fs::make_executable`。快照接口不接收通用 Unix mode。

## 6. Git 提交获取与缓存维护

### `maa-git-fetch` 的公开接口

`maa-git-fetch` 将首次获取和后续增量更新统一为一次 `fetch` 调用。调用方传入裸仓库的缓存路径、远端信息和后端，取得可直接读取的 `gix::Repository` 和本次获取的提交 OID。仓库初始化方式和保存提交的本地引用名都由 crate 内部管理。

```rust
pub enum Backend {
    Git,
    Gix,
}

pub struct Remote<'a> {
    pub url: &'a str,
    pub branch: Option<&'a str>,
    pub ssh_key: Option<&'a Path>,
}

pub fn fetch(
    cache: &Path,
    remote: &Remote<'_>,
    backend: Backend,
) -> Result<(gix::Repository, gix::ObjectId)>;
```

CLI 解析配置、展开密钥路径并选择缓存目录。默认使用内置的 `gix`，旧配置中的 `libgit2` 也映射到 `gix`。`maa-git-fetch` 只接收解析后的参数，不依赖 `maa-config`、`maa-dirs` 或 `maa-snapshot`。两个后端都获取指定分支或远端默认分支的最新提交，保持浅拉取深度为 1，不拉取标签。SSH 连接可使用 SSH Agent 或指定密钥，HTTPS 忽略 SSH 密钥。

- `Backend::Git` 调用 Git 2.41 或更高版本的 `git fetch --porcelain --verbose --no-write-fetch-head`，从目标引用对应的输出行读取新 OID。`--verbose` 确保引用未变化时也有输出。显式选择系统 Git 时，找不到可执行文件或命令执行失败都直接返回错误。
- `Backend::Gix` 直接使用内置的 gix 传输实现，从 `receive()` 返回的 `ref_map` 中读取对应远端的 OID。HTTP(S) 连接通过 `configure_client` 将 gix 解析出的代理及排除列表传给 reqwest。未指定代理时保留 reqwest 默认行为，显式空值禁用代理。在 Android 上通过 `maa_git_fetch::android_tls` 与 CLI 共享内置根证书配置。

### 资源树与 Blob 读取

两个后端都更新 `refs/maa/resource`，使最近一次拉取的提交可用于后续增量协商，并保持对象可达。每次调用直接从本次 fetch 的结果取得 OID。CLI 按该 OID 读取提交，无需重新解析共享引用或检出工作树。

```rust
let (repo, commit) = maa_git_fetch::fetch(cache, &remote, backend)?;
let root = repo.find_commit(commit)?.tree()?;
```

CLI 在根树中选择 `resource` 子树，用子树 OID 判断资源是否变化。仅修改 README 等其他文件的提交不会触发快照重建。需要更新时，CLI 遍历子树并校验路径，将仓库引用和树条目中的 Blob OID 封装为实现 `maa_snapshot::Blob` 的类型。只有 `write_to` 需要读取对象内容。

### Git 缓存维护

裸仓库 `MaaResource.git` 用于增量获取。缓存丢失后，下次 `fetch` 重新创建仓库，已发布的快照仍可读取和复用。

`maa cleanup` 清理 `cli-cache` 时保留裸仓库，确认清理后由 CLI 尝试运行 `git --git-dir=<cache> -c gc.autoDetach=false gc --auto`。无论获取时选择哪个后端，缺少系统 Git 时跳过维护，维护失败时记录警告并继续清理其他项目。CLI 不对裸仓库额外加锁。并发 fetch 可能遇到 Git 自身的锁冲突。若获取或读取 Git 对象失败，CLI 放弃本次更新，保留当前快照。`maa-git-fetch` 不提供 GC 接口，`store.gc()` 只回收快照目录。

## 7. 安装流程

### 版本判断与更新检查

MaaCore 和 MaaResource 各有一个 Store。Git 和 MirrorChyan 共用 MaaResource 的 Store。各安装来源自行判断是否需要更新。

- MaaCore 将 `snapshot.name()` 解析为发行版本，与清单中的版本比较。
- Git 将 `resource` 子树的 OID 拼成 `git-<OID>`，与 `snapshot.name()` 直接比较。旧 Git 快照使用随机目录名，第一次更新时会重新发布。
- MirrorChyan 从本地 `resource/version.json` 读取 `last_updated`，与远端 `version_name` 比较。`version_number` 只用于命名新目录，例如 `mirror-381`。从 `git-<OID>` 切换时，即使时间戳相同也会重新安装。每次检查只请求一次 `/latest`，将 `current_version` 留空以请求全量包。

CLI 允许并发检查和下载，不持有覆盖整个安装流程的锁。并发更新可能重复检查或下载。若下载目标正忙或 Git 报告锁冲突，调用方可以稍后重试。

手动和自动更新共用同一入口。CLI 并发更新热更新文件和 MaaResource，等待双方结束后再返回。两者独立生效，一方失败不会取消另一方。Git 获取、导出和快照发布在 Tokio 阻塞线程池中执行，避免阻塞单线程运行时上的 HTTP 下载。

CLI 先取得当前快照并检查更新。无需更新时，调用 `store.confirm` 刷新检查时间并回收旧目录，不调用 `store.create()`。需要记录检查间隔时，CLI 用当前指向文件的修改时间表示最近一次成功发布或确认的时间。确认无需更新时，只刷新本次检查所依据的记录，不能把检查结果记到并发发布的新快照上。检查失败时不刷新时间。

确定需要写入后，CLI 先取得复用所需的来源快照，再调用 `store.create()`。取得 Store 独占锁后，通过 `writer.current()` 重新核对当前快照。若指向已发生变化，放弃基于旧快照的决定并提示重试。来源快照随安装操作结束而释放。发布时 GC 会跳过仍被持有的上一版，后续发布或确认无需更新时再回收无人使用的旧目录。

`maa install --force` 是离线修复。CLI 在下载前检查所有 MaaCore 快照是否无人使用。下载并核对安装包大小后，取得 Store 独占锁，再检查一次新旧布局的所有读者。仍有任务使用时直接报错。此时或下载校验失败时，旧安装保持不变。

修复无需解析原有记录。`writer.clear()` 先移除 `current.json`，再清除 `current` 和旧快照。CLI 随后从安装包重建，禁用所有来源的文件复用。清除后若解压、检查或发布失败，MaaCore 处于未安装状态，重新运行 `maa install` 即可。修复成功后按正常流程更新额外资源。

### 旧布局的读取与回收

新旧布局共用 `maa-snapshot` 的读锁、写锁和目录回收逻辑。

1. `store.current()` 和 `writer.current()` 优先读取 `current`，仅当文件不存在时读取 `current.json` 的 `directory` 字段，打开 `versions/<directory>/`。旧 MaaCore 记录中的字符串 `info` 用作快照名称。资源更新不解析旧记录里的版本对象。
2. 无需更新时继续使用旧目录，`store.confirm()` 刷新对应记录的修改时间。缺少 `files.index` 的旧快照仍可读取，只跳过文件复用。
3. 普通更新成功切换 `current` 后，Store 在同一把写锁内删除 `current.json` 并扫描 `versions/`。按 `usage.lock` 跳过有读者的目录，后续 GC 重试，目录清空后删除 `versions/`。发布前失败时旧记录和目录保持不变。

### 各组件的安装过程

| 场景 | 输入与选择 | 写入与发布 |
| --- | --- | --- |
| CLI 自更新 | 根据版本清单选择安装包，校验大小和 SHA-256，只读取 CLI 可执行文件 | 写入独立临时文件，按需设置可执行位，运行 `--version` 检查后替换自身 |
| MaaCore | 选择平台安装包，将库和基础资源分别映射到 `lib/`、`resource/` | 写入 Core Store 的新快照，确认核心库和 `resource/config.json` 存在后发布 |
| Git 资源更新 | 调用 `maa_git_fetch::fetch`，通过 gix 读取并比较 `resource` 子树 OID | CLI 遍历目标树，将惰性 Blob 交给资源 Store 的 Writer，完成后发布 |
| MirrorChyan 资源更新 | 查询包版本，按需下载完整 ZIP，只选择 `resource/` 下的普通文件 | 使用同一套归档读取和快照写入接口，核对 `resource/version.json` 后发布 |

例如同一个资源文件先随 MaaCore 发布，后来由 Git 更新并改名。CLI 将已持有的 Core 快照列入可用来源。Writer 用新树条目的 OID 在 Core 索引中找到旧路径，复用到新路径，再将新路径写入资源快照的索引。之后即使原 Core 快照被回收，资源快照中的文件仍然有效。

### TODO：MirrorChyan 下载校验与增量更新

- [ ] 取得可用的 CDK 后，核对 `/latest` 返回的 `filesize` 和 `sha256` 的格式及返回条件。对全量包和增量包复用 `SizeVerifier` 和 `DigestVerifier<Sha256>`，校验失败时停止安装并保留当前快照。
- [ ] 取得可用的 CDK 后，用真实的旧版 MaaResource 验证[增量更新协议](https://github.com/MirrorChyan/docs/blob/main/2.%20自研客户端集成指南.md#增量更新)。将旧快照的 `last_updated` 作为 `current_version`，核对响应的 `update_type` 和增量包中的 `changes.json`。服务端仍可能返回全量包。
- [ ] 收到增量包时，顺序扫描旧快照的 `files.index`，按清单排除已删除和修改的路径，将其余文件及其 OID 复用到新快照。这样无需遍历目录，也能保留内容相同的多个路径。写入新增和修改的文件后，核对版本再发布。
- [ ] 对比同一目标版本的增量安装和全量安装结果，确认文件路径和内容一致。
