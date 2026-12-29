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
| 启动和停止模拟器和 Waydroid，启动 PlayCover 的游戏 | 读取配置，询问用户，选择资源和 MaaCore 版本 |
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

`DeviceSpec` 指定 MaaCore 和设备，`RunPlan` 指定要执行的任务。两者由 [maa-run-types](../maa-run-types/SPEC.md) 的 `plan` 功能提供，`maa-executor` 也导出这些类型。执行层不读取配置。客户端在提交前确定控制器及其参数，执行层在连接前补齐运行时信息。

```rust
struct DeviceSpec {
    core: CoreSpec,               // MaaCore 和资源
    client_type: ClientType,     // 游戏客户端，决定资源和上报服务器
    device: DeviceKind,          // 环境及该设备可用的控制器
}

struct RunPlan {
    report: ReportConfig,         // 所有会话共用的上报设置
    sessions: Vec<SessionPlan>,   // 依次执行
    close_game: bool,             // 所有会话结束后是否关闭游戏
    environment: EnvPlan,
    behavior: Behavior,
}

struct EnvPlan {
    start: bool,                  // 环境未运行时，true 表示启动，false 表示报错
    stop: StopEnv,                // 所有会话结束后是否停止环境
}

enum StopEnv { Never, IfStarted, Always }  // IfStarted 表示仅停止由本次运行启动的环境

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
    params: TaskParams,           // 任务类型及其参数，掉线续跑时可调低上限
}

struct Behavior {
    auto_reconnect: AutoReconnect,  // 游戏掉线后是否重新登录
    deployment_with_pause: bool,    // 部署干员时是否暂停
}

enum AutoReconnect { Never, Once, Always }  // Once 表示每个会话一次
```

`TaskParams` 的每个变体对应一种 MaaCore 任务。序列化后，`TaskPlan` 在同一层包含 `name`、`type` 和 `params`，例如 `{"name":"daily","type":"Fight","params":{"times":3}}`。序列化时省略未设置的参数。反序列化时拒绝该任务类型未声明的参数。

`RunPlan.report` 分别指定企鹅物流和一图流的上报设置。检查任务、开始任务和掉线续跑时，执行器从 `DeviceSpec.client_type` 和 `RunPlan.report` 生成该任务需要的 MaaCore 参数。更换上报设置不影响设备连接。客户端没有对应的上报服务器时，执行器省略上报参数。

调用方确保设备地址非空，并且只为有环境的设备安排启动或停止环境。`DeviceKind` 限定控制器的选择。`Generic` 和 Waydroid 使用普通 ADB，PlayCover 使用 PlayTools，AVD、MuMu 和雷电可选各自的增强控制器或普通 ADB。执行器将完整的 `Connection` 交给 Worker。具体类型见 [maa-run-types](../maa-run-types/SPEC.md#设备与连接)。

Waydroid 的 `adb_path` 由调用方传入，ADB 地址从 `waydroid status` 获取。

AVD 有 `launch` 时，`name` 是虚拟设备名，`emulator` 是模拟器可执行文件的路径，`args` 是启动它时附加的参数，地址必须是 `emulator-N`，其中 `N` 是控制台的端口，为偶数。没有 `launch` 时只连接已有设备。

Windows 上的 MuMu 和雷电用 `manager` 指定管理程序，用 `index` 指定实例。MuMu 的 ADB 地址由 MuMuManager 提供。雷电的地址为 `emulator-N`，其中 `N = 5554 + 2 × index`。启用雷电截图增强时，执行器将该实例的进程 ID 传给 MaaCore。

若 `args` 中没有 `-gpu`，执行层在启动模拟器时默认使用 `-gpu host`，仅在 Linux 上 `DISPLAY` 未设置或为空时使用 `-gpu auto`。不显示窗口时，`auto` 使用软件渲染，而在没有 X 显示服务器的 Linux 上，`host` 会导致模拟器在启动时挂起。

## 4. 操作

### Executor

`Executor` 是打开设备的入口，每个程序创建一个。

| 字段 | 含义 |
| --- | --- |
| `launcher` | 子进程的启动方式 |
| `state_dir` | 状态目录，存放设备锁和 MaaCore 的日志，见第 8 节 |
| `agent` | 发送上报的 HTTP 客户端 |

`open(spec)` 检查当前平台是否支持指定环境，获取设备锁并返回 `Device`。设备被占用时立即返回 `InUse`。MaaCore 在首次使用时加载。

### Device

`Device` 独占一台设备。

| 方法 | 作用 | 环境未运行时 |
| --- | --- | --- |
| `run(plan) -> (Run, Events)` | 执行计划 | 由 `environment.start` 决定 |
| `screenshot()` | 获取新的截图 | 报错 |
| `click(x, y)` | 点击截图上的坐标 | 报错 |
| `is_connected()` | 是否有可以继续使用的连接。运行期间返回 `false` | |
| `close()` | 取消运行并等待其结束，发送剩余的上报，关闭 MaaCore，释放设备锁 | 正常关闭 |

- `run` 立即返回。参数错误、环境未运行和连接失败等错误记录在运行状态中。
- `screenshot` 和 `click` 与不启动游戏的任务一样，直接连接当前实例。
- 同一时间只能有一次运行。运行期间，`run`、`screenshot` 和 `click` 返回 `Busy`。
- 任务未成功或 Worker 报告连接断开时，后续操作需要重新连接。计划检查不通过不会主动断开连接。
- `screenshot` 和 `click` 优先使用已有的连接。调用方确保点击坐标在截图范围内。截图或点击错误会使连接失效，仅在复用旧连接时重新连接并重试一次，因此设备可能收到两次点击。
- 运行、截图或点击复用连接前，执行器重新查询 MuMu、Waydroid 的地址或雷电的进程 ID。发生变化时重新连接。查询失败时本次操作报错，后续操作不再复用旧连接。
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
    A["检查计划"] -->|有会话| B["准备设备<br/>按需启动环境和游戏<br/>取得连接参数，复用或新建连接"]
    A -->|没有会话| F
    B --> C["按需登录"]
    C -->|成功| D["tasks"]
    C -->|未成功| E{"还有会话？"}
    D --> E
    D -->|"掉线，重新登录"| C
    E -->|"是，必要时重新准备设备"| C
    E -->|否| F["收尾"]
```

1. **检查计划。** 执行器先检查任务参数之间的约束，再交由 MaaCore 检查所有任务的参数。存在错误时运行失败，不操作设备。
2. **准备设备。** 按计划启动环境。需要登录时，Waydroid 和 PlayCover 在连接前打开游戏。执行层取得当前实例的连接参数，确认已有连接有效后继续使用，否则按设备和控制器的要求准备并建立连接。连接后设置 `deployment_with_pause`。
3. **执行会话。** 每个会话先按 `login` 启动游戏并登录，再依次执行 `tasks`。登录未成功时跳过该会话的 `tasks`。任务未成功时，在执行下一个任务前重新准备设备。
4. **收尾。** 按 `environment.stop` 停止环境。没有停止环境，且 `close_game` 为 `true` 时，关闭游戏。

没有会话的计划用于单独启动环境、停止环境或关闭游戏。只有需要 MaaCore 关闭游戏时才加载 MaaCore 和连接控制器。

### 连接准备

是否启停环境和游戏不影响连接准备。运行任务、截图和点击都需要取得连接参数。新建连接时执行相同的准备步骤，复用有效连接时不重复准备。

不启动环境且会话没有 `login` 时（例如 `start_game: false`），执行层假定游戏已经打开，直接连接。此时不等待 Android 启动，不解冻 Waydroid，也不预先探测 PlayTools 端口。`close_game` 仍独立生效。

直接连接时只查询一次所需的运行时参数。Waydroid 读取 IP，MuMu 读取 ADB 地址，雷电读取进程 ID。指定了名称的 AVD 核对端口对应的实例名。查询失败、参数缺失或实例不符时立即报错，不轮询或尝试恢复。

新建 Waydroid 的 ADB 控制器连接或通过 ADB 单独关闭游戏前，执行层用 `adb devices` 检查目标地址。仅当该地址为 `offline` 时，执行一次 `adb disconnect <地址>` 并复查。复查后仍离线或任一次检查发现设备未授权时，准备失败。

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
- 停止环境时，游戏随之关闭，不再单独关闭游戏。
- Waydroid 直接关闭游戏，其他设备通过 `CloseDown` 任务关闭游戏。最近一次准备设备失败时，不关闭游戏。
- 环境或 PlayCover 的游戏未运行时，没有需要关闭或停止的内容，收尾成功。
- 收尾失败时运行失败，已完成任务的结果不变。

### 取消

取消后不再提交新的任务，也不收尾，游戏和环境保持当前状态。

| 取消时正在进行的操作 | 处理 |
| --- | --- |
| 启动或停止环境、直接打开或关闭应用 | 停止等待，不撤回已发出的命令 |
| 加载 MaaCore 或连接设备 | 立即中止 |
| 执行 MaaCore 任务 | 停止任务 |

取消时所有任务均已成功的，运行结果仍为成功。没有任务的计划取消后不视为成功。

## 6. 状态和事件

`Event` 是 [maa-run-types](../maa-run-types/SPEC.md) 的 `RunEvent`。以 `RunStatus::new(&plan)` 为初始状态，依次对每个事件调用 `apply` 即可重现运行状态。会话有 `login` 时，它的第一个任务是登录，类型为 `StartUp`。运行期间它表示当前进度，结束后表示最终结果。`RunStatus` 不包含任务参数，因为参数中可能有账号和上报 ID。

### 结局

`RunStatus::errors` 记录失败时间和原因。能定位到任务时，`at` 指定会话和任务在计划中的位置。重新登录失败时，错误关联到掉线时执行的任务，首次登录的结果不变。重新登录成功时，执行器发出 `LoggedInAgain` 事件，该会话的 `relogins` 加一，不记录错误。

MaaCore 可能在子任务报错后自行恢复。只有任务最终失败且 MaaCore 未说明原因时，执行器才将最近的子任务错误作为排查线索。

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

`RunEvent::Message` 带有 Worker 转发的 `maa_callback::Event` 和所属任务的位置。没有位置的消息不属于特定任务，只能用于显示。执行器自行处理任务链的开始、完成、停止、失败和 `AllTasksCompleted` 回调，不将它们作为消息转发。任务状态变化通过 `RunEvent::Task` 通知，掉线后续跑同一任务不会再次通知任务开始。

上报请求不进入运行事件和状态。

### 上报

Worker 单独交付 `ReportRequest`，由执行器在后台发送。发送失败时记录警告，网络错误可能包含上报地址。失败不会重试，也不影响运行结果。`close` 最多等待 10 秒，以发送剩余的上报。

## 7. 上层的责任

- 持续读取 `Events`，或将其丢弃。事件队列没有长度上限，未读取的事件会一直占用内存。
- `Events` 在没有 `Finished` 的情况下结束时，按运行中断处理。
- 使用完毕后调用 `close`。直接丢弃 `Device` 会强制结束 MaaCore，并可能丢失未发送的上报。此时设备锁可能先于 MaaCore 的进程释放。
- 将 `reqwest`、`hyper`、`hyper_util` 和 `h2` 的日志级别限制在 Info 以内，避免记录代理凭据和上报中的用户 ID。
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

Waydroid 固定使用 `waydroid`，MuMu 使用 `mumu-<index>`。其他设备使用 ADB 序列号或连接地址，不能用于文件名的字符替换为 `_`。雷电使用实例编号对应的 ADB 序列号。`emulator-5554`、`localhost:5555` 和 `127.0.0.1:5555` 视为同一台设备。同一台手机的 USB 序列号和网络地址视为两台设备。

### 设备锁

设备锁是 `device.lock` 上的独占锁，从 `open` 持有到 `close`，程序退出时由系统释放。不经过 `Executor` 而控制设备或修改设备目录时，先通过 `DeviceLock::new(device_dir(..))` 获取同一个锁，例如执行 v1 配置和 `maa cleanup`。`device.lock` 不能删除，否则后来的程序会锁住另一个新建的文件，设备锁随之失效。

MuMu 按实例编号加锁。通过普通 ADB 连接同一实例时使用不同的锁，调用方应避免混用。

### 环境

环境的状态每次从系统查询，因此包括用户手动启动或停止的情况。检查失败或发现环境已停止时，后续操作不再复用旧连接。

| 环境 | 视为运行的条件 | 启动 | 停止 |
| --- | --- | --- | --- |
| Waydroid | 存在 session | `waydroid session start` | `waydroid session stop` |
| AVD | 控制台的端口没有拒绝连接 | `emulator -avd <name> -port <N> <args>` | `adb -s emulator-N emu kill` |
| MuMu | MuMuManager 报告进程已启动 | `MuMuManager control -v <index> launch` | `MuMuManager control -v <index> shutdown` |
| 雷电 | `ldconsole list2` 报告实例正在启动或运行 | `ldconsole launch --index <index>` | `ldconsole quit --index <index>` |

其他设备由用户启动和停止，始终视为运行。

`waydroid session start` 退出后会话仍停止时，启动失败。Waydroid 的容器处于冻结状态或仍在启动时，同样视为运行。启动环境或游戏时，执行层会按需解冻并等待 Android 启动完成后取得地址。启动的时限为 60 秒，停止的时限为 30 秒。超时或取消不会撤回已经启动的环境，但一次运行中启动环境失败后，仍然收尾。

AVD 的端口由另一个虚拟设备使用时，启动、停止和执行任务都会报错。启动时等待 Android 启动完成，时限为 180 秒。停止时等待模拟器退出，时限为 60 秒，超时后不强制结束它，以免损坏快照。

MuMu 和雷电启动时等待 Android 就绪，时限为 180 秒。停止时等待实例退出，时限为 30 秒。

### Waydroid 的游戏

准备设备时，若会话有 `login`，执行层在连接控制器前通过 `waydroid app launch` 打开指定客户端。登录、切号和掉线重登照常执行 MaaCore 的 `StartUp`，保留切号失败后的重启能力。仅启动设备、截图或点击都不会打开游戏。

单独关闭游戏时，执行层查询当前会话的地址，通过 ADB 关闭指定客户端，无需连接控制器。会话已停止时直接成功。打开和关闭游戏的时限分别为 60 秒和 30 秒，另计准备会话或查询地址的时间。

### PlayCover

MaaCore 通过 PlayTools 直接连接 PlayCover 中的游戏，因此游戏必须在连接之前运行。启动游戏是登录的一部分，由执行层打开应用完成。PlayTools 的端口可以连接时，视为游戏正在运行。关闭游戏仍通过 `CloseDown` 任务完成。
