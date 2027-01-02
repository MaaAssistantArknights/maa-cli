# maa-git-fetch 设计

## 1. 组成

[获取接口](SPEC.md)将仓库准备、网络传输和提交解析分开。只有传输和提取远端 OID 的方式随后端变化，调用方始终通过 gix 读取本地对象。

| 模块 | 关键类型与操作 |
| --- | --- |
| [根模块](src/lib.rs) | `Remote<'a>` 借用远端配置，`Backend` 选择实现，`fetch` 打开仓库、构造 refspec 并将结果解析到提交 |
| [builtin](src/builtin.rs) | 建立 gix 连接，配置 SSH 或 HTTP(S)，执行浅拉取 |
| [system](src/system.rs) | 启动系统 Git，从标准输出提取目标引用的新 OID，标准错误交给终端 |

## 2. 引用与提交身份

根模块将短分支名补为 `refs/heads/<branch>` 并验证，未指定分支时使用远端 `HEAD`。随后用 gix 打开或初始化裸仓库，向两个后端传入相同的 `+<source>:refs/maa/resource`。沿用已有缓存引用能保持最新提交可达，供下次协商增量时使用，也避免切换后端后多保留一份旧引用。

共享引用在两次操作之间可能移动。两个后端直接从本次传输结果提取 OID，根模块再用 `find_object(id)?.peel_to_commit()?` 取得提交。这样就无需在传输结束后重新读取共享引用，也不必为这两步另加一把锁。

## 3. 传输后端

### 内置 gix

`builtin::fetch` 通过 `remote_at` 建立连接，把调用方的中断标志传给 `receive`，从返回的 `ref_map` 找到本地目标引用对应的远端 OID。协作式中断使 gix 能沿正常错误路径释放浅拉取锁。

HTTP(S) 连接由 gix 解析 Git 配置，`configure_client` 将代理和排除列表传给 reqwest。没有指定代理时保留 reqwest 默认行为，显式空值禁用代理。Android 上由 `android_tls` 提供内置根证书配置。

### 系统 Git

`system::fetch` 执行 `git fetch --porcelain --verbose --no-write-fetch-head`。标准错误交给终端，标准输出按目标引用匹配并提取新 OID。`--verbose` 让引用未变化时也有输出，`--no-write-fetch-head` 避免额外写入共享的 `FETCH_HEAD`。子进程启动失败、非零退出和输出中缺少目标 OID 分别返回不同的错误。
