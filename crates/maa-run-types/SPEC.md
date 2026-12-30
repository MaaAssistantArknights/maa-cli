# maa-run-types 规范

`maa-run-types` 提供生产者和消费者共用的运行数据。所有公开数据都支持 Serde 序列化和反序列化，使用时不需要加载 MaaCore、启动 Worker 或连接 Daemon。

## 功能选择

| Cargo feature | 公开数据 | 用途 |
| --- | --- | --- |
| 默认 | `callback::Event`、`RunEvent`、`RunStatus`、`RunInfo`、`RunMessage` 和相关明细 | 读取、显示和归并运行进度 |
| `device` | `DeviceSpec`、`DeviceKind`、`CoreSpec`、`Connection`、`Controller`、`OcrDevice` | 描述设备、资源和连接设置 |
| `schema` | `device`、控制器配置以及 `plan` 中共享运行设置的 JSON Schema（如 `AutoReconnect`） | 生成配置文件的 Schema |
| `plan` | `device` 的全部类型、`RunPlan`、`TaskParams`、`Submission` 和 `WhenBusy` 等 | 构造运行计划、初始状态和提交参数 |

`plan` 使用 `maa-task-params` 的强类型参数，不启用模板或 JSON Schema。调用方可将设备和计划交给 [Executor](../maa-executor/SPEC.md)，也可将 `Submission` 序列化为 [Daemon](../maa-daemon/SPEC.md) 的 `run.submit` 请求的完整 `params`。提交方负责检查配置和解析路径，接收方负责检查本机环境、加锁及执行任务。

## 设备与连接

`DeviceSpec` 包含 `core`、`client_type` 和 `device`。每种 `DeviceKind` 携带可用的控制器及其参数。MuMuPro 和 Androws 在读取配置时解析为 `Generic` 的 ADB 连接。启动环境的策略属于 `RunPlan`。

执行器在连接前补齐运行时信息，生成包含 `client_type` 和 `controller` 的 `Connection`。只有 Worker 将 `Controller` 转成 MaaCore 使用的触控方式、连接名和额外参数。MuMu 和 Waydroid 的 ADB 地址在运行时查询。雷电的 ADB 序列号由实例编号决定，只有截图增强控制器的连接参数包含运行时查询的进程 ID。

## 任务参数

`TaskParams` 保存任务类型和调用方已确定的参数。账号由 `SessionPlan.login` 指定，企鹅物流和一图流的上报设置由 `RunPlan.report` 指定。将 `DeviceSpec.client_type` 传给 `RunPlan::task_context` 即可取得 `TaskParams::build` 所需的上下文。生成的 MaaCore 参数只用于执行和预览，不写回计划。

## 运行进度

`callback` 重新导出 `maa-callback`。[Worker](../maa-worker/SPEC.md) 将流程步骤归并为 `callback::Step`。执行器将步骤、连接信息、子任务错误和附加信息连同任务位置放入 `RunEvent::Message`。执行器根据任务链回调和掉线情况判断任务状态，单独发出 `RunEvent::Task`。

从 `RunStatus::new(&plan)` 或同一时刻的状态快照开始，按顺序对之后的每个 `RunEvent` 调用一次 `RunStatus::apply`。任务位置从 0 开始，有登录任务时它占据会话的第一个位置。没有位置的消息只用于展示。重试同一个任务时沿用原位置，累计明细，保留首次开始时间。

`TaskStatus.detail` 用 `TaskDetail` 枚举表示任务类型和结果。没有明细的任务只发送类型名，例如 `"Mall"`。有明细的任务用类型名作为键，例如 `{"Recruit":{"detected":[]}}`。运行中的明细随回调更新，运行结束后保留最终值。

- 作战目标取自原始计划，未设次数上限时为 `null`。开战次数用于掉线续跑，完成次数按 `BattleSettled` 统计，两者都按连战场数累计。理智保留最近一次识别值和时间，理智药按 `UseMedicine` 确认的数量计入。
- 一条掉落明细对应一次识别到的结算，可能包含多场战斗。实时日志与结算明细都按物品名称和 ID 合并同一种物品。累计掉落由明细求和。如果回调中缺少物品 ID，则整次结算的掉落无法解析，不影响已完成的场数。
- 仓库和干员识别保留最近一次扫描结果。干员图鉴 `all_opers` 包含所有干员及其持有标记 `own`，`own_opers` 记录已识别干员的等级、精英化阶段和潜能等信息。`done` 表示收到了最后一次扫描回调。扫描尚未结束或任务失败时，`own: false` 可能表示尚未识别到该干员。

未知和格式错误的事件仅用于诊断。

Daemon 订阅返回 `RunInfo` 快照和用于展示的 `RunMessage`，可能合并中间状态、丢弃过期消息。客户端以最新快照为准，不能用订阅消息重建状态。

## 数据边界

运行事件和状态不包含完整计划、任务参数、原始回调或上报请求。会话名称由提交方指定，maa-cli 使用配置中的账号。切换账号的事件携带 MaaCore 识别到的账号名。
