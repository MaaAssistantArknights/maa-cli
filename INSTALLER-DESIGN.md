# 安装与更新设计

`maa update` 先检查并按需更新 MaaCore。这一步成功后，CLI 并发更新 MaaResource 和热更新文件。MaaCore 和 MaaResource 各自发布快照，热更新文件逐个替换。后续操作失败不会撤销已完成的更新。

## 阅读路径

1. 先读下文的职责边界和普通更新流程，再看 [CLI 设计](crates/maa-cli/DESIGN.md) 中各后端的更新判断。以 [MaaCore 安装](crates/maa-cli/src/installer/maa_core.rs) 为例，从 `install` 跟到 [`create_snapshot` 和 `extract`](crates/maa-cli/src/installer/mod.rs)，可以看到 CLI 何时取得写锁、如何选择文件。
2. 接着读[快照契约](crates/maa-snapshot/SPEC.md)，确认调用方可以依赖哪些保证。再对照[快照设计](crates/maa-snapshot/DESIGN.md) 和 [`Writer::write`、`Writer::publish`](crates/maa-snapshot/src/lib.rs)，了解文件如何复用、目录如何切换。
3. 最后看两个验证场景。[改名复用测试](crates/maa-cli/src/installer/resource/git.rs) 中的 `reuses_a_renamed_blob_without_loading_it_from_git` 验证复用命中时无需读取 Git Blob。[跨进程测试](crates/maa-snapshot/tests/other_process.rs) 验证发布后旧任务仍能读到原文件，直到读者退出才可回收。

## 1. 职责边界

同一份资源既可能随 MaaCore 安装包发布，也可能来自 Git 或 MirrorChyan。`maa-cli` 的更新后端判断是否需要更新，决定新目录中有哪些文件、放在哪里，以及哪些已有快照可供复用。

`maa-snapshot` 只负责按调用方指定的路径和内容构建新快照，尽可能复用已有文件，完成后安全地切换当前指向。它无需知道文件来自哪里，也不解释或比较版本。通过 Git 和 MirrorChyan 安装的资源发布后都是同一种 MaaResource 快照。

| 模块 | 职责 |
| --- | --- |
| [`maa-cli`](crates/maa-cli/DESIGN.md) | 选择渠道和平台、解释和比较版本、设置热更新文件的检查间隔、重写 GitHub 下载地址、映射路径、选择复用来源、验证安装结果、展示进度 |
| [`maa-version`](crates/maa-version/DESIGN.md) | 定义版本清单的数据结构 |
| [`maa-installer`](crates/maa-installer/DESIGN.md) | HTTP 下载、ETag 缓存、内容校验、归档读取 |
| [`maa-git-fetch`](crates/maa-git-fetch/DESIGN.md) | 初始化或复用裸仓库，通过系统 Git 或 gix 获取目标提交 |
| `maa-snapshot`（[契约](crates/maa-snapshot/SPEC.md) · [设计](crates/maa-snapshot/DESIGN.md)） | 写入快照、维护文件索引、复用文件、原子切换当前指向、保护读者、回收闲置目录 |
| [`maa-fs`](crates/maa-fs/DESIGN.md) | 原子文件操作、不可变文件复用、设置可执行权限 |

### 磁盘状态的处理边界

对于由 maa-cli 管理的文件和目录，安装器只负责处理 maa-cli 自身可能产生的状态，包括并发更新、写入失败、进程中断和旧版本遗留的状态。为异常状态增加处理逻辑前，应能说明哪一步操作会产生它。

安装器不为用户或其他程序自行改写文件、调整权限或改变目录结构等外部改动增加专门的检测、兼容或恢复逻辑。下载内容和归档路径仍按各自的规则校验。

## 2. 一次普通更新

1. CLI 打开当前快照，在 Store 写锁外查询版本清单或执行 Git fetch。当前后端按自己的规则判断是否需要更新，无需识别上次使用的后端。无需更新时调用 `store.gc()`，不创建 Writer。
2. 若需安装归档，CLI 在 Store 写锁外下载。HTTP 下载锁保护对应的安装包或缓存文件，Git 自己管理裸仓库的锁。不存在覆盖整个安装流程的全局锁。
3. CLI 先取得允许复用的快照，再创建目标 Writer。取得写锁后重新核对当前指向，避免用过期的检查结果覆盖另一个进程已经发布的快照。
4. CLI 逐个指定目标路径和内容。Writer 从空目录开始，优先从传入的快照复用内容相同的文件，再写入未命中的文件。索引缺失只影响复用，不影响读取和更新判断。
5. CLI 检查新目录，Writer 完成索引并原子切换 `current`。切换前失败时，已有安装保持不变。已有读者可以继续持有旧目录，最后一个读者释放后，后续 GC 才能回收它。

离线修复会在确认没有读者后清除旧安装，再独立重建。具体的版本判断和修复语义见 [CLI 设计](crates/maa-cli/DESIGN.md)。目录锁、旧布局和索引格式见 [快照设计](crates/maa-snapshot/DESIGN.md)。

## 3. 各组件的安装过程

| 场景 | 输入与选择 | 写入与发布 |
| --- | --- | --- |
| CLI 自更新 | 根据版本清单选择安装包，校验大小和 SHA-256，只读取 CLI 可执行文件 | 写入独立临时文件，按需设置可执行位，运行 `--version` 检查后替换自身 |
| MaaCore | 选择平台安装包，将库和基础资源分别映射到 `lib/`、`resource/` | 写入 Core Store 的新快照，确认核心库和 `resource/config.json` 存在后发布 |
| Git 资源更新 | 按 `maa_git_fetch::fetch` 返回的提交 OID 判断是否需要更新 | CLI 遍历该提交的 `resource` 子树，将惰性 Blob 交给资源 Store 的 Writer，完成后发布 |
| MirrorChyan 资源更新 | 查询包版本，按需下载完整 ZIP，只选择 `resource/` 下的普通文件 | 使用同一套归档读取和快照写入接口，核对 `resource/version.json` 后发布 |

例如同一个资源文件先随 MaaCore 发布，后来由 Git 更新并改名。CLI 将已持有的 Core 快照列入可用来源。Writer 用新树条目的 OID 在 Core 索引中找到旧路径，复用到新路径，再将新路径写入资源快照的索引。之后即使原 Core 快照被回收，资源快照中的文件仍然有效。

## 4. MirrorChyan 下载校验与增量更新 TODO

- [ ] 取得可用的 CDK 后，核对 `/latest` 返回的 `filesize` 和 `sha256` 的格式及返回条件。对全量包和增量包复用 `SizeVerifier` 和 `DigestVerifier<Sha256>`，校验失败时停止安装并保留当前快照。
- [ ] 取得可用的 CDK 后，用真实的旧版 MaaResource 验证[增量更新协议](https://github.com/MirrorChyan/docs/blob/main/2.%20自研客户端集成指南.md#增量更新)。将旧快照的 `last_updated` 作为 `current_version`，核对响应的 `update_type` 和增量包中的 `changes.json`。服务端仍可能返回全量包。
- [ ] 收到增量包时，顺序扫描旧快照的 `files.index`，按清单排除已删除和修改的路径，将其余文件及其 OID 复用到新快照。这样无需遍历目录，也能保留内容相同的多个路径。写入新增和修改的文件后，核对版本再发布。
- [ ] 对比同一目标版本的增量安装和全量安装结果，确认文件路径和内容一致。
