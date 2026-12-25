# 配置

## 配置目录

maa-cli 的配置文件位于配置目录中。配置目录的路径可以通过 `maa dir config` 获取，也可以通过环境变量 `MAA_CONFIG_DIR` 更改。下文用 `$MAA_CONFIG_DIR` 表示配置目录，其中的主要内容如下：

| 路径 | 内容 |
| --- | --- |
| `profiles/` | [Profile](#profile)，包括游戏客户端、连接方式和上报设置 |
| `tasks/` | [自定义任务](#自定义任务) |
| `cli.toml` | [CLI 相关配置](#cli-相关配置)，包括 MaaCore、资源和 maa-cli 的更新方式 |
| `infrast/`、`copilot/`、`ssscopilot/` 等 | 任务使用的文件，例如自定义基建计划和作业 |
| `resource/` | 用户自定义的 MaaCore 资源 |

所有的配置文件都可以使用 TOML，YAML 或者 JSON 格式，由扩展名决定。下面的例子中，profile 使用 TOML，任务文件使用 YAML。你可以使用 `maa convert` 转换文件的格式。

Profile 和任务文件需要写明 `version = 2`。没有写 `version` 的文件使用旧的 v1 格式，参见 [0.7.9 的文档][v1-doc]。v1 格式的文件仍然可以用 `maa run` 运行，但 0.9 将不再支持，请参考[迁移 v1 配置](usage.md#迁移-v1-配置)转换它们。

## Profile

Profile 描述一台设备以及其中的游戏客户端，位于 `$MAA_CONFIG_DIR/profiles` 目录中。你可以通过 `-p` 或者 `--profile` 选项指定 profile 的名字，不指定时使用 `default`。`maa init` 可以交互式地创建 profile。

一个 profile 至少需要包含版本和连接方式：

```toml
version = 2

[connection]
type = "MuMuPro"
```

以 `ADB` 连接方式为例，所有的字段如下：

```toml
version = 2
client_type = "Official" # 游戏客户端，默认为 "Official"
account = "1234"         # 需要登录的账号，可选

[connection]
type = "ADB"               # 连接方式
address = "127.0.0.1:5555" # 设备的地址
adb_path = "adb"           # adb 可执行文件的路径
touch_mode = "MaaTouch"    # 触控模式，默认为 "MaaTouch"
adb_lite = false           # 是否使用 ADB Lite，默认为 false
config = "General"         # MaaCore 的连接配置，通常不需要设置

[behavior]
auto_reconnect = "once"       # 游戏掉线后是否重新登录，默认为 "once"
deployment_with_pause = false # 是否在部署干员时暂停游戏，默认为 false

[advanced]
inference_engine = "cpu" # 用于文字识别的设备，默认为 CPU
user_resource = false    # 是否加载用户自定义的资源，默认为 false

[report.penguin] # 上报到企鹅物流
enable = true
id = "12345678"  # 用户 ID，可选

[report.yituliu] # 上报到一图流
enable = true
id = "12345678"  # 用户 ID，可选
```

### 客户端和账号

`client_type` 决定 MaaCore 加载的资源、上报时使用的服务器以及[条件](#任务条件)中的游戏时间：

| `client_type` | 客户端 | 服务器的时区 | 切换账号 | 上报 |
| --- | --- | --- | --- | --- |
| `Official` | 官服 | UTC+8 | 支持 | 支持 |
| `Bilibili` | B 服 | UTC+8 | 支持 | 支持 |
| `txwy` | 繁中服 | UTC+8 | 支持 | 不支持 |
| `YoStarEN` | 国际服 | UTC-7 | 不支持 | 支持 |
| `YoStarJP` | 日服 | UTC+9 | 不支持 | 支持 |
| `YoStarKR` | 韩服 | UTC+9 | 支持 | 支持 |

设置 `account` 后，启动游戏时会切换到对应的账号，否则使用游戏当前登录的账号。`account` 是登录名的一部分，例如手机号的最后四位，需要能在设备上所有已登录的账号中唯一确定一个账号。只能切换到设备上已经登录过的账号。账号是字符串，因此纯数字也需要加上引号。

### 连接方式

`connection.type` 指定连接方式：

| `type` | 设备 | `address` 的默认值 |
| --- | --- | --- |
| `ADB` | 可以通过 ADB 连接的任意设备 | 唯一在线的设备 |
| `MuMuPro` | macOS 上的 MuMu 模拟器 Pro | `127.0.0.1:16384` |
| `Androws` | Windows 上的腾讯应用宝 | `127.0.0.1:5555` |
| `Waydroid` | Linux 上的 Waydroid | 运行时自动获取，不能设置 |
| `PlayCover` | macOS 上通过 PlayCover 运行的 iOS 客户端 | `127.0.0.1:1717` |

除 `PlayCover` 外，这些连接方式都通过 ADB 连接设备，接受以下字段：

- `address`：设备的地址或者序列号，例如 `127.0.0.1:5555` 或者 `emulator-5554`。常用模拟器的端口号参见[模拟器端口][emulator-ports]。连接方式为 `ADB` 时可以省略，此时必须恰好有一台设备在线。命令行选项 `-a` 或者 `--addr` 会覆盖这个字段。
- `adb_path`：`adb` 可执行文件的路径。`MuMuPro` 和 `Androws` 默认使用模拟器自带的 `adb`，其他连接方式默认使用环境变量 `PATH` 中的 `adb`。
- `touch_mode`：触控模式，可选值为 `MaaTouch`，`MiniTouch`，`ADB` 和 `MaaFwAdb`，它们的区别参见[触控模式][touch-modes]。`MaaFwAdb` 使用 MaaFramework 的 ADB 控制器。
- `adb_lite`：是否使用 MaaCore 自带的 ADB 客户端代替 `adb` 可执行文件。
- `config`：MaaCore 的连接配置，可选值为 MaaCore 资源中 `config.json` 的 `configName`。`Waydroid` 和 `Androws` 有各自的默认值，其他连接方式在 Linux 上默认为 `CompatPOSIXShell`，在 macOS 上默认为 `CompatMac`，在 Windows 上默认为 `General`。

#### Waydroid

Waydroid 的会话可以由 maa-cli 启动和停止，`lifecycle` 指定管理方式：

```toml
[connection]
type = "Waydroid"
lifecycle = "auto"
```

| `lifecycle` | Waydroid 没有运行时 | 任务文件设置 `close_game: true` 时 |
| --- | --- | --- |
| `auto`（默认） | 启动 | 如果由本次运行启动，则停止 Waydroid，否则只关闭游戏 |
| `managed` | 启动 | 停止 Waydroid |
| `keep` | 启动 | 只关闭游戏 |
| `manual` | 报错 | 只关闭游戏 |

`close_game` 为 `false` 时，游戏和 Waydroid 都会保持运行。除 `maa startup` 外，[预定义任务](usage.md#预定义任务)不会启动 Waydroid。Waydroid 的安装和设置参见 [Waydroid 支持文档][waydroid-doc]。

#### PlayCover

```toml
[connection]
type = "PlayCover"
address = "127.0.0.1:1717" # MaaTools 的地址，显示在游戏窗口的标题栏中
screencap_mode = "Default" # 截图方式，默认为 "Default"
```

执行自定义任务时，如果游戏没有运行，maa-cli 会自动打开游戏。`screencap_mode` 可以设置为 `Default`，`BGR` 或者 `SCK`，其中 `SCK` 使用 macOS 的 ScreenCaptureKit。PlayCover 的安装和设置参见 [PlayCover 支持文档][playcover-doc]。

### 其他选项

- `behavior.auto_reconnect`：游戏与服务器断开连接后是否重新登录并继续执行任务，可选值为 `never`（从不），`once`（每个账号最多一次）和 `always`（总是）。只有本次运行登录过游戏时才能重新登录，即 `start_game` 为 `true` 或者任务中包含 `StartUp`。命令行选项 `--no-auto-reconnect` 等同于 `never`。
- `behavior.deployment_with_pause`：是否在部署干员时暂停游戏，用于抄作业、保全派驻和集成战略。
- `advanced.inference_engine`：`cpu` 或者 GPU，例如 `webgpu:0`，其中的数字是 GPU 的序号。在 Windows 上可以只写序号，例如 `"0"`，此时使用 DirectML。
- `advanced.user_resource`：是否加载 `$MAA_CONFIG_DIR/resource` 中的资源。其中的同名资源会覆盖 MaaCore 自带的资源。命令行选项 `--user-resource` 可以临时启用。

### 上报

`report.penguin` 和 `report.yituliu` 分别将战斗的掉落和公招的结果上报到企鹅物流和一图流。默认不上报，需要将 `enable` 设置为 `true`。没有设置 `id` 时匿名上报。

## 自定义任务

每一个自定义任务是 `$MAA_CONFIG_DIR/tasks` 目录中的一个文件，可以通过 `maa run <task>` 运行，其中 `<task>` 是不包括扩展名的文件名。

### 基本结构

```yaml
version: 2
start_game: true  # 是否在执行任务前启动游戏并登录，默认为 true
close_game: false # 是否在执行所有任务后关闭游戏，默认为 false

tasks:
  - type: Fight      # 任务的类型
    name: 刷理智     # 任务的名字，可选，默认为任务类型
    params:          # 任务的参数
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [招聘许可, 龙门币]
  - type: Award
```

`tasks` 中的任务依次执行。任务的类型和参数参见 [MAA 集成文档][task-types]，此外：

- 客户端、账号和上报由 profile 决定，因此任务的参数中不能包含 `client_type`，`account_name`，`server`，`report_to_penguin`，`penguin_id`，`report_to_yituliu` 和 `yituliu_id`。
- 参数值的类型错误时会报错。参数名未知时只会警告，参数仍然会传给 MaaCore。
- 参数 `enable` 为 `false` 的任务会被跳过，其中的输入也不需要回答。
- 参数 `filename` 为相对路径时，相对于 `$MAA_CONFIG_DIR` 中以任务类型的小写形式命名的子目录。例如，自定义基建计划文件相对于 `$MAA_CONFIG_DIR/infrast`，保全派驻的作业文件相对于 `$MAA_CONFIG_DIR/ssscopilot`。这些文件由 MaaCore 读取，必须是 JSON 格式。

### 启动和关闭游戏

`start_game` 为 `true` 时，第一个任务执行前会先启动游戏，并切换到 profile 中的账号。`close_game` 为 `true` 时，所有任务执行后会关闭游戏。所有任务都被跳过时，游戏不会启动。

如果需要自行决定启动或者关闭游戏的时机，可以关闭对应的选项，并在 `tasks` 中加入 `StartUp` 或者 `CloseDown` 任务。如果 `start_game` 为 `false` 且没有 `StartUp` 任务，其他任务会直接操作当前的游戏，不会切换账号。

### 任务条件

任务的 `if` 字段指定执行这个任务的条件。例如，下面的任务只在每天的 16:00 到 24:00 执行：

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

支持的条件如下：

| 条件 | 例子 |
| --- | --- |
| 一周中的某些天 | `weekdays: [Mon, Wed, Fri]` |
| 自定义周期中的某一天 | `{ divisor: 3, remainder: 1 }` |
| 一天中的某个时间段 | `{ time_from: "16:00", time_until: "23:00" }` |
| 某个日期范围 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| 当前是否有开放的活动 | `on_side_story: true` |
| 所有条件都成立 | `all: [{ weekdays: [Mon] }, { on_side_story: false }]` |
| 任意一个条件成立 | `any: [{ weekdays: [Mon] }, { on_side_story: true }]` |
| 条件不成立 | `not: { weekdays: [Sat, Sun] }` |

- 每个条件只能是其中的一种，需要多种时使用 `all` 或者 `any` 组合。
- 时间段和日期范围包括开始的时间，不包括结束的时间，两者可以省略其中之一。时间段默认从 00:00 开始，到 24:00 结束。`time_from` 晚于 `time_until` 时，时间段跨越零点。
- `divisor` 是周期的天数，`remainder` 是这一天的序号除以 `divisor` 的余数，默认为 0。0001-01-01 的序号为 1。当天的余数可以通过 `maa remainder <divisor> --timezone=<timezone>` 获取，使用游戏时间时，官服、B 服和繁中服的 `<timezone>` 为 4，日服和韩服为 5，国际服为 -11。
- `on_side_story` 使用资源热更新下载的活动信息，可以通过 `maa activity` 查看当前开放的活动。没有活动信息时会报错，此时需要运行 `maa hot-update`。

**时区**：默认使用游戏时间，即客户端对应的服务器的时间，并且每天从 04:00 开始。例如，官服星期二的 03:00 仍然属于星期一。日期和时间相关的条件可以用 `timezone` 指定其他时区，可选值为表示本地时区的 `Local`，或者与 UTC 相差的小时数，例如 `{ weekdays: [Tue], timezone: 8 }`。指定时区后，每天从 00:00 开始。

所有条件都根据运行开始的时间判断，执行任务的过程中不会重新判断。

### 按条件修改参数

如果需要在不同条件下使用不同的参数，可以使用 `overrides`：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      # 有活动时，刷当前或者上次的关卡
      - if: { on_side_story: true }
        params: { stage: "" }
      # 没有活动的周二、周四和周六，刷 CE-6
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
```

默认情况下，只有第一个满足条件的覆盖项会生效，其中的参数会合并到任务的参数中。对象会逐层合并，例如 `drops`，其他类型的值会被替换，包括数组。没有满足条件的覆盖项时，任务使用原来的参数执行。如果需要跳过任务，请使用任务的 `if`。

将 `override_strategy` 设置为 `merge`（默认为 `first`）后，所有满足条件的覆盖项依次生效，后面的参数覆盖前面的参数。下面的例子在周末使用一天内过期的理智药，周六刷 CE-6，周日刷 1-7：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
      # medicine 限制使用的数量，medicine_expire_days 限制理智药的过期时间
      - if: { weekdays: [Sat, Sun] }
        params: { medicine: 1000, medicine_expire_days: 1 }
```

maa-cli 不会读取自定义基建计划中的时间段，因此需要通过条件选择 `plan_index`。下面的例子每两天换六次班：

```yaml
version: 2
tasks:
  - type: Infrast
    name: 基建换班（两天六班）
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # 位于 `$MAA_CONFIG_DIR/infrast` 中
    overrides:
      # 第一天的 04:00 - 12:00，12:00 - 20:00 和 20:00 - 04:00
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

### 用户输入

如果需要在运行时输入一些参数，例如关卡，可以将它们写在 `inputs` 中：

```yaml
version: 2
tasks:
  - type: Fight
    params: { series: 0 }
    inputs:
      # 选择一个关卡
      stage:
        id: stage               # 用于提前回答，可选
        description: 要刷的关卡 # 描述，可选，默认为参数名
        options:                # 可选项，可以是一个值，也可以同时包含值和描述
          - "1-7"
          - { value: CE-6, description: 龙门币 }
        default_index: 1        # 默认选项的序号，从 1 开始，可选
        allow_custom: true      # 是否允许输入其他值，默认为 false
      # 输入一个整数
      medicine:
        id: medicine
        type: int               # 值的类型，可选值为 bool，int，float 和 string
        default: 0              # 默认值，可选
```

- 键是参数名，同一个参数不能同时出现在 `params` 和 `inputs` 中。
- `type` 可以根据 `default` 或者 `options` 推断时，可以省略。不支持输入数组和对象。
- 直接按回车会使用默认值，没有默认值时会重新提示输入。使用 `--batch` 选项，或者不在终端中运行时，不会提示输入，而是使用默认值，没有默认值时会报错。
- 设置了 `id` 的输入可以提前回答，例如 `maa run daily -S stage=1-7 -S medicine=3`。任务被跳过或者覆盖项固定了参数时，提前给出的回答不会生效，此时会显示警告。

覆盖项也可以包含 `inputs`，其中只需要写出需要修改的字段。写在覆盖项的 `params` 中的参数不再需要输入：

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

### 多个账号

`sessions` 列出多个账号，它们依次登录并执行任务：

```yaml
version: 2
close_game: true

tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }

sessions:
  - account: "1234"
  # 通过 id 提前回答输入
  - account: "5678"
    set: { stage: CE-6, medicine: 3 }
  # 使用自己的任务
  - account: "9012"
    tasks:
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- 包含 `tasks` 的账号执行自己的任务，其他账号执行顶层的 `tasks`。如果所有账号都包含 `tasks`，顶层的 `tasks` 可以省略。
- 命令行选项 `-S` 对所有账号生效，优先于 `set`。没有提前回答的输入会对每个账号分别提示。
- 所有账号使用同一个 profile，但不使用其中的 `account`。不同的客户端，例如官服和 B 服，需要使用不同的 profile 分别运行。
- 某个账号的任务全部被跳过时，不会登录这个账号。某个账号登录失败时，跳过它的任务并继续下一个账号。
- `start_game` 为 `false` 时，每个账号执行的第一个任务必须是 `StartUp`。

## CLI 相关配置

CLI 相关的配置需要放在 `$MAA_CONFIG_DIR/cli.toml` 中。目前其包含的配置如下：

```toml
# MaaCore 安装和更新相关配置
[core]
channel = "Stable" # 更新通道，可选值为 "Alpha"，"Beta" "Stable"，默认为 "Stable"
test_time = 0    # 用于测试镜像速度的时间，0 表示不测试，默认为 3
# 查询 MaaCore 最新版本的 api 地址，留空表示使用默认地址
api_url = "https://github.com/MaaAssistantArknights/MaaRelease/raw/main/MaaAssistantArknights/api/version/"

# 配置是否安装 MaaCore 对应的组件，不推荐使用，分开安装可能会导致版本不一致，从而导致一些问题，该选项可能在未来的版本中移除
[core.components]
library = true  # 是否安装 MaaCore 的库，默认为 true
resource = true # 是否安装 MaaCore 的资源，默认为 true

# CLI 更新相关配置
[cli]
channel = "Stable" # 更新通道，可选值为 "Nightly"，"Beta" "Stable"，默认为 "Stable"
# 查询 maa-cli 最新版本的 api 地址，留空表示使用默认地址
api_url = "https://github.com/MaaAssistantArknights/maa-cli/raw/version/"
# 下载预编译二进制文件的地址，留空表示使用默认地址
download_url = "https://github.com/MaaAssistantArknights/maa-cli/releases/download/"

# 配置是否安装 maa-cli 对应的组件
[cli.components]
binary = true # 是否安装 maa-cli 的二进制文件，默认为 true

# 资源热更新相关配置
[resource]
auto_update = true  # 是否在每次运行任务时自动更新资源，默认为 false
warn_on_update_failure = true # 是否在更新失败时发出警告而不是直接报错

# 资源热更新远程仓库相关配置
[resource.source]
type = "git" # 资源来源，可选 "git" 或 "mirrorchyan"；省略来源配置时使用 Git
backend = "git" # Git 实现，可选值为 "git"（系统中的 `git` 命令）或者 "gix"（内置实现），默认为 "git"
branch = "main" # 远程仓库的分支，不设置时使用远程仓库的默认分支
# 远程资源仓库的 URL，留空以使用默认 URL
# GitHub 仓库支持 HTTPS 和 SSH 两种协议访问，建议使用 HTTPS 协议，因为通常情况下不需要额外配置
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
# url = "git@github.com:MaaAssistantArknights/MaaResource.git"
# 使用 SSH 协议时，`ssh` 会使用默认密钥和 ssh-agent 中的密钥，要使用其他密钥，需要指定密钥的路径
# ssh_key = "~/.ssh/id_ed25519"
# 如果密钥受密码保护，`ssh` 会在终端中询问密码；无人值守时，请使用 ssh-agent 来管理密钥

# 使用 Mirror酱时，将整个 [resource.source] 块替换为以下配置
# [resource.source]
# type = "mirrorchyan"
# cdk = { env = "MIRRORCHYAN_CDK" }
# check_interval = 600 # 自动检查间隔（秒），默认 600；0 表示每次检查
# 也可从密码管理器读取 CDK：
# cdk = { cmd = ["pass", "show", "mirrorchyan/cdk"] }
```

**注意事项**：

- MaaCore 的更新通道中 `Alpha` 只在 Windows 上可用；
- 由于 CLI 默认的 API 链接和下载链接都是 GitHub 的链接，因此在国内可能会有一些问题，你可以通过配置 `api_url` 和 `download_url` 来使用镜像。资源热更新也可以配置 [Mirror酱](https://mirrorchyan.com/zh/projects?rid=MAA) CDK，通过高速 CDN 下载 MaaResource，具体配置见下方说明。
- 即使启动了资源热更新，你依然需要安装 MaaCore 的资源，因为资源热更新并不包含所有的资源文件，只是包含部分可更新的资源文件，基础资源文件仍然需要安装。
- 使用 Git 更新资源时，如果后端 `resource.source.backend` 设置为 `git`，但是没有安装 `git` 命令行工具，那么 maa-cli 会改用内置的 `gix` 后端。旧的后端 `libgit2` 已被 `gix` 取代，配置中的 `libgit2` 等同于 `gix`。
- 使用 SSH 协议时，两种后端都需要 `ssh` 命令。maa-cli 不能将配置文件中的密码 `passphrase` 传递给 `ssh`，如果你的 SSH 私钥受密码保护，请使用 ssh-agent 来管理你的密钥，或者在终端中输入密码。
- `cdk = true`（Mirror酱）供手动输入。maa-cli 在控制终端隐藏输入，不再从管道或重定向的标准输入读取凭据。使用 `--batch` 或没有控制终端时，提示会失败。自动化脚本请用 `env` 或 `cmd`。
- 修改资源来源、`url` 或 `branch` 后，新的设置会在下次更新时生效。
- 每次更新都会将资源写入新的目录，不会影响正在运行的任务，旧的目录会在之后的更新中自动删除。当前资源所在的目录可以通过 `maa dir hot-update` 获取。
- 0.7 及之前的版本安装的资源会继续使用，直到下次更新。更新后，你可以手动删除数据目录（`maa dir data`）中的 `MaaResource` 和 `MirrorChyan`。

### Mirror酱使用说明

下载需要有效的 Mirror酱 CDK。切换来源时替换整个 `[resource.source]` 块，只保留所选来源的选项。

在运行 maa-cli 的终端中设置环境变量。Bash、Zsh 示例：

```bash
export MIRRORCHYAN_CDK="你的Mirror酱CDK"
maa hot-update
```

PowerShell 示例：

```powershell
$env:MIRRORCHYAN_CDK = "你的Mirror酱CDK"
maa hot-update
```

使用定时任务或服务运行 maa-cli 时，也要在对应的运行环境中设置这个变量。使用密码管理器时，可将 `cdk` 改为读取命令输出，例如 `cdk = { cmd = ["pass", "show", "mirrorchyan/cdk"] }`。也支持直接填写字符串或设置 `cdk = true` 在运行时输入；无人值守运行时使用环境变量或读取命令。

`check_interval` 是自动检查资源更新的间隔，单位为秒，默认 `600`；设为 `0` 时每次都检查。手动执行 `maa hot-update` 会立即检查，不受这个间隔限制。无需更新时不会下载资源包。

活动信息和 JSON 任务补丁仍通过 `hot_update.api_url` 下载，任务补丁会叠加到所选来源的资源上。更新失败时会报告错误；如果设置了 `warn_on_update_failure = true`，则发出警告并继续使用已安装的资源。

要切回 Git，将整个 `[resource.source]` 配置块替换为大代码框中的 Git 配置，然后执行 `maa hot-update`。切换来源后，更新会替换来自另一来源的资源。

### 从旧配置迁移

旧版的 `resource.backend` 和 `[resource.remote]` 仍然支持，可以继续使用。需要迁移时，保留 `[resource]` 中的公共选项，将 `backend` 和原 `remote` 中的仓库、认证配置一起移入 `[resource.source]`，并添加 `type = "git"`。

迁移前：

```toml
[resource]
auto_update = true
backend = "libgit2"

[resource.remote]
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
```

迁移后：

```toml
[resource]
auto_update = true

[resource.source]
type = "git"
backend = "gix"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
```

迁移后删除旧的 `resource.backend` 和整个 `[resource.remote]` 块，即使该块为空也要删除。新旧格式混用会报配置错误。若要直接切换到 Mirror酱，同样先删除旧 Git 配置，再填写 Mirror酱示例中的来源块；已有的 `auto_update` 和 `warn_on_update_failure` 可保留。

## 参考配置

- [示例配置][example-config]
- [自用配置][wangl-cc-dotfiles]

## JSON Schema

你可以在 [`schemas` 目录][schema-dir] 中找到 maa-cli 的 JSON Schema 文件，你可以使用这些文件来验证你的配置文件，或者在编辑器中获得自动补全：

- Profile 的 JSON Schema 文件为 [`v2/profile.schema.json`][profile-v2-schema]；
- 任务文件的 JSON Schema 文件为 [`v2/task.schema.json`][task-v2-schema]；
- CLI 配置的 JSON Schema 文件为 [`cli.schema.json`][cli-schema]；
- v1 格式的 profile 和任务文件使用 [`asst.schema.json`][asst-schema] 和 [`task.schema.json`][task-schema]。

编辑器通过文件中的 `$schema` 找到对应的 JSON Schema，它的值可以是路径或者 URL。在 TOML 和 JSON 文件中，`$schema` 是一个字段；在 YAML 文件中，使用注释 `# yaml-language-server: $schema=<路径或 URL>`。

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/zh-CN/config.md
[task-types]: https://maa.plus/docs/zh-cn/protocol/integration.html#任务类型一览
[emulator-ports]: https://maa.plus/docs/zh-cn/manual/connection.html#模拟器端口相关文档
[touch-modes]: https://maa.plus/docs/zh-cn/manual/connection.html#触控模式
[playcover-doc]: https://maa.plus/docs/zh-cn/manual/device/macos.html#✅-playcover-原生运行最流畅-🚀
[waydroid-doc]: https://maa.plus/docs/zh-cn/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[wangl-cc-dotfiles]: https://github.com/wangl-cc/dotfiles/tree/main/home/dot_config/maa
[schema-dir]: ../../schemas/
[task-schema]: ../../schemas/task.schema.json
[asst-schema]: ../../schemas/asst.schema.json
[cli-schema]: ../../schemas/cli.schema.json
[profile-v2-schema]: ../../schemas/v2/profile.schema.json
[task-v2-schema]: ../../schemas/v2/task.schema.json
