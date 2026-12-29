# maa-worker 规范

`maa-worker` 在子进程中运行 MaaCore，用于连接设备和执行任务。子进程可以随时结束和更换。内部设计见 [DESIGN.md](DESIGN.md)。

MaaCore 的行为以 `206c9f591` 的源码为准。

## 1. 范围

一个 `Worker` 对应一个子进程。子进程中有一个 MaaCore 实例，用于一台设备。

| `maa-worker` 的职责 | 上层的职责 |
| --- | --- |
| 加载 MaaCore，查询其版本 | 选择 MaaCore 和资源，提供路径 |
| 启动、关闭和强制结束子进程 | 决定启动和关闭的时机 |
| 连接设备 | 决定何时重新连接，启动和停止 Waydroid、PlayCover |
| 检查任务参数，开始和停止单个任务 | 安排任务的执行顺序，处理失败 |
| 判断任务已经结束 | 判断任务的结果，汇总掉落等详情 |
| 校验回调归属，生成公开事件，单独交付上报请求 | 显示日志，发送上报 |
| 锁住正在使用的 MaaCore 和资源 | 保证一台设备只由一个程序控制 |

## 2. 保证

1. 每次成功的 `start` 对应且只对应一个 `Finished`。例外情况是中途调用 `shutdown` 或 `kill`、Worker 失效，以及任务始终没有停止。
2. `Finished` 之后不再有属于该任务的消息。
3. 事件的顺序与 MaaCore 发出的顺序一致。
4. 任务参数原样交给 MaaCore。回调原文仅在子进程中处理。
5. `shutdown`、`kill`、`core_version` 或失败的 `launch` 返回时，子进程已经退出。
6. 父进程以任何方式退出后，子进程立即退出，即使 MaaCore 正在阻塞。
7. 子进程崩溃前完整写出的消息都可以读取。

第 5、6 条只针对子进程本身。MaaCore 已经启动的 adb 命令会继续执行，因此 `kill` 之后，最后一次点击仍可能生效。

## 3. 操作

```rust
struct CoreSpec {
    library: PathBuf,         // MaaCore 的动态库
    resources: Vec<PathBuf>,  // 包含 resource 目录的目录，按加载顺序排列
    ocr: Option<OcrDevice>,   // None 表示由 MaaCore 选择
    locks: Vec<PathBuf>,      // 上述文件的锁，见第 6 节
}

let version = launcher.core_version(&core.library).await?;
let (worker, events) = launcher.launch(&core, &user_dir, report).await?;
```

`CoreSpec` 和 `Connection` 来自 [maa-run-types](../maa-run-types/SPEC.md) 的 `device` 功能。`CoreSpec` 的任何一项改变时，都需要更换 Worker。`user_dir` 是 MaaCore 存放日志和缓存的目录，不能由两个 Worker 同时使用。

`connect` 接收包含客户端类型和控制器的 `Connection`。调用方在连接前确定设备地址、模拟器实例编号和雷电进程 ID 等运行时参数。Worker 根据控制器设置 MaaCore 的触控方式、连接配置和额外参数。控制器及其增强功能是否可用取决于 MaaCore 的构建和运行环境。

`launch` 返回 `Worker` 和 `Events`，分别用于执行操作和接收事件，两者可以同时使用。同一时间只能执行一个操作。

| 操作 | 作用 | 任务运行期间 | 时限 |
| --- | --- | --- | --- |
| `core_version` | 在临时的子进程中加载动态库并返回版本 | | 启动 10 秒，总共 70 秒 |
| `launch` | 启动子进程，加载 MaaCore 和资源，不操作设备 | | 启动 10 秒，总共 70 秒 |
| `version` | 返回正在使用的 MaaCore 的版本 | 允许 | |
| `is_lost` | 返回 Worker 是否已经失效，例如 MaaCore 在空闲时崩溃 | 允许 | |
| `connect` | 连接设备，已连接时重新连接 | `Busy` | 150 秒 |
| `check` | 检查任务参数，不需要连接设备 | `Busy` | 30 秒 |
| `start` | 开始一个任务 | `Busy` | 30 秒 |
| `stop` | 请求停止任务 | 允许 | 30 秒 |
| `set_deployment_with_pause` | 设置部署干员时是否暂停 | `Busy` | 30 秒 |
| `screenshot` | 获取新的截图，尺寸为 1280 × 720 | `Busy` | 30 秒 |
| `click` | 点击截图上的一个像素 | `Busy` | 150 秒 |
| `shutdown` | 正常关闭，并中止正在运行的任务 | 允许 | 30 秒 |
| `kill` | 强制结束 | 允许 | 无 |

- 时限不包括关闭子进程的时间。`core_version` 和被拒绝的 `launch` 在返回前关闭子进程，最多再用 30 秒。
- `start`、`screenshot` 和 `click` 需要先连接设备，否则返回 `NotConnected`。
- `connect` 失败时，原有的连接也已断开。没有单独的断开操作。
- `check` 会实际创建任务再删除。`SingleStep` 等少数任务在创建时会修改 MaaCore 的全局设置，影响之后的任务。
- `stop` 返回时任务可能仍在运行，以 `Finished` 为准。
- `set_deployment_with_pause` 的设置持续有效，对触控方式 `adb` 和 `MacPlayTools` 不起作用。
- 调用方确保 `click` 的坐标在截图范围内。
- 任何操作都不会关闭 ADB 服务，因为整台电脑共用一个 ADB 服务。

### 错误

| 错误 | 含义 |
| --- | --- |
| `Rejected` | 操作未成功，Worker 可以继续使用 |
| `Lost` | Worker 已失效，之后的操作都返回同一错误，需要重新 `launch` |

`launch` 失败时不返回 Worker，两类错误都需要重新 `launch`。

操作的 future 在完成前被丢弃或操作超时后，子进程立即结束，Worker 失效。MaaCore 不支持取消连接，因此只能用这种方式取消。正在运行的任务应使用 `stop` 停止。

## 4. 事件

`Events::recv` 返回 `Message(maa_callback::Event)` 或任务结束事件 `Finished`。子进程退出并且所有事件读完后，返回 `None`。

### 回调归属和内容

| 回调 | 处理 |
| --- | --- |
| 编号属于当前任务 | 事件携带该任务的编号 |
| 没有编号，或编号为 0 | 事件不归属于特定任务 |
| 编号无效或属于其他任务 | 丢弃 |
| `AsyncCallInfo`、`Destroyed` | 仅在子进程内处理 |
| `ReportRequest` | 只交给 `launch` 指定的上报处理函数，不进入事件流 |

Worker 转发任务链事件、子任务错误和附加信息。对于 `ProcessTask`，只有步骤开始时才发出 `EventKind::Step`。普通作战和剿灭作战分别使用不同的按钮，Worker 将两者都识别为 `BattleStarted`。进入结算时发出 `BattleSettled`，战斗失败也可能进入结算。未知步骤保留名称，供诊断使用。

Worker 忽略子任务的完成和停止通知，以及 `StartUp` 自行处理的掉线弹窗。无法解析的 JSON 和无效的回调头会被丢弃。任务编号有效但必需的消息内容无法解码时，事件保留编号并标记为 `Malformed`。

事件携带 MaaCore 提供的设备标识、任务链和原因等字段。任务编号匹配时，Worker 用当前任务类型补全缺失的任务链名称。回调原文留在子进程内。

`StartUp` 的子任务没有编号。作业文件有错误时，MaaCore 通过没有编号的消息说明原因，该消息可能在 `check` 返回之后到达。

### 任务结束

MaaCore 不再运行任务，并且最后一条消息已经到达时，发出 `Finished`。取消任务或 MaaCore 内部出错时，可能没有最后一条消息。此时等待 0.5 秒后发出 `Finished`，更晚到达的消息不再转发。

### 连接断开

`Finished` 的 `connected` 字段表示连接的状态：

- **`false`：** MaaCore 报告了连接断开或分辨率改变，需要重新连接。
- **`true`：** MaaCore 没有报告连接断开，但不保证设备可用。

MaaCore 只有在通过 ADB 连接时才报告断开。PlayCover 断开后，任务只会失败。因此任务失败时，不能只根据 `connected` 判断连接是否有效。

通过 ADB 连接时，MaaCore 重连 5 次失败后报告断开，但不停止任务，此时由 Worker 停止任务。

连接是否成功以 `connect` 的结果为准。找不到指定的连接配置时，MaaCore 会先发出 `ConnectFailed` 消息，再使用通用配置继续连接。

`ConnectionInfo` 中的连接失败消息和 `connect` 失败时返回的错误保留问题类别、MaaCore 给出的失败原因和不受支持的屏幕尺寸。分辨率探测失败后又收到通用的连接失败提示时，错误保留更具体的探测失败原因。

## 5. 上层的责任

- 父进程和子进程可以使用不同版本的程序，但 Worker 协议版本必须相同。`launch` 在版本不同时返回错误。协议包括子进程的启动方式，更新后的程序必须仍能按原来的参数和环境启动。
- 程序以 Worker 的参数启动时，立即在主线程中调用 `serve`，在此之前不向 stdout 写入任何内容。之后写入 stdout 的内容会输出到 stderr。
- 一次操作的参数不超过 32 MiB，否则 Worker 失效。
- 持续读取 `Events`，直到返回 `None`。事件队列没有长度上限，未读取的事件会一直占用内存。
- 收到上一个任务的 `Finished` 后，再调用 `start` 开始下一个任务，否则无法区分 `Finished` 属于哪个任务。
- 任务在 `stop` 之后长时间没有停止时调用 `kill`，建议的时限为 60 秒。
- 出错后建议更换 Worker，而不是重新连接。更换只多约 0.2 秒，而 MaaCore 不一定能从错误中恢复。
- `CloseDown` 任务的参数中需要指定客户端类型，它不使用连接时的客户端类型。
- `launch` 的上报处理函数必须立即返回，耗时的操作应在后台完成。不需要上报时可以传入 `drop`。`ReportRequest` 可能包含用户 ID，不能写入日志。
- `launch` 和 `core_version` 返回之前，对使用的快照持有共享锁，见第 6 节。

## 6. 快照和锁

快照是某个版本的 MaaCore 或资源所在的目录。更新时创建新的快照，旧的快照在不再使用后删除。

子进程对 `CoreSpec::locks` 中的文件持有共享锁，直到退出，表示对应的快照正在使用。文件不存在或已被独占时，说明快照正在被删除，`launch` 返回 `VersionRemoved`。在 Windows 上，进程退出后锁可能延迟释放，因此删除快照时遇到占用应跳过，留待下次删除。

子进程在加锁之前，快照可能被删除，因此上层需要先持有共享锁，直到 `launch` 返回。可以调用 `maa_worker::lock_shared(&core)` 获取这些锁。上层不能持有独占锁，否则子进程会认为快照正在被删除。`core_version` 的子进程不加锁，同样由上层持有共享锁，直到它返回。

设备锁不属于这个 crate，由上层持有。上层被强制结束时，设备锁先于子进程释放。子进程随后立即退出，通常早于新程序加载完 MaaCore，但不能完全保证。
