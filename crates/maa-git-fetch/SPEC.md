# maa-git-fetch 规范

`maa-git-fetch` 将远端分支的最新提交取到本地裸仓库。调用方选择后端和缓存路径，决定读取哪些对象、是否更新以及何时回收缓存。两个后端如何确定本次取得的提交见[设计](DESIGN.md)。

## 1. 获取接口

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

- `cache` 不存在时创建裸仓库，已存在时必须能作为裸仓库打开。两个后端可以共用同一缓存。
- `branch` 接受短分支名，`None` 表示远端 `HEAD`。每次只请求指定目标，浅拉取深度为 1，不拉取标签，不创建工作树。
- SSH 默认使用已有配置。指定私钥时，调用方传入已展开的 UTF-8 路径。`ssh_key` 对 HTTP(S) 没有作用。
- `Backend::Gix` 使用内置实现，`Backend::Git` 需要系统 Git 2.41 或更高版本。失败时不会自动切换后端。

## 2. 返回值与生命周期

成功时返回可直接读取对象的仓库句柄和**本次请求取得的提交 OID**。即使远端没有新提交，也返回该提交的 OID。后续拉取可能移动缓存中的引用，调用方应按返回的 OID 读取对象，并在使用期间保留缓存。

```rust
let (repo, commit) = maa_git_fetch::fetch(cache, &remote, backend, interrupt)?;
let root = repo.find_commit(commit)?.tree()?;
```

## 3. 中断与错误

`fetch` 是同步调用。内置后端在传输期间检查 `interrupt`，将其设为 `true` 可以请求取消。阻塞中的网络操作可能延迟响应。系统 Git 子进程自行响应信号，不读取此标志。

分支名或密钥路径无效、仓库无法初始化或打开、传输失败、无法解析目标提交时均返回 `Error`。并发操作同一仓库时，Git 自身的锁争用也可能导致获取失败。
