# 自定义任务

自定义任务是 `$MAA_CONFIG_DIR/tasks` 目录中的文件，其中 `$MAA_CONFIG_DIR` 是[配置目录](config.md)。文件名就是任务名，例如 `daily.yaml` 通过 `maa run daily` 运行。修改后可以用 `maa run daily --dry-run` 预览结果。

## 基本结构

```yaml
version: 2
start_game: true # 执行任务前启动游戏并登录，默认为 true
close_game: true # 执行所有任务后关闭游戏，默认为 true

tasks:
  - type: Fight    # 任务的类型
    name: 刷理智   # 显示的名字，默认为任务的类型
    params:        # 任务的参数
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [招聘许可, 龙门币]
  - type: Award
```

`tasks` 中的任务依次执行，类型和参数参见 [MAA 集成文档][task-types]。

- 客户端和上报由 [profile](config.md#profile) 决定，不能写在 `params` 中。对应的参数是 `client_type`、`server`、`report_to_penguin`、`penguin_id`、`report_to_yituliu` 和 `yituliu_id`。
- 参数值的类型错误时会报错。参数名未知时只会警告，仍然会传给 MaaCore。
- 将参数 `enable` 设置为 `false` 可以暂时跳过一个任务。
- 参数 `filename` 可以使用相对路径。基建计划相对于 `$MAA_CONFIG_DIR/infrast`，保全派驻的作业相对于 `$MAA_CONFIG_DIR/ssscopilot`，其他任务同理，目录名是任务类型的小写形式。这些文件必须是 JSON 格式。

## 启动和关闭游戏

默认情况下，执行第一个任务前会启动游戏并登录 profile 中的账号，执行完所有任务后会关闭游戏。任务失败时同样会关闭游戏，按 Ctrl-C 中断时不会。如果当天没有需要执行的任务，则不会启动或者关闭游戏。

需要在结束后保留游戏时，将 `close_game` 设为 `false`。需要直接操作当前的游戏时，将 `start_game` 设为 `false`，这时同样默认在结束后关闭游戏。

使用 `Generic` 和 [MaaFw 的 Linux 控制单元](config.md#maafw) 时，请手动启停游戏，将 `start_game` 和 `close_game` 都设为 `false`。

`tasks` 中不能使用 `StartUp` 和 `CloseDown`。只需要启动或者关闭游戏时，使用 `maa startup` 和 `maa closedown`。

## 条件

`if` 指定执行任务的条件。例如，下面的任务只在每天的 16:00 到 24:00 执行：

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

| 条件 | 例子 |
| --- | --- |
| 一周中的某些天 | `{ weekdays: [Mon, Wed, Fri] }` |
| 一天中的某个时间段 | `{ time_from: "16:00", time_until: "23:00" }` |
| 某个日期范围 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| [自定义周期](#自定义周期)中的某一天 | `{ divisor: 3, remainder: 1 }` |
| 是否有开放的活动 | `{ on_side_story: true }` |
| 所有条件都成立 | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| 任意一个条件成立 | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| 条件不成立 | `{ not: { weekdays: [Sat, Sun] } }` |

- 一个 `if` 只能使用一种条件，需要多种时使用 `all` 或者 `any` 组合。
- 时间段和日期范围包括开始的时间，不包括结束的时间，可以省略其中之一。`time_from` 晚于 `time_until` 时，时间段跨越零点。
- 所有条件都根据运行开始的时间判断，执行过程中不会重新判断。
- `on_side_story` 使用自动更新的活动信息，可以通过 `maa activity` 查看。

### 时区

默认使用游戏时间，即[客户端](config.md#客户端)的服务器所在的时区，并且每天从 04:00 开始。例如，官服星期二的 03:00 仍然属于星期一。

使用其他时区时，需要在条件中加上 `timezone`，每天从 00:00 开始。它的值是与 UTC 相差的小时数，或者表示本地时区的 `Local`，例如 `{ weekdays: [Tue], timezone: 8 }`。

### 自定义周期

`divisor` 是周期的天数，`remainder` 指定其中的某一天，从 0 开始，默认为 0。例如 `{ divisor: 3, remainder: 1 }` 每三天成立一次。

当天的余数可以通过 `maa remainder <divisor>` 计算，默认使用 `default` profile 的游戏时间，`-p <profile>` 使用另一个 profile。条件中设置了 `timezone` 时，加上 `--timezone=<时区>`。

## 根据条件修改参数

`overrides` 列出不同条件下使用的参数。例如，有活动时刷当前或者上次的关卡，没有活动的周二、周四和周六刷 CE-6，其他时间刷 1-7：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
```

默认只使用第一个满足条件的覆盖项，将其中的参数合并到任务的参数中。都不满足时使用任务原来的参数，不会跳过任务。

将 `override_strategy` 设置为 `merge` 后，所有满足条件的覆盖项会依次合并，后面的参数覆盖前面的参数。适合互不相关的条件，例如周末额外使用一天内过期的理智药：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
      - if: { weekdays: [Sat, Sun] }
        params: { medicine_expire_days: 1 }
```

合并时，对象会逐层合并，例如 `drops`。其他类型的值会被替换，包括数组。

## 运行时输入参数

`inputs` 列出需要在运行时输入的参数，键是参数名：

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage               # 用于提前回答
        description: 要刷的关卡 # 提示中显示的描述，默认为参数名
        options:                # 可选的值，可以加上描述
          - "1-7"
          - { value: CE-6, description: 龙门币 }
        default_index: 1        # 默认选项的序号，从 1 开始
        allow_custom: true      # 允许输入其他值，默认为 false
      medicine:
        id: medicine
        type: int               # 值的类型：bool、int、float 或者 string
        default: 0              # 默认值
```

- 同一个参数不能同时写在 `params` 和 `inputs` 中。
- 有 `options` 时，默认值通过 `default_index` 指定，否则通过 `default` 指定。可以根据它们推断类型时，不需要写 `type`。
- 直接按回车使用默认值。没有默认值时会再次提示。
- 使用 `--batch`，或者不在终端中运行时，不会提示输入，全部使用默认值。没有默认值时会报错。

### 提前回答

设置了 `id` 的输入可以通过 `-S` 提前回答，不再提示：

```bash
maa run daily -S stage=1-7 -S medicine=3
```

如果任务被跳过，或者覆盖项固定了这个参数，`-S` 不会生效，此时会显示警告。

### 根据条件修改输入

覆盖项的 `params` 会固定一个参数，不再提示输入。覆盖项的 `inputs` 可以修改输入，只需要写出要修改的字段：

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
      # 周日默认使用 5 个理智药
      - if: { weekdays: [Sun] }
        inputs: { medicine: { default: 5 } }
```

## 多个账号

`sessions` 列出多个账号，依次登录并执行任务。例如，两个账号都刷理智和购买信用商店的物品，但是刷不同的关卡，第三个账号只公招：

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

- `account` 的写法与 [profile](config.md#账号) 相同。使用 `sessions` 时，profile 中的 `account` 不会生效。
- `-S` 对所有账号生效，优先于 `set`。没有回答的输入会对每个账号分别提示。
- 某个账号登录失败时，会跳过它的任务，继续下一个账号。某个账号没有需要执行的任务时，不会登录。
- 切换账号需要登录，因此 `sessions` 不能与 `start_game: false` 一起使用。
- 国际服和日服不支持切换账号。官服和 B 服等不同的客户端，需要使用不同的 profile 分别运行。

## 例子

### 日常

运行时选择关卡，有活动时自动刷活动关卡。16:00 后再购买信用商店的物品：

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

maa-cli 不会读取自定义基建计划中的时间段，需要通过条件选择 `plan_index`：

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
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 2 }
      # 第二天
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 5 }
```

使用游戏时间时，每天从 04:00 开始，因此 20:00 到第二天 04:00 的班次属于同一天。

[task-types]: https://maa.plus/docs/zh-cn/protocol/integration.html#任务类型一览
