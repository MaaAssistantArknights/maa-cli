# 自定义任务

一次日常运行通常包含多项任务，例如先换班，再作战，最后领取奖励。任务文件规定这些任务的顺序和参数。[profile](03-profile.md#profile) 指定设备和游戏客户端，同一份任务文件可以在不同设备上使用。

本章介绍 v2 任务文件。首次配置可参考[快速开始](02-quickstart.md#自定义任务)，已有 v1 配置请参阅[迁移指南](09-migration.md#迁移-v1-配置)。

## 基本结构

任务文件保存在[配置目录](03-profile.md#配置目录)的 `tasks/` 下。文件名去掉扩展名即为 `maa run` 使用的任务名。例如，将刷固源岩和领取奖励的任务保存为 `tasks/rock.yaml`，即可用 `maa run rock` 执行。

```yaml
version: 2
tasks:
  - type: Fight
    params:
      stage: "1-7"
      times: 3
  - type: Award
```

`version` 指定配置格式，`tasks` 按执行顺序列出各项任务。这份配置在 1-7 作战三次，然后领取任务奖励。作战次数只影响 `Fight`，`Award` 仍只执行一次。

| 任务字段 | 含义 |
| --- | --- |
| `type` | 任务类型，必填，区分大小写。请按 [MAA 集成文档][task-types] 中的名称填写，如 `Fight`、`SSSCopilot` |
| `name` | 显示名称，默认为任务类型 |
| [`if`](#条件) | 决定是否执行这项任务 |
| `params` | 任务的固定参数 |
| [`overrides`](#根据条件修改参数) | 在特定条件下修改参数 |
| [`inputs`](#运行时输入参数) | 在运行前由用户或脚本提供的参数 |

## 执行计划

运行自定义任务时，maa-cli 先为每个账号生成执行计划，再按计划操作设备。对 `tasks` 中的每一项，maa-cli 依次进行以下处理：

1. 判断任务的 `if`。条件不成立时跳过整项任务，也不询问它的参数。
2. 以 `params` 为基础，应用符合条件的 `overrides`。
3. 先确定是否执行任务。任务默认启用。若 `enable` 为 `false`，跳过这项任务，否则继续询问 `inputs` 中尚未确定的参数。
4. 检查最终的参数组合，将任务加入执行计划。

所有时间条件都按生成计划时的同一时刻判断。例如，信用商店购物的条件是 16:00 以后，15:50 提交的任务即使排队到 16:10 才开始执行，也会跳过购物。

```bash
maa run rock --dry-run
```

`--dry-run` 只[预览执行计划](05-commands.md#执行计划)，不会连接设备。正式运行时会重新生成计划，条件和输入的变化都可能影响结果。

### 任务参数

读取任务文件时，maa-cli 会检查参数名、类型和取值范围。固定参数、条件覆盖、输入选项和默认值都遵循同一套规则。例如，`formation_index` 为 `0` 时使用当前编队，`1` 至 `4` 分别指定四个编队。如果在 `params`、`inputs` 或 `overrides` 中写了当前任务不支持的参数，maa-cli 会报错。

在 YAML 和 JSON 中，可选参数写成 `null` 等同于省略。在 `overrides` 中写 `times: null` 会保留原来的次数。

有些限制取决于多个参数，需要等参数全部确定后才能检查。例如，肉鸽任务的 `mode: 5` 只能与 `theme: Sami` 搭配。自动战斗（`Copilot`）只有在用 `filename` 指定单份作业时才能设置 `loop_times`，最小值为 `1`。同时指定 `filename` 和 `copilot_list` 时，只执行 `filename` 指定的作业。受资源版本限制的功能仍以 MaaCore 实际支持的范围为准。

客户端和上报设置统一写在 profile 中。任务的 `params` 不接受 `client_type`、`server`、`report_to_penguin`、`penguin_id`、`report_to_yituliu` 和 `yituliu_id`。

任务的 `filename` 可以使用绝对路径或相对路径。相对路径从配置目录下对应的子目录开始查找，基建计划为 `infrast/`，自动战斗作业为 `copilot/`，保全派驻作业为 `ssscopilot/`。这些文件均为 JSON 格式。

自动战斗的 `copilot_list` 中，每个 `filename` 都相对于 `copilot/`，干员数据文件 `operbox_data_path` 也使用这个目录。悖论模拟的 `filename` 和 `list` 中的作业路径相对于 `paradoxcopilot/`。绝对路径保持不变。

## 启动和关闭游戏

默认情况下，maa-cli 在第一项任务开始前启动游戏并登录，全部任务结束后关闭游戏。这两个步骤由任务文件的顶层字段控制。在 `tasks` 列表中添加 `StartUp` 或 `CloseDown` 会报错。

| 字段 | 默认值 | 设为 `false` 时 |
| --- | --- | --- |
| `start_game` | `true` | 直接操作已打开的游戏，沿用当前账号 |
| `close_game` | `true` | 任务结束后保持游戏开启 |

例如，在游戏主界面手动运行一次基建换班，结束后继续游戏：

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Infrast
    params:
      facility: [Mfg, Trade, Control, Power, Reception, Office, Dorm]
```

所有任务都被跳过时，maa-cli 不会启动游戏。单项任务失败后会继续执行后续任务，最后仍按 `close_game` 的设置处理。按 `Ctrl+C` 中断运行时，游戏保持开启。

单独启动或关闭游戏可使用 `maa startup` 或 `maa closedown`。模拟器的[启动和停止](04-devices.md#启动和停止模拟器)另由设备设置控制。

## 条件

任务的 `if` 决定是否执行该任务。省略 `if` 时，任务不受条件限制。例如，每次运行都领取任务奖励，只有在本机时间 16:00 至午夜之间运行时才先去信用商店购物：

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
  - type: Award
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

每个 `if` 只能包含一种条件。要同时限制星期和时间，可用 `all` 组合两个条件：

```yaml
if:
  all:
    - weekdays: [Sat, Sun]
    - time_from: "16:00"
```

时间段和日期范围均包含起点、不含终点，也可以只指定一端。时间段可以跨越午夜，例如 `{ time_from: "22:00", time_until: "04:00" }` 表示从当晚 22:00 到次日 04:00 前。

`on_side_story` 根据当前客户端的活动信息判断。maa-cli 会在运行时尝试更新活动信息，也可通过 `maa hot-update` 手动更新、`maa activity` 查看当前活动。

### 时区

`timezone` 决定时间条件使用的时区。星期和自定义周期还受每日换日时间的影响。

| `timezone` | 时区 | 换日时间 |
| --- | --- | --- |
| 省略或 `Local` | 本机时区 | 00:00 |
| `Game` | profile 中[客户端](03-profile.md#客户端)对应的服务器时区 | 04:00 |
| -12 到 14 的整数 | 相对于 UTC 的小时偏移量，如 `8` 表示 UTC+8 | 00:00 |

官服周二凌晨 03:00 仍属于游戏里的周一。按关卡开放日期选择任务时，应使用游戏日期：

```yaml
if: { weekdays: [Tue], timezone: Game }
```

`Game` 只改变星期和周期的换日时间，时刻仍按服务器的钟表时间填写。例如，官服的 `time_from: "16:00"` 搭配 `timezone: Game` 表示北京时间 16:00。

组合条件时，各子条件分别指定 `timezone`。配置中不能用 `Official` 等客户端名称代替 `Game`。

### 自定义周期

`divisor` 是周期的天数，`remainder` 是当天在周期内的序号，从 0 开始。例如，`{ divisor: 3, remainder: 1 }` 在每个三天周期的第二天成立。

周期与创建任务的日期无关。若要从今天开始每三天执行一次，先查询今天的序号，再将结果填入 `remainder`：

```bash
maa remainder 3
```

查询与任务条件应使用同一时区。`maa remainder` 默认按本机时间计算，`--timezone` 接受 `Local`、整数偏移量或客户端名称。任务使用 `timezone: Game` 时，命令行应指定对应客户端，例如官服使用 `maa remainder 3 --timezone Official`。

## 根据条件修改参数

`overrides` 只修改参数。与任务本身的 `if` 不同，即使没有一项覆盖条件成立，任务仍会按原参数执行。

例如，周二、周四和周六在 CE-6 获取龙门币，其余时间在 1-7 收集固源岩。无论选择哪一关，都作战三次：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7", times: 3 }
    overrides:
      - if: { weekdays: [Tue, Thu, Sat], timezone: Game }
        params: { stage: CE-6 }
```

每项覆盖只包含 `if` 和 `params`。默认的 `override_strategy: first` 只应用第一项满足条件的配置，因此应把优先级高的条件写在前面。

### 多个条件同时生效

`override_strategy: merge` 按书写顺序应用所有满足条件的配置。下面在选关的基础上增加了周末作战六次的设置。游戏日期为周六时，两项条件都成立，最终在 CE-6 作战六次。

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7", times: 3 }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat], timezone: Game }
        params: { stage: CE-6 }
      - if: { weekdays: [Sat, Sun], timezone: Game }
        params: { times: 6 }
```

多次设置同一参数时，`drops` 等对象逐层合并，其他值（包括数组）以后面的值为准。

## 运行时输入参数

固定参数写在 `params` 中，每次运行前需要选择或填写的参数写在 `inputs` 中。两者不能包含同名参数。

以下 `tasks/fight.yaml` 在运行前询问关卡和作战次数。直接按回车，默认在 1-7 作战一次。

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage
        description: 作战关卡
        options:
          - "1-7"
          - { value: CE-6, description: 龙门币 }
        default_index: 1
        allow_custom: true
      times:
        id: times
        default: 1
```

### 输入类型和默认值

输入值的类型由任务参数决定。例如，`times: {}` 表示运行前询问作战次数，不设默认值。布尔参数（如 `enable`）只接受是或否，不能设置 `options`。

| 字段 | 用途 |
| --- | --- |
| `id` | 供命令行或账号设置引用的输入标识 |
| `description` | 提问时显示的说明，默认为参数名 |
| `default` | 自由输入时的默认值 |
| `options` | 可选值列表。每个选项可以只写值，也可以用 `value` 和 `description` 附加说明 |
| `default_index` | 默认选项的序号，从 1 开始 |
| `allow_custom` | 是否允许输入列表以外的值，默认为 `false` |

若 `enable` 需要输入，maa-cli 会先询问是否执行该任务。选择执行后，maa-cli 按任务定义中的顺序询问其余参数。调整配置文件中的书写顺序不会改变提问顺序。

使用 `--batch` 或在没有交互终端的环境中运行时，maa-cli 对尚未回答的输入采用默认值。缺少默认值时，命令会报错。

### 提前回答

`-S <id>=<值>` 为指定输入提供答案。一条命令可多次使用 `-S`。例如，按上面的配置在 1-7 作战三次：

```bash
maa run fight -S stage=1-7 -S times=3
```

这里的 `fight` 是自定义任务文件名。`maa fight` 则是[预定义命令](05-commands.md#预定义任务)，直接接受关卡和次数。

指定不存在的 `id` 会报错。若输入存在但没有用到答案，例如任务被跳过，maa-cli 会发出警告。

### 根据条件跳过提问

参数覆盖先于提问生效。若 `overrides` 已为某个参数指定了固定值，maa-cli 不再询问该参数，也不会使用为它预先提供的答案。

例如，活动期间沿用游戏中当前或上次选中的关卡，其他时间再询问关卡：

```yaml
version: 2
tasks:
  - type: Fight
    params: { times: 1 }
    inputs:
      stage: { id: stage, default: "1-7" }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
```

`stage: ""` 不会自动选择活动关卡。请先在游戏中选好要刷的关卡。若不同条件下需要不同的默认值或选项，可将任务拆成多项，分别设置互斥的 `if` 条件。

## 多个账号

`sessions` 指定依次登录的账号，取代 profile 中的 `account`。账号的写法见[账号](03-profile.md#账号)。登录失败时跳过该账号，继续下一个。

同一份任务文件中的账号必须属于同一服务器。官服和 B 服需分别创建 profile，分开运行。国际服和日服不支持自动切换账号。配置了 `sessions` 后不能设置 `start_game: false`。

例如，两个官服账号都需要作战和领奖，主账号在 1-7 作战六次，另一个账号只作战一次：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    inputs:
      times: { id: times, default: 1 }
  - type: Award

sessions:
  - account: "1234"
    set: { times: 6 }
  - account: "5678"
```

每个账号默认使用顶层的 `tasks`。在某个账号下单独写 `tasks` 会替换整份列表，例如只领取奖励的账号可以设置 `tasks: [{ type: Award }]`。

`set` 按输入的 `id` 指定该账号的答案。命令行 `-S` 对所有账号生效，优先于 `set`。未提前回答的参数按账号分别询问。上例中，第二个账号按回车或在批处理模式下使用默认值 `1`。

## 例子

### 日常

以下任务依次执行基建换班、理智作战、公开招募、信用商店购物和领取奖励。其中，作战关卡为 1-7，最多作战六次。仅在本机时间 16:00 至午夜之间运行时，才会在信用商店购物。

```yaml
version: 2
tasks:
  - type: Infrast
    params:
      facility: [Mfg, Trade, Control, Power, Reception, Office, Dorm]
      drones: Money
  - type: Fight
    params: { stage: "1-7", times: 6 }
  - type: Recruit
    params: { refresh: true, select: [4, 5], confirm: [3, 4, 5], times: 4 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true, buy_first: [招聘许可, 龙门币], blacklist: [碳, 家具] }
  - type: Award
```

仓库中的[日常任务示例](../../examples/tasks/daily.yaml)还演示了如何在活动期间切换关卡、在周日使用即将过期的理智药。

### 两天六班的基建

每天换班三次，两天轮换六套方案。将六套方案写入配置目录下的 `infrast/normal.json`，用 `plan_index` 选择方案，编号从 0 开始。

| 班次（游戏时间） | 第一天（余数 0） | 第二天（余数 1） |
| --- | --- | --- |
| 04:00–12:00 | 方案 0 | 方案 3 |
| 12:00–20:00 | 方案 1 | 方案 4 |
| 20:00–次日 04:00 | 方案 2 | 方案 5 |

周期和时间段都按游戏时间判断，晚班跨过午夜后仍使用同一套方案。官服可通过 `maa remainder 2 --timezone Official` 查询今天的余数，其他客户端用 profile 中的 `client_type` 替换 `Official`。

maa-cli 不读取方案文件中的时间段。下面的条件只决定本次运行选用哪套方案。自动换班还需按[本机时间添加定时计划](07-background.md#定时运行)。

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
