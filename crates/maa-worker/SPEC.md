# maa-worker 规范

`maa-worker` 在子进程里运行 MaaCore。上层可以用它连接设备、运行任务，也可以随时放弃它，重新开始。设计见 [DESIGN.md](DESIGN.md)。

文中 MaaCore 的行为依据 `206c9f591` 的源码。

## 1. 范围

一个 `Worker` = 一个子进程 = 一份加载好的 MaaCore + 一个实例 + 一台设备。

| 归 `maa-worker` 管 | 归上层管 |
| --- | --- |
| 加载 MaaCore，查询它的版本 | 选择 MaaCore 和资源，提供它们的路径 |
| 启动、关闭、强制结束子进程 | 什么时候启动，空闲多久后关闭 |
| 连接设备 | 什么时候重新连接，启动和停止 Waydroid、PlayCover |
| 检查任务的参数，开始、停止一个任务 | 账号和任务的顺序，失败后跳过什么 |
| 判断任务真正结束 | 任务算成功还是失败，汇总掉落 |
| 原样转发 MaaCore 的消息 | 显示日志，发送上报 |
| 锁住正在使用的 MaaCore 和资源 | 保证一台设备同时只有一个程序控制 |

## 2. 保证

1. 每次 `start` 成功，都会有且只有一个 `Finished`。例外是中途 `shutdown`、`kill`、Worker 失效，或者任务一直停不下来。
2. `Finished` 之后，不会再有属于那个任务的消息。
3. 事件的顺序就是 MaaCore 发出的顺序。
4. 任务参数和 MaaCore 的消息保留原文，不会解析后重新生成。
5. `shutdown`、`kill`、`core_version` 或失败的 `launch` 返回时，子进程已经退出。
6. 父进程不论怎样消失，子进程都会马上退出，即使 MaaCore 卡住。
7. 子进程崩溃前已经完整写出的消息都能读到。

第 5、6 条只管子进程自己。MaaCore 已经启动的 adb 命令还会执行完，所以 `kill` 之后，最后一次点击仍可能生效。

## 3. 操作

```rust
struct CoreSpec {
    library: PathBuf,         // MaaCore 的动态库
    resources: Vec<PathBuf>,  // 按加载顺序，每个目录里要有 resource 目录
    ocr: Option<OcrDevice>,   // None 表示由 MaaCore 选择
    locks: Vec<PathBuf>,      // 上面这些文件的锁，见第 6 节
}

let version = launcher.core_version(&core.library).await?;
let (worker, events) = launcher.launch(&core, &user_dir).await?;
```

`CoreSpec` 里任何一项变了，都要换一个 Worker。`user_dir` 是 MaaCore 写日志和缓存的目录，两个 Worker 不能同时用同一个。

`launch` 返回 `Worker` 和 `Events`：前者发操作，后者收事件，可以同时使用。同时只能有一个操作。

| 操作 | 作用 | 任务运行中 | 时限 |
| --- | --- | --- | --- |
| `core_version` | 在一个临时的子进程里加载动态库，返回版本，子进程随即退出 | | 启动 10 秒，总共 70 秒 |
| `launch` | 启动子进程，加载 MaaCore 和资源，不碰设备 | | 启动 10 秒，总共 70 秒 |
| `version` | 正在使用的 MaaCore 的版本，马上返回 | 可以 | |
| `connect` | 连接设备，已经连着的也从头再连 | `Busy` | 150 秒 |
| `check` | 让 MaaCore 检查任务参数，不需要连接 | `Busy` | 30 秒 |
| `start` | 开始一个任务 | `Busy` | 30 秒 |
| `stop` | 请求停止任务 | 可以 | 30 秒 |
| `set_deployment_with_pause` | 部署干员时是否暂停 | `Busy` | 30 秒 |
| `screenshot` | 截一张新图，1280 × 720 | `Busy` | 30 秒 |
| `click` | 点击截图上的一个像素 | `Busy` | 150 秒 |
| `shutdown` | 正常关闭，中止还在运行的任务 | 可以 | 30 秒 |
| `kill` | 强制结束 | 可以 | 没有 |

- `start`、`screenshot` 和 `click` 要先连接，否则返回 `NotConnected`。
- `connect` 即使失败，原来的连接也没有了。没有单独的断开操作，不再用设备就 `shutdown`。
- `check` 会真的创建一遍任务再删掉。个别任务会因此改掉 MaaCore 的全局设置，例如先用 `SingleStep` 设置关卡 A，再 `check` 关卡 B，之后的动作就会用 B。
- 同时只能运行一个任务，不能先排好几个。
- `stop` 返回时任务还没有停下，要等 `Finished`。
- `set_deployment_with_pause` 会一直有效，触控方式为 `adb` 和 `MacPlayTools` 时没有作用。
- `click` 超出截图范围时返回 `OutsideFrame`。
- 任何操作都不会关闭 ADB 服务，因为它是整台电脑共用的。

### 错误

| 错误 | 含义 |
| --- | --- |
| `Rejected` | 操作没有成功，Worker 还能用 |
| `Lost` | Worker 不能再用，之后的操作都返回同一个错误，要重新 `launch` |

`launch` 失败时没有 Worker，不论哪一类都要重新 `launch`。

**操作发出后没等到结果就放弃，子进程会马上被杀掉，Worker 不能再用。** 超时也一样。取消连接就是这样做的，因为 MaaCore 不能取消它。要取消正在运行的任务，用 `stop`。

## 4. 事件

`Events::recv` 返回 MaaCore 的消息（`Message`）或任务的结束（`Finished`）。子进程退出并且读完后，返回 `None`。

### 转发哪些消息

| 消息 | 处理 |
| --- | --- |
| 有任务编号（`taskid`）的 | 只转发正在运行的任务的 |
| 没有编号，或编号为 0 的 | 转发，看不出属于谁，只能用来显示 |
| `ReportRequest` 和未知类型 | 转发 |
| `AsyncCallInfo`、`Destroyed` | 不转发 |

`StartUp` 的子任务没有编号。作业文件有错时，MaaCore 也用没有编号的消息说明原因，它可能在 `check` 返回之后才到。

### 任务什么时候结束

MaaCore 不再运行，并且最后一条消息已经到达，就发出 `Finished`。

取消任务或 MaaCore 内部出错时，可能没有最后一条消息。这时等半秒，处理完已经收到的消息后发出 `Finished`，更晚才到的消息会被丢掉。

### 连接断开

`Finished` 里的 `connected`：

- **`false`：** MaaCore 报告过断开，或者分辨率变了，必须重新连接。
- **`true`：** 只表示 MaaCore 没有报告过断开，不代表设备还能用。

**MaaCore 只有通过 ADB 连接时才报告断开。** PlayCover 断开后，任务只会失败。所以有任务失败时，不能只凭 `connected` 判断连接还在。

通过 ADB 连接时，MaaCore 重连 5 次都失败后才报告断开，但任务不会停下。所以 Worker 收到报告就停止任务。

连接是否成功只看 `connect` 的结果。找不到指定的连接配置时，MaaCore 会先发出 `ConnectFailed` 的消息，再改用通用配置继续连接。

## 5. 上层要遵守的

- 父进程和子进程必须是同一个版本的同一个程序，否则 `launch` 会失败。
- 程序以 Worker 的参数启动时，在主线程里马上调用 `serve`，之前不能向 stdout 写任何内容。之后写到 stdout 的内容都会出现在 stderr。
- 一次操作的参数不能超过 32 MiB，否则 Worker 会失效。
- 一直读 `Events`，直到返回 `None`。它不限长度，不读就会一直占内存。
- 读到上一个任务的 `Finished` 后，再 `start` 下一个。否则可能把上一个的 `Finished` 当成下一个的。
- `stop` 之后等太久就 `kill`，建议 60 秒。
- 不要把 `ReportRequest` 写进日志，里面有用户 ID。
- `launch` 和 `core_version` 返回之前，自己锁住用到的快照，见第 6 节。

| 要做的事 | 怎么做 |
| --- | --- |
| 依次跑两个账号 | 先 `check` 全部任务，再逐个 `start` |
| 关闭游戏 | `start` 一个 `CloseDown`，参数里要写客户端类型，它不会用连接时的那个 |
| 隔了一段时间再用 | 先 `screenshot`，失败就重新连接 |
| 重启了 Waydroid，或要换触控方式 | 重新连接 |
| 要换资源或 MaaCore | `shutdown`，再 `launch` |

重新连接可以用同一个 Worker，也可以换一个。**出错以后建议换一个**：它只多花大约 0.2 秒，而 MaaCore 自己不一定能从错误中恢复。

## 6. 锁

**快照**是某个版本的 MaaCore 或资源所在的目录。更新时新建一个，旧的等没人用了再删除。

子进程用共享锁锁住 `CoreSpec::locks` 里的文件，表示这些快照正在使用，直到它退出。文件不存在，或者正被独占，说明快照正在被删除，`launch` 返回 `VersionRemoved`。Windows 在进程退出后不一定马上放开锁，删除快照时遇到占用，留到下次即可。

子进程打开文件和加锁之间有一个空档，快照可能刚好在这时被删掉，所以上层要自己先用共享锁锁住它们，等 `launch` 返回后再放开。不能用独占锁，否则子进程会当作快照正在被删除。`core_version` 的子进程不加锁，也由上层锁住，直到它返回。

**设备锁由上层持有**，这个 crate 不管。上层被强制结束时，设备锁先放开，子进程随后马上退出。新的程序要先加载 MaaCore 才会碰设备，那时旧的子进程通常已经退出，但这不是绝对的，例如它刚好被系统暂停。
