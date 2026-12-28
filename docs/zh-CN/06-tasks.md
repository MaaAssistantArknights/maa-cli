# 自定义任务

将任务按执行顺序写入同一个文件，保存在[配置目录](03-profile.md#配置目录)的 `tasks` 子目录中。任务名是去掉扩展名的文件名。

第一次编写任务文件，可以从[快速开始的 `daily.yaml`](02-quickstart.md#自定义任务) 入手。修改后，用 `maa run daily --dry-run` [预览任务](05-commands.md#自定义任务)。

| 你想做什么 | 用法 |
| --- | --- |
| 固定刷 1-7 | 在 [`params`](#基本结构) 中设置 `stage` |
| 只在周一作战 | 用 [`if`](#条件) 限制作战日期 |
| 周一刷 1-7，其他时间刷另一关 | 用 [`overrides`](#根据条件修改参数) 按条件修改关卡 |
| 每次运行前选择关卡 | 在 [`inputs`](#运行时输入参数) 中定义 `stage` |
| 在命令行指定这次刷哪一关 | 用 [`-S`](#提前回答) 提前回答 |
| 早晚刷不同的关卡 | 给[不同的定时计划](07-background.md#为计划传递参数)指定不同的关卡 |
| 依次登录多个账号 | 在 [`sessions`](#多个账号) 中分别设置 |

## 基本结构

下面的任务依次在 1-7 作战、到信用商店购物、领取奖励。

```yaml
version: 2
start_game: true # 执行任务前启动游戏并登录，默认为 true
close_game: true # 执行所有任务后关闭游戏，默认为 true

tasks:
  - type: Fight    # 任务的类型
    name: 理智作战 # 显示的名字，默认为任务的类型
    params:        # 任务的参数
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [招聘许可, 龙门币]
  - type: Award
```

`tasks` 中的每一项用 `type` 指定任务类型，`name` 指定显示名称，`params` 设置参数。完整列表见 [MAA 集成文档][task-types]。

- 临时跳过任务：在该任务的 `params` 中设置 `enable: false`。
- 指定文件：`filename` 可以只写文件名。基建计划放在 `$MAA_CONFIG_DIR/infrast`，保全派驻作业放在 `$MAA_CONFIG_DIR/ssscopilot`，均使用 JSON 格式。
- 设置客户端和上报：统一在 [profile](03-profile.md#profile) 中配置。任务参数不接受 `client_type`、`server`、`report_to_penguin`、`penguin_id`、`report_to_yituliu` 和 `yituliu_id`。

maa-cli 会检查已知参数的类型、取值范围和列表项。比如 `formation_index` 用 `0` 表示当前编队，`1` 到 `4` 指定编队。作业的 `loop_times` 至少为 `1`，基建的 `threshold` 在 `0` 到 `1` 之间。公招的 `recruitment_time` 只接受 3 到 6 星，每项为 60 到 540 分钟。固定值、条件覆盖、提问的默认值、选项和回答都遵守同样的限制。遇到未知参数名时，maa-cli 会发出警告，仍将参数传给 MaaCore。

应用 `overrides` 并取得回答后，maa-cli 会检查本次要执行的任务是否满足参数之间的约束。例如，`Roguelike` 的 `mode: 5` 仅适用于 `theme: Sami`。用 `maa run daily --dry-run` 可以提前检查。依赖游戏资源的限制仍由 MaaCore 判断，例如旧版资源只支持最高 6 倍代理。

## 启动和关闭游戏

默认情况下，maa-cli 在任务开始前启动游戏并登录，全部任务结束后关闭游戏。要改变这一行为，修改文件顶层的以下字段。在 `tasks` 中添加 `StartUp` 或 `CloseDown` 会报错。

| 字段 | 默认值 | 设为 `false` 时 |
| --- | --- | --- |
| `start_game` | `true` | 不启动游戏，直接操作正在运行的游戏 |
| `close_game` | `true` | 任务结束后保持游戏开启 |

如果没有需要执行的任务（例如所有条件均不满足），maa-cli 不会启动游戏。单个任务失败不影响后续任务，结束后仍按 `close_game` 设置处理。按 `Ctrl+C` 中断时，游戏保持开启。

单独启动或关闭游戏可用 `maa startup` 或 `maa closedown`。

## 条件

在任务上设置 `if`，条件不满足时跳过该任务。所有条件只在启动任务时判断一次。例如，以下任务只在本机时间每天 16:00 至午夜之间进入信用商店购物：

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

| 条件 | 示例 |
| --- | --- |
| 一周里的某几天 | `{ weekdays: [Mon, Wed, Fri] }` |
| 每天的某个时间段 | `{ time_from: "16:00", time_until: "23:00" }` |
| 某个日期范围 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| [自定义周期](#自定义周期)里的某一天 | `{ divisor: 3, remainder: 1 }` |
| 是否有开放活动 | `{ on_side_story: true }` |
| 全部条件都满足 | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| 任一条件满足 | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| 条件不满足 | `{ not: { weekdays: [Sat, Sun] } }` |

每个 `if` 只能写一种条件。组合多个条件时，用 `all` 表示全部满足，`any` 表示至少满足一个。

时间段和日期范围都包含起点、不含终点，也可以只指定起点或终点。时间段可跨午夜，例如 `{ time_from: "22:00", time_until: "04:00" }` 表示当天 22:00 至次日 04:00。

`on_side_story` 依赖活动信息。maa-cli 运行任务时会自动下载，也可用 `maa hot-update` 手动更新。用 `maa activity` 查看当前开放的活动。

### 时区

条件默认使用本机时区，每天从 00:00 开始。用 `timezone` 可以指定其他时间，支持以下取值：

| `timezone` | 使用的时间 | 一天的开始 |
| --- | --- | --- |
| 省略或 `Local` | 本机时区 | 00:00 |
| `Game` | profile 中[客户端](03-profile.md#客户端)服务器的游戏时间 | 04:00 |
| 整数（-12 到 14） | UTC 小时偏移量，如 `8` 表示 UTC+8 | 00:00 |

例如，按游戏时间判断是否为周二（官服周二 03:00 仍算周一）：

```yaml
if: { weekdays: [Tue], timezone: Game }
```

任务文件中不能填写 `Official` 等客户端名称。用 `all`、`any`、`not` 组合条件时，要给每个子条件分别设置 `timezone`。

### 自定义周期

每隔几天执行一次的任务，用 `divisor` 指定周期天数，`remainder` 指定周期中的第几天（从 0 开始）。例如，`{ divisor: 3, remainder: 1 }` 在每个三天周期的第二天成立。

查看今天在三天周期中对应的 `remainder`（按本机时间）：

```bash
maa remainder 3
```

条件设置了 `timezone` 时，查询时也要用 `--timezone` 指定相同的时间：`Local` 或整数直接填写，`Game` 则换成客户端名称。例如，玩官服时运行 `maa remainder 3 --timezone Official`。

## 根据条件修改参数

用 `overrides` 在指定条件下修改任务参数。每项用 `if` 指定条件，用 `params` 指定要修改的参数。默认只应用第一项满足条件的配置；都不满足时，仍按原参数执行。

例如，有活动时使用游戏中当前或上次选中的关卡；没有活动时，周二、四、六选择 CE-6，其余时间选择 1-7。关卡按游戏日期开放，所以按星期选择关卡的 `weekdays` 条件要加 `timezone: Game`。

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
      - if: { weekdays: [Tue, Thu, Sat], timezone: Game }
        params: { stage: CE-6 }
```

### 多个条件同时生效

将 `override_strategy` 设为 `merge` 后，所有满足条件的配置按顺序生效。例如，按游戏日期的周二、四、六选择 CE-6，按本机时间的周末使用一天内过期的理智药。周六两项都生效。

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat], timezone: Game }
        params: { stage: CE-6 }
      - if: { weekdays: [Sat, Sun] }
        params: { medicine_expire_days: 1 }
```

同一参数出现多次时，`drops` 等对象逐层合并，其他值（包括数组）以后面的值为准。

## 运行时输入参数

需要在运行时指定的参数写在 `inputs` 中，键名就是参数名。例如，从列表中选择关卡，再输入理智药数量：

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage               # 用于提前回答
        description: 作战的关卡 # 提示中显示的描述，默认为参数名
        options:                # 可选的值，可以加上描述
          - "1-7"
          - { value: CE-6, description: 龙门币 }
        default_index: 1        # 默认选项的序号，从 1 开始
        allow_custom: true      # 允许输入其他值，默认为 false
      medicine:
        id: medicine
        type: int               # 值的类型：bool、int、float 或 string
        default: 0              # 默认值
```

如果 `enable` 需要输入，maa-cli 会先询问它，再按任务定义中的参数顺序询问其余已知参数，最后按名称排序询问未知参数。调整配置文件中各项的顺序不会改变提问顺序。按回车可使用默认值。没有默认值时必须输入答案。

### 输入类型和默认值

- 有 `options` 时，用 `default_index` 指定默认选项；没有 `options` 时，用 `default` 指定默认值。
- 能从选项或默认值推断类型时，可省略 `type`。
- 任务的 `params` 和 `inputs` 不能包含同名参数。可以[根据条件跳过提问](#根据条件跳过提问)。

使用 `--batch` 或在没有终端的环境中运行时，maa-cli 不会询问。未提前回答的输入使用默认值，没有默认值时报错。

### 提前回答

用 `-S <id>=<值>` 指定答案，运行时不再询问该项。比如，[快速开始](02-quickstart.md#自定义任务)中的 `daily` 定义了 `id: stage`，可以这样指定关卡：

```bash
maa run daily -S stage=1-7
```

一条命令可以多次使用 `-S`。把[上面的双输入示例](#运行时输入参数)保存为 `tasks/fight.yaml`，就能同时指定关卡和理智药用量上限：

```bash
maa run fight -S stage=1-7 -S medicine=3
```

如果任务文件中没有对应的 `id`，maa-cli 会报错。如果答案未使用（例如任务被跳过），则会发出警告。

### 根据条件跳过提问

每项 `overrides` 只接受 `if` 和 `params`。条件满足时，固定值会跳过对应的提问，提前指定的答案也不会生效。以下示例在活动期间不询问关卡，周日将理智药使用上限固定为 5。

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # 有活动时不需要选择关卡
      - if: { on_side_story: true }
        params: { stage: "" }
      # 周日不询问理智药数量
      - if: { weekdays: [Sun] }
        params: { medicine: 5 }
```

如果旧配置在 `overrides` 中写了 `inputs`，请把问题移到任务的 `inputs` 中。要按条件使用不同的默认值或选项，可拆成多个 `if` 条件互斥的任务。

## 多个账号

用 `sessions` 列出账号，maa-cli 会按顺序登录并执行任务。登录失败时跳过该账号，继续下一个。`account` 的写法与 [profile 中的账号](03-profile.md#账号)相同。设置 `sessions` 后，profile 中的 `account` 不再生效。

切换账号需要重新登录，不能设置 `start_game: false`。国际服和日服不支持切换账号。同一任务文件中的账号必须在同一服务器；官服和 B 服需分别创建 profile，分开运行。

以下示例中，前两个账号都执行理智作战和信用商店购物。第一个账号运行时选择关卡，第二个账号指定 CE-6，第三个账号只执行公开招募。

```yaml
version: 2

tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
  - type: Mall
    params: { shopping: true }

sessions:
  - account: "1234"
  - account: "5678"
    set: { stage: CE-6 } # 回答 id 为 stage 的输入
  - account: "9012"
    tasks:               # 代替上面的 tasks
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- 默认执行顶层 `tasks`。账号下的 `tasks` 会替换整份顶层任务列表。
- 用 `set` 按输入 `id` 为单个账号提前回答。命令行 `-S` 对所有账号生效，优先于 `set`。
- 未提前回答的参数会按账号分别询问。

## 例子

### 日常

下面是一份比[快速开始](02-quickstart.md#自定义任务)更完整的任务清单。也可以参考仓库中的[日常任务示例](../../examples/tasks/daily.yaml)，其中还演示了如何在周日使用即将过期的理智药。

这份清单依次执行基建换班、理智作战、公开招募、信用商店购物和领取奖励。没有活动时，在运行时选择关卡；有活动时，使用游戏中当前或上次选中的关卡，需提前在游戏中选好。信用商店购物仅在本机时间 16:00 至午夜之间执行。

```yaml
version: 2

tasks:
  - type: Infrast
    params:
      facility: [Mfg, Trade, Control, Power, Reception, Office, Dorm]
      drones: Money
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6, AP-5], default_index: 1, allow_custom: true }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
  - type: Recruit
    params: { refresh: true, select: [4, 5], confirm: [3, 4, 5], times: 4 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true, buy_first: [招聘许可, 龙门币], blacklist: [碳, 家具] }
  - type: Award
```

### 两天六班的基建

每天换班三次，两天轮换六套方案。将六套方案写入 `$MAA_CONFIG_DIR/infrast/normal.json`，用 `plan_index` 选择方案，编号从 0 开始。

下表按游戏时间计算，一天从 04:00 开始，晚班跨过午夜后仍使用同一套方案，所以下面的周期条件和时间条件都写了 `timezone: Game`。

| 班次 | 第一天（余数 0） | 第二天（余数 1） |
| --- | --- | --- |
| 04:00–12:00 | 方案 0 | 方案 3 |
| 12:00–20:00 | 方案 1 | 方案 4 |
| 20:00–次日 04:00 | 方案 2 | 方案 5 |

用 `maa remainder 2 --timezone` 加客户端名称查看今天对应哪一列，客户端名称用 profile 中的 `client_type`。例如官服用：

```bash
maa remainder 2 --timezone Official
```

maa-cli 不读取方案文件中的时间段。下面的 `if` 只决定运行时选哪套方案。要自动换班，还需按[本机时间添加定时计划](07-background.md#定时运行)。

```yaml
version: 2
tasks:
  - type: Infrast
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # 位于 $MAA_CONFIG_DIR/infrast
    overrides:
      # 第一天
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 2 }
      # 第二天
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 5 }
```

[task-types]: https://maa.plus/docs/zh-cn/protocol/integration.html#任务类型一览
