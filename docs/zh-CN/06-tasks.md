# 自定义任务

你可以把多个任务写在一个文件里，用一条命令依次执行。任务文件保存在[配置目录](03-profile.md#配置目录)的 `tasks` 目录中，文件名就是任务名。例如，`tasks/daily.yaml` 用 `maa run daily` 执行。

每次修改之后，建议先用 `maa run daily --dry-run` [预览](05-commands.md#自定义任务)一下，看看会执行哪些任务。

## 基本结构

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

每个任务都有类型 `type` 和参数 `params`。所有类型和它们的参数见 [MAA 集成文档][task-types]。

如果参数的值类型不对，maa-cli 会报错。如果不认识参数的名字，它只会显示警告，仍然把参数传给 MaaCore。

有些参数的用法和集成文档不同：

- 客户端和上报在 [profile](03-profile.md#profile) 中设置，所以这里不能使用 `client_type`、`server`、`report_to_penguin`、`penguin_id`、`report_to_yituliu` 和 `yituliu_id`。
- `filename` 可以只写文件名，maa-cli 会在配置目录中对应的目录里查找。例如，基建计划放在 `$MAA_CONFIG_DIR/infrast`，保全派驻的作业放在 `$MAA_CONFIG_DIR/ssscopilot`。这些文件必须是 JSON 格式。

如果想暂时跳过某个任务，不用删除它，在 `params` 中设置 `enable: false` 就可以。

## 启动和关闭游戏

maa-cli 默认会先启动游戏并登录，等所有任务结束后再关闭游戏。所以 `tasks` 中不用写 `StartUp` 和 `CloseDown`，写了反而会报错。如果不想这样，可以修改以下字段：

| 字段 | 默认值 | 设置为 `false` 时 |
| --- | --- | --- |
| `start_game` | `true` | 不启动游戏，直接操作正在运行的游戏 |
| `close_game` | `true` | 任务结束后保留游戏 |

某个任务失败后，maa-cli 会继续执行后面的任务，最后仍然会关闭游戏。但是如果你按下 `Ctrl+C`，游戏不会关闭。如果没有任务要执行，例如条件都不满足，就不会启动游戏。

如果只想启动或关闭游戏，直接用 `maa startup` 和 `maa closedown`。

## 条件

用 `if` 可以给任务加上条件，条件不成立时就跳过这个任务。例如，每天 16:00 到午夜之间才去信用商店购物：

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

一个 `if` 只能用一种条件。如果要同时用几种，用 `all` 或 `any` 把它们组合起来。

时间段和日期范围可以只写开始或结束，包括开始的时间，不包括结束的时间。时间段也可以跨过零点，例如 `{ time_from: "22:00", time_until: "04:00" }` 表示 22:00 到第二天 04:00。

所有条件只在开始运行时判断一次。

`on_side_story` 要用到活动信息，maa-cli 会在运行任务时自动下载，你也可以用 `maa hot-update` 手动下载。用 `maa activity` 可以查看当前开放的活动。

### 时区

条件默认使用游戏服务器的时间，时区由 profile 中的[客户端](03-profile.md#客户端)决定。和游戏一样，每天从 04:00 开始。例如，官服星期二的 03:00 仍然算星期一。

如果想用其他时区，在条件中设置 `timezone`，值是和 UTC 相差的小时数，或者表示本地时区的 `Local`。这时每天从 00:00 开始。例如：

```yaml
if: { weekdays: [Tue], timezone: 8 }
```

### 自定义周期

有些任务要每隔几天执行一次。`divisor` 是周期的天数，`remainder` 是周期中的第几天，从 0 开始数。例如，`{ divisor: 3, remainder: 1 }` 每三天成立一次。

用 `maa remainder` 可以查看今天是周期中的第几天。例如，周期为三天时：

```bash
maa remainder 3
```

这个命令使用 `default` profile 的时区，用 `-p` 可以选择其他 profile。如果条件中设置了 `timezone`，这里也要用 `--timezone` 指定同样的时区。

## 根据条件修改参数

用 `overrides` 可以在不同的条件下使用不同的参数。每一项都有一个条件 `if` 和要修改的参数 `params`。例如，有活动时打游戏中当前或上次选择的关卡，没有活动的周二、周四和周六打 CE-6，其他时间打 1-7：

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

maa-cli 会从上往下检查，使用第一个条件成立的项。如果都不成立，就使用任务原来的参数，不会跳过任务。

如果想让多项同时生效，把 `override_strategy` 设为 `merge`。这时所有条件成立的项都会依次生效，后面的参数覆盖前面的。例如，按日期选择关卡，同时在周末使用一天内过期的理智药：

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

`drops` 等对象会逐层合并，其他值会直接替换，包括数组。

## 运行时输入参数

如果某个参数每次都不一样，可以在运行时再输入。把这些参数写在 `inputs` 中，键是参数的名字：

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
        type: int               # 值的类型：bool、int、float 或者 string
        default: 0              # 默认值
```

运行任务时，maa-cli 会依次询问这些参数。直接按回车就使用默认值，如果没有默认值，会再问一次。

写 `inputs` 时要注意：

- 同一个参数不能同时写在 `params` 和 `inputs` 中。
- 有 `options` 时，用 `default_index` 指定默认值，否则用 `default`。
- 如果从选项或默认值就能看出类型，`type` 可以省略。

如果加上 `--batch`，或者在定时运行等没有终端的环境中运行，maa-cli 不会询问，直接使用默认值。这时，没有默认值的参数会报错。

### 提前回答

用 `-S` 可以在命令行中提前回答，这样运行时就不会再问。等号前面是参数的 `id`。例如，对于上面的任务：

```bash
maa run daily -S stage=1-7 -S medicine=3
```

如果任务文件中没有这个 `id`，命令会报错。如果答案没有用上，例如任务被跳过了，命令会显示警告。

### 根据条件修改输入

`overrides` 也能修改要输入的参数。如果在 `params` 中设置了某个参数，就不会再询问它。如果在 `inputs` 中修改，只要写出不同的字段：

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

在 `sessions` 中列出多个账号，maa-cli 会依次登录并执行任务。在以下例子中，前两个账号都进行理智作战和信用商店购物，但是打不同的关卡，第三个账号只进行公开招募：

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

每个账号默认都执行最外层的 `tasks`。用 `set` 可以为某个账号提前回答输入，用 `tasks` 可以为它指定不同的任务。

`account` 的写法和 [profile 中的账号](03-profile.md#账号)一样。使用 `sessions` 后，profile 中的 `account` 就不起作用了。

还要注意以下几点：

- `-S` 对所有账号生效，并且优先于 `set`。没有回答的参数，每个账号都会问一次。
- 如果某个账号登录失败，会跳过它，继续下一个账号。
- 切换账号要重新登录，所以不能和 `start_game: false` 一起使用。
- 国际服和日服不支持切换账号。
- 所有账号都要在同一个服。如果你既玩官服又玩 B 服，要创建两个 profile，分别运行。

## 例子

### 日常

这个例子包含了常见的日常任务。没有活动时，运行时会让你选择关卡。有活动时，会打游戏中当前或上次选择的关卡，所以要先在游戏中选好活动关卡。信用商店购物只在 16:00 之后进行：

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

这个例子每天换班三次，两天轮换六套方案。先把六套方案写在 `$MAA_CONFIG_DIR/infrast/normal.json` 中，然后用 `plan_index` 选择，从 0 开始数。maa-cli 不会读取方案中的时间段，所以要在 `if` 中写明时间。用 `maa remainder 2` 可以查看今天是第几天：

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

条件使用游戏时间，每天从 04:00 开始，所以 20:00 到第二天 04:00 的班次算同一天。

[task-types]: https://maa.plus/docs/zh-cn/protocol/integration.html#任务类型一览
