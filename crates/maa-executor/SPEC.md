# maa-executor 规范

`maa-executor` 在一台设备上执行任务：启动环境，连接设备，按计划执行任务，收尾，并记录每个任务的结果。内部设计见 [DESIGN.md](DESIGN.md)。

MaaCore 的行为以 `206c9f591` 的源码为准。

## 1. 范围

```text
CLI / Daemon   读取配置，生成计划，显示进度
maa-executor   执行计划，记录结果
maa-worker     执行单个操作或任务
MaaCore 子进程
```

| `maa-executor` 的职责 | 上层的职责 |
| --- | --- |
| 持有设备锁 | 设备被占用时等待或报错 |
| 启动和停止 Waydroid、PlayCover | 读取配置，询问用户，选择资源和 MaaCore 版本 |
| 启动、更换和关闭 Worker，重新连接设备 | 关闭空闲的设备 |
| 登录和关闭游戏，安排任务的执行顺序，处理失败 | 决定登录的账号，生成任务参数 |
| 收集任务的结果和详情 | 显示日志和汇总，决定退出码 |
| 发送企鹅物流和一图流的上报 | 排队、运行编号、历史记录和多客户端 |

## 2. 保证

1. 每次运行和其中的每个任务都有结局。唯一的例外是运行被强制中断，见第 4 节。
2. 任务不会自动重复执行，因为它们消耗理智。唯一的例外是游戏掉线后继续执行剩余部分，见第 5 节。
3. 运行不依赖调用方：读取事件缓慢或不读取事件，都不影响执行。
4. 状态先于事件更新：收到一个事件时，`Run::status` 至少已经包含该事件。
5. 设备先于结束归还：`Run::wait` 返回或收到 `Finished` 后，可以立即开始下一次运行。`Run::cancel` 返回时不保证这一点。

## 3. 输入

`DeviceSpec` 指定 MaaCore 和设备，`RunPlan` 指定要执行的任务。两者只包含最终值，执行层不读取配置。登录和关闭游戏使用的 `StartUp` 和 `CloseDown` 由执行层生成，客户端类型取自 `connection`。

```rust
struct DeviceSpec {
    core: CoreSpec,          // MaaCore 和资源
    connection: Connection,  // 地址、客户端类型、触控方式等
    env: Option<Env>,        // None 表示环境由用户管理
}

enum Env { Waydroid, PlayCover }

struct RunPlan {
    start_env: bool,              // 环境未运行时，true 表示启动，false 表示报错
    sessions: Vec<SessionPlan>,   // 依次执行
    finish: Finish,               // 所有会话结束后的操作
    options: RunOptions,
}

struct SessionPlan {              // 通常对应一个账号
    name: Option<String>,         // 仅用于显示
    login: Option<Login>,         // None 表示不登录，直接在当前的游戏中执行任务
    tasks: Vec<TaskPlan>,         // 依次执行
}

struct Login {
    account: Option<String>,      // 要切换到的账号，None 表示当前账号
}

struct TaskPlan {
    name: Option<String>,         // 仅用于显示
    kind: TaskType,
    params: Map<String, Value>,   // 原样传给 MaaCore，掉线后继续执行时除外
}

struct RunOptions {
    auto_reconnect: AutoReconnect,  // 游戏掉线后是否重新登录
    deployment_with_pause: bool,    // 部署干员时是否暂停
}

enum AutoReconnect { Never, Once, Always }  // Once 表示每个会话一次

enum Finish {
    KeepRunning,
    CloseGame,
    StopEnv,                      // 停止环境，游戏随之关闭
    StopEnvIfStarted,             // 环境由本次运行启动时停止环境，否则关闭游戏
}
```

`CoreSpec` 的定义见 `maa-worker` 的 [SPEC.md](../maa-worker/SPEC.md) 第 3 节，`Connection` 的定义见其 Rustdoc。

Waydroid 的地址在启动后才能确定，因此使用 Waydroid 时 `connection.address` 必须为空。其他情况下不能为空。

## 4. 操作

### Executor

`Executor` 是打开设备的入口，每个程序创建一个。

| 字段 | 含义 |
| --- | --- |
| `launcher` | 子进程的启动方式 |
| `state_dir` | 状态目录，存放设备锁和 MaaCore 的日志，见第 8 节 |
| `agent` | 发送上报的 HTTP 客户端 |

`open(spec)` 检查 `DeviceSpec`，获取设备锁并返回 `Device`。设备被占用时立即返回 `InUse`。MaaCore 在首次使用时加载。

### Device

`Device` 独占一台设备。

| 方法 | 作用 | 环境未运行时 |
| --- | --- | --- |
| `run(plan) -> (Run, Events)` | 执行计划 | 由 `start_env` 决定 |
| `run_task(task, options) -> (Run, Events)` | 执行单个任务，不启动环境，不收尾 | 报错 |
| `screenshot()` | 获取新的截图 | 报错 |
| `click(x, y)` | 点击截图上的坐标 | 报错 |
| `start_env()` | 启动环境，已在运行时直接成功 | 启动 |
| `stop_env()` | 停止环境，未运行时直接成功，仅支持 Waydroid | 成功 |
| `is_env_running()` | 查询环境是否运行 | 返回 `false` |
| `close()` | 取消运行并等待其结束，发送剩余的上报，关闭 MaaCore，释放设备锁 | 正常关闭 |

- `run` 和 `run_task` 立即返回。参数错误、环境未运行和连接失败等错误记录在运行状态中。
- 同一时间只能有一次运行。运行期间，除 `is_env_running` 和 `close` 以外的方法返回 `Busy`。
- `screenshot` 和 `click` 优先使用已有的连接，失败时重新连接并重试一次，因此设备可能收到两次点击。首次连接后的失败不重试。
- `close` 不返回错误。MaaCore 未能正常退出时记录警告，并照常释放设备。
- 丢弃一个操作的 future 即取消该操作，之后仍可使用设备。`close` 除外，丢弃它的 future 等同于丢弃 `Device`。
- 取消运行使用 `Run::cancel` 或 `close`。

### Run 和 Events

| 方法 | 作用 |
| --- | --- |
| `Run::status() -> Arc<RunStatus>` | 返回当前状态 |
| `Run::cancel()` | 请求取消，立即返回 |
| `Run::wait() -> Result<Arc<RunStatus>>` | 等待运行结束，返回最终状态 |
| `Events::recv() -> Option<Event>` | 返回下一个事件，运行结束并读完后返回 `None` |

丢弃 `Run` 或 `Events` 不影响运行。

丢弃 `Device` 或执行层发生内部错误时，运行被强制中断：`wait` 返回 `Interrupted`，`Events` 在没有 `Finished` 的情况下结束。发生内部错误后，`Device` 不能继续使用，必须重新打开。

## 5. 执行过程

```mermaid
flowchart TB
    A["检查计划"] --> B["准备设备<br/>环境 → 连接"]
    B --> C["登录"]
    C -->|成功| D["tasks"]
    C -->|未成功| E{"还有会话？"}
    D --> E
    D -->|"掉线，重新登录"| C
    E -->|"是，必要时重新准备设备"| C
    E -->|否| F["收尾"]
```

1. **检查计划。** MaaCore 检查所有任务的参数。存在错误时运行失败，不操作设备。`StopEnv` 仅支持 Waydroid，用于其他环境时同样报错。
2. **准备设备。** 启动环境，连接设备，设置 `deployment_with_pause`。已有的连接确认有效后继续使用。
3. **执行会话。** 每个会话先按 `login` 启动游戏并登录，再依次执行 `tasks`。登录未成功时跳过该会话的 `tasks`。任务未成功时，在执行下一个任务前重新准备设备。
4. **收尾。** 执行 `finish` 指定的操作。

`run_task` 的过程相同，但不启动环境，也不收尾。

### 错误处理

| 情况 | 当前任务 | 后续处理 |
| --- | --- | --- |
| 任务失败 | `Failed` | 执行下一个任务 |
| 设备连接断开，且 MaaCore 重连失败 | 停止 | 记录错误，执行下一个任务 |
| MaaCore 崩溃 | `Unknown` | 记录错误，执行下一个任务 |
| 准备设备失败 | | 记录错误，跳过剩余任务，然后收尾 |
| 游戏掉线 | 停止 | 重新登录后继续，或跳过该会话的剩余任务 |
| 取消 | 停止 | 跳过剩余任务，不收尾 |

停止任务的时限为 60 秒，超时后强制结束 MaaCore，并按崩溃处理。

### 游戏掉线

游戏与服务器断开连接时会弹出提示。检测到提示后，执行层停止当前任务，并按 `auto_reconnect` 处理：

- **允许重新登录：** 再次执行该会话的登录，成功后继续被中断的任务，再执行后续任务。
- **不允许重新登录、没有 `login` 或登录失败：** 被中断的任务记为 `Failed`，记录错误，跳过该会话的剩余任务。

| 被中断的任务 | 继续方式 |
| --- | --- |
| 理智作战 | 从次数、理智药、源石和指定掉落的上限中减去已完成的数量 |
| 公招 | 从次数上限中减去已招募的次数 |
| 肉鸽 | 从探索次数和投资次数的上限中减去已完成的数量 |
| 信用商店 | 重新执行，不再借助战打 OF-1 |
| 基建、领取奖励、仓库识别、干员识别 | 重新执行 |
| 复刻活动连刷（`SSReopen-` 关卡）、轮换基建（`mode` 为 20000）和其他任务 | 不继续，记为 `Failed` 并记录错误 |

- 战斗次数、任意一种指定掉落、招募次数或投资次数已达到上限时，任务记为 `Succeeded`，不再执行。
- 掉线时正在进行的战斗计入已完成的次数。
- 确认使用理智药时掉线，该次使用不计入已完成的数量，因此可能超出上限一次。
- 肉鸽投资期间掉线，本轮投资不计入已完成的数量，因此可能超出上限。
- 没有剩余任务时不重新登录。
- 重新登录不改变登录任务的结局，重新登录失败时它仍可能是 `Succeeded`。
- 掉线后 MaaCore 又崩溃时，被中断的任务记为 `Unknown`，不再继续。后续任务仍需要先重新登录。

MaaCore 在部分界面不能识别掉线提示，例如肉鸽的多数界面。此时任务按失败处理，掉线由后续任务检测。

### 收尾

- 运行在准备设备之前失败时，不收尾。
- 关闭游戏通过 `CloseDown` 任务完成。环境未运行，或最近一次准备设备失败时，不关闭游戏。
- 收尾失败时运行失败，已完成任务的结果不变。

### 取消

取消后不再提交新的任务，也不收尾，游戏和环境保持当前状态。

| 取消时正在进行的操作 | 处理 |
| --- | --- |
| 启动或停止环境 | 停止等待，不撤回已发出的命令 |
| 加载 MaaCore 或连接设备 | 立即中止 |
| 执行任务或关闭游戏 | 停止任务 |

取消时所有任务均已成功的，运行结果仍为成功。

## 6. 状态和事件

`RunStatus` 完全由计划和事件决定：以 `RunStatus::new(&plan)` 为初始状态，依次对每个事件调用 `apply`。会话有 `login` 时，它的第一个任务是登录，类型为 `StartUp`。运行期间它表示当前进度，结束后表示最终结果。`RunStatus` 不包含任务参数，因为参数中可能有账号和上报 ID。

### 结局

| 任务状态 | 含义 |
| --- | --- |
| `Pending` | 尚未执行 |
| `Running` | 正在执行，包括掉线后重新登录的时间 |
| `Succeeded` | MaaCore 报告完成，或掉线时已达到上限 |
| `Failed` | MaaCore 报告出错，或掉线后未能继续 |
| `Stopped` | 执行过程中被停止 |
| `Skipped` | 没有开始 |
| `Unknown` | 结果无法确定，例如 MaaCore 崩溃 |

`Pending` 和 `Running` 以外的状态是结局，确定后不再改变。

| 运行结局 | 条件 |
| --- | --- |
| `Succeeded` | 所有任务成功，且没有记录错误 |
| `Cancelled` | 未成功，并且因取消提前结束 |
| `Failed` | 其他情况 |

### MaaCore 的消息

消息原文随所属任务的位置一起转发。没有位置的消息不属于特定任务，只能用于显示。`ReportRequest` 不转发，因为其中包含用户 ID。

### 上报

收到 `ReportRequest` 后，上报在后台发送。发送失败时记录警告，不重试，不影响运行结果。`close` 最多等待 10 秒，以发送剩余的上报。

## 7. 上层的责任

- 持续读取 `Events`，或将其丢弃。事件队列没有长度上限，未读取的事件会一直占用内存。
- `Events` 在没有 `Finished` 的情况下结束时，按运行中断处理。
- 使用完毕后调用 `close`。直接丢弃 `Device` 会强制结束 MaaCore，并可能丢失未发送的上报。此时设备锁可能先于 MaaCore 的进程释放。
- 不向外部程序转发消息原文，因为切换账号的消息包含账号名。
- 将 HTTP 客户端（`ureq` 和 `ureq_proto`）的日志级别限制在 Debug 以内，因为 Trace 日志包含上报中的用户 ID。
- 控制同一台设备的程序使用相同的 `state_dir`，即 `maa_dirs::state()`，否则设备锁不起作用。
- 从生成 `DeviceSpec` 到关闭设备，对其中使用的快照持有共享锁，因为期间可能重新加载 MaaCore。快照的定义见 `maa-worker` 的 [SPEC.md](../maa-worker/SPEC.md) 第 6 节。

## 8. 设备目录、设备锁和环境

### 设备目录

每台设备使用独立的目录，该目录也是 MaaCore 的 `user_dir`：

```text
<state_dir>/devices/
  127.0.0.1_5555/
    device.lock
    debug/asst.log    MaaCore 的日志，调试图片也在 debug 中
    cache/            MaaCore 的缓存
  waydroid/
```

目录名只由地址决定，不能用于文件名的字符替换为 `_`，Waydroid 固定使用 `waydroid`。`emulator-5554`、`localhost:5555` 和 `127.0.0.1:5555` 视为同一台设备。同一台手机的 USB 序列号和网络地址视为两台设备。

### 设备锁

设备锁是 `device.lock` 上的独占锁，从 `open` 持有到 `close`，程序退出时由系统释放。不经过 `Executor` 而控制设备或修改设备目录时，先通过 `DeviceLock::new(device_dir(..))` 获取同一个锁，例如执行 v1 配置和 `maa cleanup`。`device.lock` 不能删除，否则后来的程序会锁住另一个新建的文件，设备锁随之失效。

### 环境

环境的状态每次从系统查询，因此包括用户手动启动或停止的情况。

| 环境 | 视为运行的条件 | 启动 | 停止 |
| --- | --- | --- | --- |
| 由用户管理 | 始终视为运行 | 无操作 | 报错 |
| Waydroid | 存在 session | `waydroid session start` | `waydroid session stop` |
| PlayCover | PlayTools 的端口可以连接 | 打开游戏 | 报错，应使用 `Finish::CloseGame` 关闭游戏 |

Waydroid 的容器处于冻结状态或仍在启动时，同样视为运行，执行层会等待到启动完成并取得地址。启动的时限为 60 秒，停止的时限为 30 秒。超时或取消不会撤回已经启动的环境，但一次运行中启动环境失败后，仍按 `finish` 收尾。
