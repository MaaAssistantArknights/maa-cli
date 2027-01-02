# maa-cli 设计

## 1. 职责与组成

`maa-cli` 是命令行程序。它把用户命令和配置转换成安装、更新、执行和清理操作，向用户展示进度与结果。这个 crate 的接口是命令及其可观察行为。下文列出程序内部的入口，重点说明安装结果如何交给任务使用。

| 模块 | 关键类型或入口 | 职责 |
| --- | --- | --- |
| [main](src/main.rs)、[command](src/command.rs) | `Cli`、`Command`、`main` | 解析参数、检查配置并分派子命令 |
| [context](src/context.rs) | `AppContext` | 提供目录、批处理模式、延迟加载的配置和 HTTP 客户端 |
| [installer](src/installer/mod.rs) | `update_resources`、`create_snapshot`、`extract` | 编排后端、映射归档条目、检查发布依据 |
| [run](src/run/mod.rs) | `CommonArgs`、`Runner`、`Files` | 加载任务与配置，解析安装路径，生成运行计划并提交 |
| [daemon](src/daemon.rs)、[worker](src/worker.rs) | `serve`、`connect`、`launcher`、`block_on` | 管理本机服务连接，启动加载 MaaCore 的进程，驱动异步命令 |
| [cleanup](src/cleanup.rs) | `cleanup` | 按清理目标调用相应的缓存或目录清理操作 |

## 2. 安装模块的主要接口

| 入口 | 输入与结果 |
| --- | --- |
| [maa_core::install](src/installer/maa_core.rs) | `Mode::Install { force }` 或 `Mode::Update` 和渠道参数，安装到 Core Store |
| [maa_cli::update](src/installer/maa_cli.rs) | 当前程序版本、渠道和强制标志，校验并替换可执行文件 |
| [core_files::CoreFiles::find](src/installer/core_files.rs) | 返回持有快照的 `Installed` 或使用外部路径的 `External`，提供库路径、资源目录和版本查询 |
| [resource::installed](src/installer/resource.rs) | 取得当前 MaaResource 快照，未安装时返回 `None` |
| `update_resources(cx, is_auto)` | 并发更新 [热更新文件](src/installer/hot_update.rs) 和 MaaResource。手动检查和任务启动前的自动检查共用该入口 |
| [modavd::extras](src/installer/modavd.rs) | 按主机平台选择预设的 SHA-256，按需下载并原子复制截图扩展，无法使用时允许回退到 ADB |

`manifest<T>` 读取 [maa-version](../maa-version/DESIGN.md) 定义的清单。`package` 检查文件名，只对 GitHub Release 下载地址应用代理配置，传入校验器和进度条并取得 [Download](../maa-installer/DESIGN.md)。CLI 使用完安装包后再删除已成功安装的包，失败时不把遗留的完整文件当作下载缓存。MirrorChyan 下载到单独的临时目录。

`extract` 先用映射函数筛选条目和计算相对路径，再读取选中的普通文件。MaaCore 在 Windows 上仅选择根目录的 DLL 和 `resource/`。各语言的 `*.resources.dll` 位于不同子目录，不能平铺到同一个库目录。其他平台保留带版本号的动态库及其相对链接。MirrorChyan 只安装 `resource/` 下的普通文件。

## 3. 版本判断与更新检查

MaaCore 和 MaaResource 各有一个 Store。Git 和 MirrorChyan 共用 MaaResource 的 Store。CLI 从 Store 取得当前快照，由本次选用的后端按自己的规则检查更新，无需识别上一次使用的后端。

- MaaCore 将 `snapshot.name()` 解析为发行版本，与清单中的版本比较。
- Git 用本次获取的提交 OID 构造目标名称 `git-<提交 OID>`。若与 `snapshot.name()` 相同，继续使用当前快照。否则从该提交的 `resource` 子树构建新快照。
- MirrorChyan 比较当前快照中 `resource/version.json` 的 `last_updated` 与远端 `version_name`。两者相同就继续使用当前快照，即使目录名是 `git-<提交 OID>`。本地版本不可用或与远端不同则下载全量包。发布前必须核对新目录中的 `last_updated` 与远端一致。`version_number` 只用于命名新目录，例如 `mirrorchyan-381`。

MirrorChyan 每次检查只请求一次 `/latest`，将 `current_version` 留空以请求全量包。是否下载取决于上述版本判断。是否能复用某个文件取决于它的内容和可用索引。即使无法确定本地版本，已有索引仍可用于复用。

## 4. 并发、发布与修复

CLI 允许并发检查和下载，不持有覆盖整个安装流程的锁。并发更新可能重复检查或下载。若下载目标正忙或 Git 报告锁冲突，调用方可以稍后重试。

手动和自动更新共用同一入口。CLI 并发更新热更新文件和 MaaResource，等待双方结束后再返回。两者独立生效，一方失败不会取消另一方。Git 获取、导出和快照发布在 Tokio 阻塞线程池中执行，避免阻塞单线程运行时上的 HTTP 下载。

CLI 先取得当前快照并检查更新。无需更新时，调用 `store.gc()` 回收闲置目录，不创建 Writer，也不修改当前指向。

确定需要写入后，CLI 先取得复用所需的来源快照，再调用 `store.create()`。取得 Store 独占锁后，通过 `writer.current()` 重新核对当前快照。若指向已发生变化，放弃基于旧快照的决定并提示重试。来源快照随安装操作结束而释放。发布时 GC 会跳过仍被持有的上一版，后续发布或确认无需更新时再回收无人使用的旧目录。

`maa install --force` 是离线修复。CLI 在下载前检查所有 MaaCore 快照是否无人使用。下载并核对安装包大小后，取得 Store 独占锁，再检查一次新旧布局的所有读者。仍有任务使用时直接报错。此时或下载校验失败时，旧安装保持不变。

修复无需解析原有记录。`writer.clear()` 先移除 `current.json`，再清除 `current` 和旧快照。CLI 随后从安装包重建，禁用所有来源的文件复用。清除后若解压、检查或发布失败，MaaCore 处于未安装状态，重新运行 `maa install` 即可。修复成功后按正常流程更新额外资源。

## 5. 资源后端和中断

[Git 后端](src/installer/resource/git.rs) 直接比较 [maa-git-fetch](../maa-git-fetch/DESIGN.md) 返回的提交 OID，仅在需要构建快照时读取资源树。即使两个提交的资源树相同，它们也有各自的快照名，文件仍可按 Blob OID 复用。`GitBlob` 持有借用仓库的对象 ID，实现 `Blob`。只有索引未命中时才读取文件内容。

[MirrorChyan 后端](src/installer/resource/mirrorchyan.rs) 把 `/latest` 的响应解析成 `Release`。自动和手动检查每次都查询远端版本。下载 URL 只在需要全量包时读取，错误输出不包含 CDK 或签名地址。API 请求成功和新目录通过校验是两个独立条件。

自动更新热更新文件失败时，CLI 警告并继续使用上次的文件。MaaResource 自动更新由 `resource.auto_update` 控制，更新失败按 `warn_on_update_failure` 决定是否只告警。普通错误不会取消另一项更新。若两项都返回错误，CLI 报告热更新文件的错误。

[signal](src/signal.rs) 在资源更新期间等待 Tokio 信号。收到第一次中断时请求有序停止，清理期间再次收到中断时退出。Git 在阻塞线程中运行，CLI 设置它的共享中断标志并等待返回，让它释放仓库锁。导出目录时也检查中断。

V2 任务提交和跟踪共用同一个等待信号的 future，跟踪期间收到中断会请求取消运行。同步的 V1 执行路径保留独立的信号处理。更新结束到任务提交之间的交互输入缺少持续的中断监听。同步等待快照锁或解压 MirrorChyan 归档时，单线程运行时也可能无法及时处理信号。

## 6. 运行与清理

[Files](src/run/files.rs) 在任务需要资源时取得安装目录，构造设备规格时将快照的锁路径交给 [maa-daemon](../maa-daemon/DESIGN.md)。接收方取得自己的共享锁后，CLI 才能释放快照。新任务可以看到新目录，旧任务继续使用原来的内容。daemon 保留空闲设备期间也可能持有目录锁。

裸仓库 `MaaResource.git` 用于增量获取。缓存丢失后，下次 `fetch` 重新创建仓库，已发布的快照仍可读取和复用。

`maa cleanup` 清理 `cli-cache` 时保留裸仓库，确认清理后由 CLI 尝试运行 `git --git-dir=<cache> -c gc.autoDetach=false gc --auto`。无论获取时选择哪个后端，缺少系统 Git 时跳过维护，维护失败时记录警告并继续清理其他项目。CLI 不对裸仓库额外加锁。并发 fetch 可能遇到 Git 自身的锁冲突。若获取或读取 Git 对象失败，CLI 放弃本次更新，保留当前快照。`maa-git-fetch` 不提供 GC 接口，`store.gc()` 只回收快照目录。
