# maa-git-fetch 设计

## 1. 职责与组成

这个 crate 把远端分支的最新提交取到本地裸仓库，返回可读取对象的仓库句柄和本次取得的提交 ID。调用方决定读取哪些路径、如何判断更新和何时回收缓存。获取过程中不创建工作树，也不依赖安装器或快照。

| 模块 | 关键类型与操作 |
| --- | --- |
| [根模块](src/lib.rs) | `Remote<'a>` 借用远端配置，`Backend` 选择实现，`fetch` 打开仓库、构造 refspec 并将结果解析到提交 |
| [builtin](src/builtin.rs) | 建立 gix 连接，配置 SSH 或 HTTP(S)，执行浅拉取 |
| [system](src/system.rs) | 启动系统 Git，从标准输出提取目标引用的新 OID，标准错误交给终端 |

## 2. 获取接口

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
    interrupt: &AtomicBool,
) -> Result<(gix::Repository, gix::ObjectId), Error>;
```

CLI 解析配置、展开密钥路径并选择缓存目录。默认使用内置的 `gix`，旧配置中的 `libgit2` 也映射到 `gix`。`maa-git-fetch` 只接收解析后的参数，不依赖 `maa-config`、`maa-dirs` 或 `maa-snapshot`。两个后端都获取指定分支或远端默认分支的最新提交，保持浅拉取深度为 1，不拉取标签。SSH 连接可使用 SSH Agent 或指定密钥，HTTPS 忽略 SSH 密钥。

- `Backend::Git` 调用 Git 2.41 或更高版本的 `git fetch --porcelain --verbose --no-write-fetch-head`，从目标引用对应的输出行读取新 OID。`--verbose` 确保引用未变化时也有输出。显式选择系统 Git 时，找不到可执行文件或命令执行失败都直接返回错误。
- `Backend::Gix` 直接使用内置的 gix 传输实现，从 `receive()` 返回的 `ref_map` 中读取对应远端的 OID。HTTP(S) 连接通过 `configure_client` 将 gix 解析出的代理及排除列表传给 reqwest。未指定代理时保留 reqwest 默认行为，显式空值禁用代理。在 Android 上通过 `maa_git_fetch::android_tls` 与 CLI 共享内置根证书配置。

## 3. 提交身份与缓存

两个后端都更新 `refs/maa/resource`，使最近一次拉取的提交可用于后续增量协商，并保持对象可达。每次调用直接从本次 fetch 的结果取得 OID。CLI 按该 OID 读取提交，无需重新解析共享引用或检出工作树。

```rust
let (repo, commit) = maa_git_fetch::fetch(cache, &remote, backend, interrupt)?;
let root = repo.find_commit(commit)?.tree()?;
```

`branch: None` 获取远端 `HEAD`，指定短分支名时先验证 `refs/heads/<branch>`。本地目录不存在时初始化裸仓库，已存在时打开并检查仓库类型。两个实现共用同一个 refspec，切换实现可以沿用缓存。缓存丢失只影响下次获取的数据量。

## 4. 中断与错误

`fetch` 是同步调用，异步调用方将它放在阻塞线程池中。调用方持有的 `AtomicBool` 通过 `receive` 传给 gix。收到取消请求后，gix 在下一次检查标志时返回，正常释放浅拉取期间持有的锁。正在阻塞的网络读取可能需要等到返回才能响应。系统 Git 由子进程自己响应终端信号。

`Error` 区分缓存访问、仓库类型、分支名、密钥路径、子进程启动、Git 退出状态、缺少目标 OID 和 gix 错误。库不删除其他进程的锁，也不在失败后切换后端。选择的分支不存在、并发获取争用同一把锁等情况交给调用方处理。
