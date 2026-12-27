# maa-run-types 规范

`maa-run-types` 提供生产者和消费者共用的运行数据。所有公开数据都支持 Serde 序列化和反序列化，使用时不需要加载 MaaCore、启动 Worker 或连接 Daemon。

## 功能选择

| Cargo feature | 公开数据 | 用途 |
| --- | --- | --- |
| 默认 | `CoreEvent`、`RunEvent`、`RunStatus`、`RunInfo`、`RunMessage` 和相关明细 | 读取、显示和归并运行进度 |
| `device` | `DeviceSpec`、`Env`、`CoreSpec`、`Connection`、`OcrDevice` | 描述设备、资源和连接设置 |
| `plan` | `device` 的全部类型、`RunPlan`、`TaskParams`、`Submission` 和 `WhenBusy` 等 | 构造运行计划、初始状态和提交参数 |

`plan` 使用 `maa-task-params` 的强类型参数，不启用模板或 JSON Schema。调用方可将设备和计划交给 [Executor](../maa-executor/SPEC.md)，也可将 `Submission` 序列化为 [Daemon](../maa-daemon/SPEC.md) 的 `run.submit` 请求的完整 `params`。检查本机环境和路径、加锁及执行任务由接收方负责。

## 运行进度

[Worker](../maa-worker/SPEC.md) 从 MaaCore 回调中提取 `CoreEvent`。执行器将它和任务位置一起放入 `RunEvent::Message`，并单独发出阶段变化、任务状态变化和错误。任务报告完成时，游戏可能已经掉线，任务结局以执行器发出的状态为准。

从 `RunStatus::new(&plan)` 或同一时刻的状态快照开始，按顺序对之后的每个 `RunEvent` 调用一次 `RunStatus::apply`。任务位置从 0 开始，有登录任务时它占据会话的第一个位置。没有位置的消息只用于展示。重试同一个任务时沿用原位置，累计明细，保留首次开始时间。

`CoreEvent::Unknown` 和 `CoreEvent::Malformed` 仅用于诊断，分别表示未识别的消息和无法解码的消息。两者都不更新任务状态、统计或剩余额度。

Daemon 订阅返回 `RunInfo` 快照和用于展示的 `RunMessage`，可能合并中间状态、丢弃过期消息。客户端以最新快照为准，不能用订阅消息重建状态。

## 数据边界

设备和计划可能包含账号、上报 ID 和本机路径。公开事件和状态不包含计划、任务参数、原始回调或上报请求。切换账号的事件只携带掩码。调用方应避免在运行、会话和任务的显示名称中填写私密信息。
