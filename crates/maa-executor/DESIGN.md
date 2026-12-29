# maa-executor 设计

对外行为见 [SPEC.md](SPEC.md)。

## 1. 组成

```mermaid
flowchart LR
    X["Executor"] -->|open| D["Device"]
    D -->|"移交 Control"| T["运行任务"]
    T -->|"归还 Control"| D
    R["Run"] -->|取消| T
    T -->|状态| R
    T -->|事件| E["Events"]
```

`Control` 包含控制设备所需的全部内容：设备锁、环境、Worker 和上报队列。它始终只有一个所有者，空闲时是 `Device`，运行期间是运行任务，因此两者不会同时操作设备。

加载 Worker 时注册 `Reporter` 的处理函数。它为每份上报启动独立的 Tokio 任务。处理函数和任务各自持有通道的发送端，关闭设备时等待所有发送端释放。等待超时后，仍在运行的任务可以继续发送，直到运行时退出。

每次运行是一个独立的 Tokio 任务，不由调用方读取事件来推动。使用多线程运行时的调用方阻塞时，例如 `maa run | less` 停留在某一页，后续任务和停止任务的时限仍然有效。

`Progress::emit` 先调用 `RunStatus::apply_shared` 更新状态，再发送事件。Daemon 通过 `Run::status` 共享最新快照。只有消息涉及当前任务的明细时，执行器才申请可写的快照。纯日志消息照常发送，无需复制已有的掉落记录和干员图鉴。完整事件流仍可通过 `RunStatus::apply` 重现运行状态。

## 2. 一次运行

以普通 ADB 设备登录后刷理智为例：

```text
检查计划    由 login 生成 StartUp → 启动或复用 Worker → MaaCore 检查 StartUp 和 Fight 的参数
准备设备    连接
StartUp     start → 消息 → Finished
Fight       start → 消息 → Finished
收尾        CloseDown
归还 Control，然后发出 Finished 事件
```

取消的方式取决于当前任务是否已经提交给 MaaCore：

- **提交之前：** 丢弃正在进行的操作。`Worker` 的操作被丢弃时，子进程随之结束。
- **提交之后：** 调用 `Worker::stop`，等待任务结束，超过时限则结束子进程。游戏掉线和设备连接断开时，也用这种方式停止任务。

### 游戏的启停

设备决定如何打开和关闭游戏。默认由 MaaCore 的 `StartUp` 和 `CloseDown` 完成。PlayCover 的连接端口在游戏打开后才可用，因此由执行器先打开应用，关闭仍交给 PlayTools。

Waydroid 在已有会话中用 `waydroid app launch` 打开游戏，让依赖游戏窗口的控制器可以连接。MaaCore 的 `StartUp` 仍可启动游戏，保留切号失败后重启的能力。切号和重登可以复用连接。单独关闭游戏用当前会话的 ADB 地址执行 `am force-stop`。

### AVD 的识别和停止

AVD 的地址由设置决定，因此启动之前就可以按地址排队和加锁。是否正在运行由控制台的端口判断，名称由 `adb emu avd name` 取得。两者都不经过 adb server，因为它刚启动时列出的设备不完整，据此判断会重复启动模拟器。

只有端口拒绝连接才表示模拟器已经退出。收到停止命令后，模拟器先保存快照，这期间连接可能超时或被重置。

### 运行时目标

`DeviceSpec` 在一次打开期间不变。`Target` 只记录可能变化的实例信息。MuMu 和 Waydroid 记录 ADB 地址，雷电记录进程 ID，其他设备使用固定目标。`connect_to` 将设备设置和运行时目标合成 Worker 的 `Connection`。

启动环境时，执行器从等待启动完成的结果中取得 `Target`。直接连接时，`Environment::target` 只读取当前实例信息。模拟器报告 Android 仍在启动时，地址或进程 ID 可能已经可用，因此查询结果分别保留启动状态和连接参数。

运行任务、截图和点击通过 `Control::connect` 建立连接。只有新 Worker 需要准备连接，准备步骤由设备和控制器决定，与运行计划无关。

Waydroid 重启后可能复用原来的 IP。若 ADB 仍保留同一地址的离线连接，`adb connect` 可能报告已连接，MaaCore 却无法读取 UUID。即使用户自行启动 Waydroid 也可能遇到这种情况。因此，连接 ADB 控制器和单独关闭游戏都在连接前调用 `Waydroid::prepare_adb` 清理该地址的离线连接。

### Windows 模拟器的连接

雷电的 ADB 序列号由实例编号决定，可以在启动前按地址加锁。MuMu 的端口可能随重启改变，因此按实例编号加锁，地址变化时更换 Worker。

雷电的截图句柄依赖进程 ID。旧进程退出后，即使 ADB 序列号相同，截图句柄也可能已经失效。因此 `Control` 在进程 ID 变化时重新连接，普通 ADB 控制器也采用相同的判断。

## 3. Worker 的更换

```mermaid
stateDiagram-v2
    [*] --> New: 启动
    New --> Connected: 连接成功
    New --> Broken: 连接失败或被取消
    Connected --> Broken: 任务未成功、连接失效或环境重启
    Broken --> [*]: 关闭
```

每个 Worker 只连接一次。连接失效后，下一次操作前启动新的 Worker。MaaCore 不能检测所有断线（例如 PlayCover），也不能从所有错误中恢复（例如显卡重置），而更换 Worker 只比重新连接多约 0.2 秒。

上次运行留下的连接，先通过截图确认有效，再继续使用。

`Broken` 的 Worker 保留在 `Control` 中，直到它的进程退出，才启动新的 Worker 或由 `close` 释放设备锁。否则两个 MaaCore 进程会同时使用一个 `user_dir`，或者旧进程仍在操作已经释放的设备。

## 4. 掉线后继续

Worker 过滤掉 `StartUp` 自行处理的掉线弹窗。其他任务出现掉线提示后，MaaCore 仍可能报告任务链完成。执行器忽略这次尝试的结局，按剩余任务量和重登策略决定是否继续。续跑沿用原任务的 `Running` 状态。

`TaskPlan` 用 `TaskParams` 将任务类型和参数保存在一起。执行器调用 `TaskParams::build`，按任务类型补充设备的客户端类型、服务器和本次运行的上报设置，直接序列化给 Worker。CLI 的 `--dry-run` 用 profile 中的客户端类型调用同一方法，无需查找设备。

重新登录之前，先由任务的原始参数和 `TaskDetail` 计算剩余部分，没有剩余时不需要登录。MaaCore 每次开始任务都重新计数，因此从各项上限中减去 `TaskDetail` 的累计数量。`TaskDetail` 在多次执行之间持续累计，再次掉线时计算方法不变。

只有能够确定剩余部分的任务才会继续，新的任务类型默认不继续。MaaCore 崩溃后不继续任何任务，因为最后的消息可能已经丢失，继续执行可能超额使用理智药或源石。
