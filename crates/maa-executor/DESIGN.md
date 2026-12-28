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

所有进度都经过 `Progress::emit`。它先调用 `maa-run-types` 的 `RunStatus::apply`，再发送同一个 `RunEvent`。执行器、Daemon 和重放完整事件流的客户端使用同一套归并逻辑。

## 2. 一次运行

以登录后刷理智为例：

```text
检查计划    由 login 生成 StartUp，MaaCore 检查 StartUp 和 Fight 的参数
准备设备    启动环境 → 必要时启动游戏 → 连接 Worker
StartUp     start → 消息 → Finished
Fight       start → 消息 → Finished
收尾        CloseDown
归还 Control，然后发出 Finished 事件
```

取消的方式取决于当前任务是否已经提交给 MaaCore：

- **提交之前：** 丢弃正在进行的操作。`Worker` 的操作被丢弃时，子进程随之结束。
- **提交之后：** 调用 `Worker::stop`，等待任务结束，超过时限则结束子进程。游戏掉线和设备连接断开时，也用这种方式停止任务。

### AVD 的识别和停止

AVD 的地址由设置决定，因此启动之前就可以按地址排队和加锁。是否正在运行由控制台的端口判断，名称由 `adb emu avd name` 取得。两者都不经过 adb server，因为它刚启动时列出的设备不完整，据此判断会重复启动模拟器。

只有端口拒绝连接才表示模拟器已经退出。收到停止命令后，模拟器先保存快照，这期间连接可能超时或被重置。

### 运行时目标

`DeviceSpec` 在一次打开期间不变。`Target` 只记录可能变化的实例信息。固定连接只要设备配置没变就可复用，Windows 模拟器还要比较地址和进程 ID，Waydroid 还要比较地址和显示套接字。`connect_to` 将设备设置和运行时目标合成 Worker 的 `Connection`。

Waydroid 的 Linux 控制单元只能截图和输入。执行器按 ADB 地址启动游戏，等待 Android 报告 Activity 启动成功后再连接画面。登录预检、切号和掉线重登使用相同的 `StartUp` 参数。直接关闭游戏只需要就绪的 Android 实例。

### Windows 模拟器的连接

雷电的 ADB 序列号由实例编号决定，可以在启动前按地址加锁。MuMu 的端口可能随重启改变，因此先按实例编号加锁。取得地址后，`Control` 再获取对应的 ADB 设备锁。更换地址时，先等待使用旧地址的 Worker 退出，再释放旧锁。

雷电的截图句柄依赖进程 ID。复用连接时，`Control` 将管理器报告的地址和进程 ID 与 Worker 连接时的值比较。旧进程退出后，即使 ADB 序列号相同，截图句柄也可能已经失效。

## 3. Worker 的更换

```mermaid
stateDiagram-v2
    [*] --> New: 启动
    New --> Connected: 连接成功
    New --> Broken: 连接失败或被取消
    Connected --> Broken: 任务未成功、操作失败或环境重启
    Broken --> [*]: 关闭
```

每个 Worker 只连接一次。出现任何失败后，下一次操作前启动新的 Worker，不区分失败的原因：MaaCore 不能检测所有断线（例如 PlayCover），也不能从所有错误中恢复（例如显卡重置），而更换 Worker 只比重新连接多约 0.2 秒。

上次运行留下的连接，先通过截图确认有效，再继续使用。

`Broken` 的 Worker 保留在 `Control` 中，直到它的进程退出，才启动新的 Worker 或由 `close` 释放设备锁。否则两个 MaaCore 进程会同时使用一个 `user_dir`，或者旧进程仍在操作已经释放的设备。

## 4. 掉线后继续

执行器和 CLI 共用 `Event::is_game_offline`，根据开始的步骤和任务链判断掉线。`StartUp` 会处理该提示并重新登录，其他任务则在此结束，而且 MaaCore 通常仍报告完成。因此检测到掉线后，不再采用 MaaCore 报告的结局。

`TaskPlan` 用 `TaskParams` 将任务类型和参数保存在一起。向 Worker 提交任务时，执行器从同一个变体取得任务类型，并只将其中的参数对象序列化给 MaaCore。

重新登录之前，先由任务的原始参数和 `TaskDetail` 计算剩余部分，没有剩余时不需要登录。MaaCore 每次开始任务都重新计数，因此从各项上限中减去 `TaskDetail` 的累计数量。`TaskDetail` 在多次执行之间持续累计，再次掉线时计算方法不变。

只有能够确定剩余部分的任务才会继续，新的任务类型默认不继续。MaaCore 崩溃后不继续任何任务，因为最后的消息可能已经丢失，继续执行可能超额使用理智药或源石。
