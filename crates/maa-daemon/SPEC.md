# maa-daemon 规范

`maa-daemon` 让多个程序共用一组设备：同一台设备上的运行依次执行，连续的操作共用一个连接，任何终端都可以查看和取消运行。它提供服务端和客户端。

## 1. 范围

```text
客户端          读取配置，提问，生成计划，显示进度
maa-daemon      排队，保留设备，记录状态，处理多个客户端
maa-executor    在一台设备上执行运行和操作
```

| `maa-daemon` 的职责 | 客户端的职责 |
| --- | --- |
| 每台设备一个队列，决定运行开始的时间 | 读取配置，判断条件，询问用户，生成 `DeviceSpec` 和 `RunPlan` |
| 打开设备，关闭空闲的设备 | 选择 MaaCore 和资源的版本 |
| 保存运行的状态，发送给订阅者 | 显示日志和汇总，决定退出码 |
| 取消运行，处理客户端断开 | 没有 Daemon 时在本进程中执行 |
| 对使用中的快照持有共享锁 | 安装和更新文件 |

- Daemon 不读取配置，也不处理条件。条件在客户端提交之前判断一次，排队期间不再改变。
- Daemon 只接受本机当前用户的连接，不提供网络访问。
- Daemon 不提供定时执行，由系统按 `maa schedule` 的设置调用 `maa run` 完成。
- Daemon 在前台运行，由用户或服务管理器启动和停止。客户端只能请求重启由服务管理器管理的 Daemon。

## 2. 保证

### 运行

1. 同一台设备上同时只有一次运行或直接操作，运行按提交的顺序执行。不同设备互不影响。
2. 每次提交成功的运行都有结局。唯一的例外是 Daemon 被强制结束。
3. 运行不会自动重复执行，因为任务消耗理智。Daemon 重启后不恢复队列。
4. 提交运行的连接断开后，该运行被取消，除非提交时要求它在后台执行。其他连接断开不影响运行。
5. 客户端读取缓慢不影响运行。
6. 收到运行结束的通知后，可以立即提交这台设备的下一次运行或直接操作。不保留设备时，设备锁也已经释放。
7. 订阅者可以看到提交方指定的会话名称和游戏中切换到的账号名。任务参数和上报请求不进入订阅消息。
8. 相同的 `DeviceSpec` 和 `RunPlan`，通过 Daemon 执行与直接使用 `maa-executor` 执行的过程相同。

### 资源占用

1. Daemon 的进程不加载 MaaCore、资源和 OCR 模型，它们只在 `maa-worker` 的子进程中加载。
2. 设备空闲一段时间后关闭，默认 5 分钟，其子进程随之退出。所有设备关闭后，Daemon 没有子进程，常驻内存不超过 20 MiB。
3. 占用的内存有上限，不随运行时间增长：
   - 只保留最近结束的 100 次运行的状态，不保留计划、消息和截图。未结束的运行不受此限制。
   - 每次运行只保留最近的 1024 条消息，供订阅者读取。运行结束并发送完毕后释放。

## 3. 输入

```rust
struct Submission {
    name: String,           // 用于显示，例如 `run daily`
    device: DeviceSpec,
    plan: RunPlan,
    when_busy: WhenBusy,
    detached: bool,         // 在后台执行，提交的连接断开后继续
}

enum WhenBusy {
    Queue,                  // 加入队列
    Fail,                   // 提交失败
}
```

[maa-run-types](../maa-run-types/SPEC.md) 的 `plan` 功能提供 `Submission` 及其所有字段的类型。`maa-daemon` 也导出 `Submission` 和 `WhenBusy`。`DeviceSpec` 和 `RunPlan` 的字段含义见 `maa-executor` 的 [SPEC.md](../maa-executor/SPEC.md) 第 3 节。

`WhenBusy::Fail` 用于依赖当前游戏画面的命令，例如 `maa fight`：排队结束时，画面和账号可能已经改变。

### 路径

`DeviceSpec` 和任务参数中的路径都是绝对路径，因为 Daemon 的当前目录和 `PATH` 可能与客户端不同。`adb_path` 同样如此，默认的 `adb` 由客户端按自身的 `PATH` 解析。PlayTools 和 `Generic` 的 MaaFw 控制器不包含 `adb_path`。Waydroid 即使使用 Linux 控制单元也要通过 ADB 启停游戏。显示套接字按客户端的 `XDG_RUNTIME_DIR` 解析，Waydroid 在会话就绪后才能取得的相对名称也使用这个目录。`library` 可以只是文件名，此时由系统查找动态库。

### 设备

设备由 `maa-executor` 的设备目录名标识，见其 SPEC 第 8 节。同一台设备可以使用不同的 `DeviceSpec`，它们共用一个队列。

### 快照

Daemon 在提交运行或直接操作时对 `CoreSpec::locks` 中的文件加共享锁，直到运行结束并关闭设备。因此 `maa update` 可以随时执行，排队中的运行继续使用提交时的版本。客户端持有共享锁直到提交返回，此后不再需要。

## 4. 设备

设备在需要时打开，连续的运行和直接操作使用同一个 Worker 和连接。每台设备单独处理，互不影响：

| 事件 | 处理 |
| --- | --- |
| Daemon 启动 | 不打开设备 |
| 开始运行或直接操作，设备未打开 | 打开设备 |
| 开始运行或直接操作，`DeviceSpec` 与这台设备打开时不同 | 关闭设备，重新打开 |
| 开始运行，资源文件在设备打开后改变 | 关闭设备，重新打开 |
| 运行结束，游戏和环境保持运行，且连接可以继续使用 | 保留设备 |
| 运行结束，其他情况 | 立即关闭设备 |
| 直接操作结束，且连接可以继续使用 | 保留设备 |
| 直接操作结束，其他情况 | 立即关闭设备 |
| 保留的设备空闲超时 | 关闭设备 |
| Daemon 退出 | 关闭所有设备 |

- `DeviceSpec` 不同时不能同时保留新旧两个 Worker，因为设备锁和 MaaCore 的 `user_dir` 只能由一个 Worker 使用。
- 计划的 `close_game` 为 `false`，并且 `environment.stop` 为 `Never` 时，游戏和环境保持运行。
- 连接是否可以继续使用由 `Device::is_connected` 决定。最后的任务失败后，`maa-executor` 会更换 Worker，而只启动或停止环境的运行没有 Worker，保留它们都不能加快下一次运行。
- 空闲的时限在创建 Daemon 时指定。时限为 0 时不保留设备。
- 关闭设备会释放设备锁和快照的锁，不关闭游戏和环境。
- 资源文件按路径、大小和修改时间判断是否改变。热更新的资源和用户自己的资源在原处修改，路径不变，而已经加载的 MaaCore 不会重新读取。直接操作不使用资源，因此不检查。
- 保留设备期间，其他程序不能使用该设备。通过 Daemon 执行 `maa closedown` 可以提前关闭设备。

## 5. 运行

### 状态

```rust
struct RunInfo {
    id: RunId,                     // 从 1 开始递增的整数，Daemon 重启后重新计数
    name: String,
    device: String,                // 设备目录名
    finished: bool,
    client: String,                // 提交者的名称和版本
    submitted_at: Timestamp,
    waiting: Option<Waiting>,      // None 表示没有在等待其他运行或程序
    status: RunStatus,
}

enum Waiting {
    Runs,                          // 前面还有其他运行
    Program,                       // 设备被其他程序占用
}
```

`RunInfo`、`RunStatus` 和 `RunMessage` 由 [maa-run-types](../maa-run-types/SPEC.md) 提供。任务状态和运行结局见 `maa-executor` 的 SPEC 第 6 节。`finished` 为 `true` 时，`status` 的 `phase` 为 `Phase::Finished`，`RunInfo` 不再改变。

### 执行过程

```mermaid
flowchart LR
    A["提交"] --> B["排队"]
    B --> C["打开设备，<br/>或使用保留的设备"]
    C -->|"被其他程序占用"| C
    C --> D["执行计划"]
    D --> E["保留或关闭设备"]
    E --> F["通知结束"]
    B -->|取消| F
    C -->|取消| F
```

- **检查。** 提交时检查 `DeviceSpec`，不合法时提交失败，不产生运行。
- **排队。** 设备被其他程序占用时，队列中的第一个运行每秒重试一次。其他程序包括没有通过 Daemon 执行的命令、v1 配置和 `maa cleanup`。
- **不排队。** 使用 `WhenBusy::Fail` 时，在提交返回之前打开设备。这台设备有未结束的运行，或被其他程序占用时，返回 `busy`。因其他原因不能打开时，返回 `device_failed`。两种情况都不产生运行。
- **打开失败。** 排队的运行因占用以外的原因不能打开设备时，运行失败，错误记录在 `RunStatus::errors` 中，所有任务记为 `Skipped`。
- **内部错误。** 执行层发生内部错误时，运行失败，正在执行的任务记为 `Unknown`，未开始的任务记为 `Skipped`。Daemon 关闭设备，继续执行队列中的下一次运行。

### 取消

| 运行的阶段 | 处理 |
| --- | --- |
| 排队或等待设备 | 立即结束，所有任务记为 `Skipped` |
| 执行中 | 按 `maa-executor` 的规则取消，停止任务最多需要 60 秒 |
| 已结束 | 无操作 |

任何客户端都可以取消任何运行。提交运行的连接断开时，按同样的规则取消，`detached` 为 `true` 的运行除外。

## 6. 直接操作

| 操作 | 作用 |
| --- | --- |
| 截图 | 返回新的截图，PNG 格式，1280 × 720 |
| 点击 | 点击截图上的一个像素 |

- 直接操作不产生运行，结果直接返回给调用者。
- 这台设备有未结束的运行，或被其他程序占用时，返回 `busy`。同时收到的多个直接操作依次执行。
- 前面有未完成的直接操作时，运行等待它们结束，不返回 `busy`。
- 环境未运行时返回 `device_failed`，不启动环境。
- 已有的连接失效时，由 `maa-executor` 重新连接并重试一次，因此设备可能收到两次点击。
- 客户端断开不中断正在执行的直接操作。

## 7. 接口

### 连接

| 系统 | 入口 |
| --- | --- |
| Linux、macOS | `<state_dir>/daemon.sock` |
| Windows | 名称由 `state_dir` 决定的命名管道 |

- `state_dir` 即 `maa_dirs::state()`，与设备锁使用同一个目录，因此能够连接的客户端和 Daemon 使用相同的设备锁。
- 每个 `state_dir` 只能有一个 Daemon，由 `<state_dir>/daemon.lock` 上的独占锁保证，后启动的报错退出。取得锁之后，Daemon 清理上一次异常退出时留下的 `daemon.sock`。
- 客户端能够指定动态库和 `adb_path`，相当于可以运行任意程序，因此 Daemon 拒绝其他用户和远程的连接。

### 消息

消息使用 JSON-RPC 2.0，每行一条，最长 32 MiB，超过时连接断开。例如：

```json
{"jsonrpc": "2.0", "id": 1, "method": "hello", "params": {"protocol": 1, "client": "maa-cli/0.8.0"}}
{"jsonrpc": "2.0", "id": 1, "result": {"protocol": 1, "server": "maa-cli/0.8.0"}}
{"jsonrpc": "2.0", "id": 2, "method": "run.cancel", "params": {"id": 3}}
{"jsonrpc": "2.0", "id": 2, "error": {"code": -32000, "message": "there is no run 3", "data": "not_found"}}
```

Rust 类型按以下规则转换为 JSON：

- 字段名不变，只有 `kind` 写为 `type`。
- 枚举的值使用小写字母和下划线，例如 `"queue"` 和 `{"finished": "succeeded"}`。来自 MaaCore 和其他产品的名称保持不变，例如 `"Fight"` 和 `"Waydroid"`。
- 时间使用 RFC 3339 格式。

连接是全双工的：客户端可以在等待结果和接收通知的同时发送请求，例如在提交运行的连接上取消该运行。同一个连接可以提交多次运行，断开时取消其中 `detached` 为 `false` 的运行。

### 方法

| 方法 | 参数 | 结果 | 作用 |
| --- | --- | --- | --- |
| `hello` | `protocol`、`client` | `protocol`、`server` | 交换协议版本，必须是连接上的第一条消息 |
| `daemon.restart` | | `{}` | 请求重启以使用更新后的程序 |
| `run.submit` | `Submission` | `RunInfo` | 提交运行，并订阅它 |
| `run.list` | | `RunInfo` 的数组 | 按编号列出排队、执行中和最近结束的运行 |
| `run.subscribe` | `id` | `RunInfo` | 返回当前状态，并订阅之后的通知 |
| `run.cancel` | `id` | `{}` | 请求取消，立即返回 |
| `device.screenshot` | `device` | `png`，Base64 编码 | 截图 |
| `device.click` | `device`、`x`、`y` | `{}` | 点击 |

`client` 和 `server` 是程序的名称和版本，例如 `maa-cli/0.8.0`。`device` 是完整的 `DeviceSpec`。

### 协议版本

`protocol` 是 `u32` 类型的整数，当前为 1，只在修改不兼容时递增。增加方法、可选的参数和结果的字段是兼容的修改。客户端忽略结果中的未知字段，Daemon 拒绝 `hello` 以外的未知参数，因为忽略参数会改变操作的含义。新增的可选参数取默认值时，客户端必须省略它，否则旧 Daemon 会拒绝每个请求。

接口为实验性，协议版本可能随任何一次发布递增。以下部分永久不变，用于更新程序后查看和取消运行、重启旧 Daemon：

| 部分 | 内容 |
| --- | --- |
| 消息格式 | JSON-RPC 2.0，每行一条 |
| `hello` | 参数 `protocol: u32`、`client: String`，结果 `protocol: u32`、`server: String` |
| `daemon.restart` | 没有参数，接受时返回 `{}`，拒绝时在错误的 `message` 中说明原因 |
| `run.list` | 没有参数，每一项包含 `id: u64`、`name: String`、`device: String`、`finished: bool` |
| `run.cancel` | 参数 `id: u64` |

两端的协议版本不同时，`hello` 仍然成功，连接保持可用。此时 Daemon 只接受 `daemon.restart`、`run.list` 和 `run.cancel`，其他方法返回 `protocol_mismatch`。

### 通知

| 通知 | 内容 | 用途 |
| --- | --- | --- |
| `run.updated` | 完整的 `RunInfo` | 状态、掉落等详情或错误改变时发送 |
| `run.message` | `RunMessage`，包含 `id`、`at` 和 `message` | 显示日志 |
| `run.lagged` | `id`、`count` | 有 `count` 条消息因读取缓慢而没有发送 |

`run.message` 的 `at` 是从 0 开始的会话和任务位置，消息不属于特定任务时为 `null`。`message` 是 Worker 转发的 `maa_callback::Event`。以下通知表示运行 3 的首个任务开始。

```json
{"jsonrpc":"2.0","method":"run.message","params":{"id":3,"at":{"session":0,"task":0},"message":{"task_id":7,"task_chain":"Fight","type":"task_chain_start"}}}
```

- 通知在 `run.submit` 或 `run.subscribe` 的结果之后开始，两者之间没有遗漏。订阅之前的消息不补发。
- 结果中的 `finished` 为 `true` 时没有订阅，也没有通知。否则最后一条通知是 `finished` 为 `true` 的 `run.updated`。
- 客户端以提交或订阅返回的 `RunInfo` 和之后的 `run.updated` 为准。`run.message` 仅供展示，不包含回调原文和上报请求。
- 客户端读取缓慢时，`run.updated` 只发送最新的一条，`run.message` 从最早的开始丢弃。Daemon 不因此断开连接，因为断开连接可能取消该客户端提交的运行。

### 错误

以下错误的 `code` 为 -32000，名称在 `data` 中。`message` 用于显示，不用于判断。消息、方法或参数不合法时，使用 JSON-RPC 2.0 规定的 `code`，没有 `data`。

| 错误 | 含义 |
| --- | --- |
| `protocol_mismatch` | 协议版本不同，该方法不可用 |
| `invalid_spec` | `DeviceSpec` 不合法，不受当前系统支持，或包含相对路径 |
| `version_removed` | 快照已被删除，客户端应重新生成 `DeviceSpec` |
| `busy` | 设备正在使用 |
| `device_failed` | 不能打开设备，或直接操作失败 |
| `not_found` | 没有该编号的运行 |
| `restart_refused` | 不符合第 8 节的重启条件 |
| `restarting` | Daemon 已接受重启请求，拒绝新的连接、重启请求、提交和直接操作 |
| `shutting_down` | Daemon 正在退出 |

## 8. 退出

Daemon 收到第一个中断或终止信号后，不再接受提交和直接操作，取消所有运行，等待它们结束并通知客户端，关闭所有设备，然后退出。收到第二个信号后立即退出。

`daemon.restart` 只在以下条件全部满足时成功：

- Daemon 由服务管理器管理，启动时指定了 `--managed`。
- 没有未结束的运行和直接操作，包括排队和等待打开设备的请求。空闲的设备不影响重启。
- 启动时使用的程序路径仍指向一个文件，且该文件已被替换。

检查空闲状态和停止接受新工作是一个原子操作。接受请求后，Daemon 按收到终止信号的方式关闭设备，以状态码 0 退出。systemd 和 launchd 在程序正常退出后重新启动它，退出码非零时不重启，以免启动失败时反复重试。Windows 的任务计划程序不支持此设置，由收到成功答复的客户端在任务结束后启动服务。

无论以何种方式退出，子进程随之退出，设备锁由系统释放。

## 9. maa-cli

### 选择执行方式

使用 v2 profile 并操作设备的命令，在生成计划之后查找 Daemon：

| 情况 | 处理 |
| --- | --- |
| 入口不存在，或没有程序监听 | 在本进程中执行 |
| 已连接，maa-cli 版本或协议版本不同 | 请求重启 Daemon，最多请求一次 |
| 接受重启请求，或返回 `restarting` | 最多等待 30 秒，向新的 Daemon 提交。没有 Daemon 时在本进程中执行，`--detach` 报错 |
| 拒绝重启，协议版本相同 | 提示旧版本、拒绝原因和重启方法，通过旧 Daemon 执行 |
| maa-cli 和协议版本相同 | 通过 Daemon 执行 |
| 协议版本不同且无法重启 | 报错，提示重启 Daemon |
| 其他错误，例如权限不足或超时 | 报错 |
| 提交后连接断开 | 报错，结果未知，不重试 |

- 只有确定请求没有被接受时才能重新提交或在本进程中执行，否则同一个计划可能执行两次。
- 旧 Daemon 可以使用更新后的程序启动 Worker，两者必须使用相同版本的 Worker 协议。
- `--dry-run` 和 v1 配置不使用 Daemon。

### 执行任务的命令

| 命令 | 计划 | 设备被占用时 |
| --- | --- | --- |
| `maa run` | 任务文件中的会话 | 等待 |
| `maa startup` | 只登录 | 报错 |
| `maa fight` 等 | 一个任务，不登录 | 报错 |
| `maa closedown` | 没有会话，关闭游戏 | 报错 |
| `maa device start` | 没有会话，启动环境 | 报错 |
| `maa device stop` | 没有会话，停止环境 | 报错 |

- 是否使用 Daemon 不影响计划、日志、汇总和退出码。没有 Daemon 时 `maa run` 同样等待设备，但不保证多个等待者的顺序。
- 等待设备时输出等待的原因。
- 加上 `--detach` 时在后台执行：命令在提交后立即退出，退出码只表示提交是否成功。没有 Daemon 或使用 v1 配置时报错。
- 按 Ctrl-C 时取消运行，并等待它结束。再按一次时立即退出，此时连接断开，Daemon 继续停止任务。

### 操作设备的命令

| 命令 | 作用 |
| --- | --- |
| `maa screencap <文件>` | 将截图保存为 PNG 文件，`-` 表示标准输出 |
| `maa click <x> <y>` | 点击截图上的坐标 |

没有 Daemon 时，每次执行都重新加载 MaaCore 并连接设备。

### 查看和取消运行的命令

| 命令 | 作用 |
| --- | --- |
| `maa ps` | 列出运行、它们的状态和正在执行的任务 |
| `maa watch [编号]` | 显示进度直到运行结束，然后输出汇总 |
| `maa cancel [编号]...` | 取消一次或多次运行 |

- `maa ps`、`maa watch` 和 `maa cancel` 需要 Daemon。maa-cli 的版本不同时仍然可用，并提示重启 Daemon。协议版本不同时报错。
- 只有一次未结束的运行时，可以省略编号。有多次时报错，并列出它们的编号和名称。
- `maa watch` 被中断时只停止显示，不取消运行。
- `maa cancel` 从编号最大的运行开始取消，避免排队的运行在此期间开始。任意一个编号不存在时报错，不取消任何运行。没有需要取消的运行时成功。
- `maa cancel` 不关闭游戏，关闭游戏使用 `maa closedown`。

### Daemon 的启动和停止

| 命令 | 作用 |
| --- | --- |
| `maa daemon serve [--managed] [--idle-timeout <秒>]` | 在前台运行 Daemon |
| `maa daemon install [--idle-timeout <秒>]` | 安装并启动服务，以后在当前用户登录时启动。服务已经安装时替换它的设置 |
| `maa daemon uninstall` | 停止并删除服务 |
| `maa daemon start` | 启动已安装的服务。已有 Daemon 运行时直接成功 |
| `maa daemon stop` | 停止服务，直到下次登录或执行 `maa daemon start`。服务已停止时也成功 |
| `maa daemon restart` | 停止并重新启动服务 |
| `maa daemon status` | 输出服务是否已经安装、Daemon 是否正在运行 |

- 服务由系统的服务管理器执行：Linux 使用 systemd，macOS 使用 launchd，Windows 使用任务计划程序。其他系统和没有 systemd 的 Linux 报错。
- `install` 使用 `serve --managed`，允许更新后重启。在终端中启动时不要加 `--managed`。
- 服务未安装时，`start`、`stop`、`restart` 和 `uninstall` 报错，提示执行 `maa daemon install`。
- `install`、`start` 和 `restart` 启动服务后等待 Daemon 可以使用。`stop`、`restart` 和 `uninstall` 停止服务后等待 Daemon 退出。不属于服务的 Daemon 正在运行时，`install`、`stop`、`restart` 和 `uninstall` 报错。
- systemd 和 launchd 的服务使用安装时的 `PATH`、代理、`MAA_*`、`XDG_*_HOME`、`ANDROID_HOME` 和 `ANDROID_*_HOME`。任务计划程序不能保存变量，服务使用登录时的环境。
- systemd 和 launchd 停止服务时发送终止信号，等待 Daemon 退出的时限分别为 120 秒和 60 秒。任务计划程序立即结束 Daemon，正在执行的运行没有结局。
- `maa self update` 替换程序后也请求重启正在运行的 Daemon，仅在请求被拒绝时提示手动重启。

## 10. 使用者的责任

- Daemon 使用自身的环境变量：通过 `PATH` 查找 `waydroid` 和 `open`，通过图形会话的变量启动 Waydroid、Android Emulator 和 PlayCover，通过 `ANDROID_AVD_HOME` 查找自定义位置的虚拟设备，通过代理的变量发送上报。自行配置服务管理器时，需要传入这些变量。
- 自行配置的服务管理器停止 Daemon 时，应只向主进程发送终止信号，例如 systemd 的 `KillMode=process`，否则 Worker 同时被终止，任务不能正常停止，由 Daemon 启动的 Waydroid 和 Android Emulator 也会被结束。时限应长于停止任务的时限，建议 120 秒。超过时限被强制结束时，运行没有结局。
- 自行配置服务管理器时，要支持更新后自动重启，应使用 `maa daemon serve --managed` 并设置正常退出后重启，例如 systemd 的 `Restart=on-success`。否则更新后需手动重启 Daemon。
- 同一台手机的 USB 序列号和网络地址视为两台设备，不能同时使用。
