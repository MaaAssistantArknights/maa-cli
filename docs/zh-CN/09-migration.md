# 从 0.7 升级

如果之前用 `maa install` 安装了 MaaCore，升级到 0.8 后请重新运行 `maa install`，安装 MaaCore 和资源。如果 MaaCore 由包管理器安装，只需运行 `maa hot-update` 下载资源。

配置文件是否需要迁移取决于任务的运行方式。

| 运行方式 | 升级到 0.8 后的配置要求 |
| --- | --- |
| `maa run` 执行自定义任务 | 可继续使用 v1，也可迁移到 v2。每次运行的 profile 和任务文件必须使用同一版本 |
| `maa startup`、`maa fight` 等预定义命令 | 需要 v2 profile，见[创建 profile](02-quickstart.md#创建-profile) |
| 通过[后台服务](07-background.md#后台服务)运行自定义任务，或在一次运行中切换多个账号 | profile 和任务文件均需[迁移到 v2](#迁移-v1-配置) |

v1 和 v2 文件可以在同一配置目录中共存。0.9 将移除 v1 支持，升级到 0.9 前需完成迁移。v1 的配置格式见 [0.7.9 文档][v1-doc]。

从 Windows 图形界面导入任务的步骤见[迁移 WPF GUI 的任务](#迁移-wpf-gui-的任务)。

## 不兼容的变化

### 命令和脚本

以下变化也适用于脚本和定时任务中的命令。即使继续使用 v1，仍需移除 `-a` 和 `--addr`。

| 0.7 中的用法 | 0.8 中的替代方式 |
| --- | --- |
| `-a`、`--addr` | 将地址写入 v1 profile 的 `connection.address`，或按 v2 的[设备类型](04-devices.md#连接地址)设置地址。命令行通过 `-p <名称>` 选择 profile |
| `maa startup`、`maa closedown` 或 `maa fight` 的客户端、账号和上报参数 | 移至 [profile](03-profile.md#profile) |
| `overlays/` 下的参数文件 | 将参数改为命令行选项，或写入[自定义任务](06-tasks.md)。确认作战次数、理智药用量等限制后，将旧文件移出该目录。对应的预定义命令检测到旧文件时会报错 |
| `maa init` | 改用 `maa init <设备类型>` 创建 TOML 格式的 v2 profile。用 `--name` 指定新名称以保留原文件 |
| `maa migrate wpf` | 生成 v2 任务文件，需搭配 v2 profile |

### 安装和更新

macOS 和 Windows 上的默认目录已更改，Linux 和自定义路径不受影响。如果 maa-cli 提示在旧目录中找到配置，请按提示将配置复制到新目录。复制完成前，定时任务会运行失败。

Linux 预编译包要求 glibc 2.39 或更高版本。旧系统可通过 [Homebrew](01-install.md#包管理器) 安装或[从源码编译](01-install.md#从源码编译)。从源码编译时，请从 `--features` 中移除 `git2`，0.8 的所有构建均包含内置 Git 支持。

通过 SSH 更新资源需要系统提供 `ssh`。旧配置中的 `passphrase` 应删除，改为使用 ssh-agent 或在终端中输入密码。

0.8 使用新的安装目录。脚本中如有固定的安装路径，请改用 `maa dir library`、`maa dir resource` 和 `maa dir hot-update` 获取当前路径。确认不再需要回退到 0.7 后，可运行 `maa cleanup` 清理旧文件。

## 迁移 v1 配置

v2 将运行环境和任务内容分开配置。设备、客户端、默认账号及上报设置归入 profile，任务文件负责安排任务顺序、执行条件和参数。

配置目录由 `maa dir config` 给出。迁移时保留原文件，为新 profile 和任务文件分别取新名称。两份新文件都要在顶层声明版本号，YAML 写作 `version: 2`，TOML 写作 `version = 2`。仅转换文件格式或修改版本号不会迁移字段。

### 写入 [profile](03-profile.md)（`profiles/`）

设备类型决定可用的控制器。普通 ADB 设备使用 `device.type = "Generic"`。显式配置 ADB 控制器时，设置 `device.controller.type = "ADB"`。使用模拟器专用控制器时，参见[设备配置](04-devices.md)。

| v1 profile | v2 profile |
| --- | --- |
| `connection.preset` | `device.type` |
| `connection.address`、`connection.adb_path` | `device.address`、`device.adb_path`。设备自动获取地址时省略 `address` |
| `connection.config` | `device.controller.config` |
| `instance_options.touch_mode` | `device.controller.touch_mode`。原来使用 `MacPlayTools` 时，设置 `device.type = "PlayCover"` 并省略 `touch_mode` |
| `instance_options.adb_lite_enabled` | `device.controller.adb_lite` |
| `instance_options.kill_adb_on_exit` | 删除，v2 无对应设置 |
| `instance_options.deployment_with_pause` | `behavior.deployment_with_pause` |
| `resource.global_resource`、`resource.platform_diff_resource` | 删除，由 `client_type` 和 `device.type` 决定 |
| `resource.user_resource` | `advanced.user_resource` |
| `static_options.cpu_ocr`、`static_options.gpu_ocr` | `advanced.inference_engine`。CPU 使用 `"cpu"`，GPU 选择器写成字符串，如 `"webgpu:0"` |
| `behavior.auto_reconnect` | `true` 改为 `"always"`，`false` 改为 `"never"`。默认行为从每次掉线都重连改为[每个账号最多重连一次](03-profile.md#掉线后重新登录) |

v2 不再支持 `MaaFwAdb` 触控模式。触控可改用 `MaaTouch`，截图加速可使用[模拟器专用控制器](04-devices.md#截图和触控)。

以下字段原本写在任务文件中，迁移后也由 profile 管理。使用不同客户端、[上报](03-profile.md#上报)开关或上报 ID 时，分别建立 profile，通过 `-p` 选择。

| v1 任务文件 | v2 profile |
| --- | --- |
| 顶层 `client_type` 或 `params.client_type` | `client_type`。删除 `params.server`，上报服务器由客户端决定 |
| `StartUp` 的 `params.account_name` | [`account`](03-profile.md#账号)。需依次登录多个账号时，在任务文件的 [`sessions`](06-tasks.md#多个账号) 中分别指定 `account`，并启用 `start_game` |
| `params.report_to_penguin`、`params.penguin_id` | `report.penguin.enable`、`report.penguin.id` |
| `params.report_to_yituliu`、`params.yituliu_id` | `report.yituliu.enable`、`report.yituliu.id` |

### 写入[任务文件](06-tasks.md)（`tasks/`）

v2 默认启动游戏并在全部任务结束后关闭游戏。原先只操作已打开的游戏且运行后保留游戏界面的任务，需要在文件顶层同时设置 `start_game: false` 和 `close_game: false`。

| v1 任务文件 | v2 任务文件 |
| --- | --- |
| `startup`、`closedown` 及任务列表中的 `StartUp`、`CloseDown` | 分别改为顶层的 `start_game`、`close_game`，两者默认均为 `true`。从任务列表中删除这两类任务 |
| 任务的 `type` | 按任务类型的标准写法调整大小写。例如，将 `fight` 或 `FIGHT` 改为 `Fight`，将 `ssscopilot` 改为 `SSSCopilot` |
| `params` | 检查参数名和大小写，删除当前任务不支持的参数。固定值保留在 `params`，需交互输入的参数移至同级的 [`inputs`](06-tasks.md#运行时输入参数)。同一参数只能出现在其中一处 |
| `alternatives` | 改为 `options`。`default_index` 仍从 1 开始。若要默认选中第一项，需显式指定 `default_index: 1` |
| `deps` | 删除。v2 不支持根据另一项的回答决定是否提问，需将相关选择分开配置 |
| `variants` | 单个分支可将条件移至任务的 [`if`](06-tasks.md#条件)，参数并入 `params`。多个分支改用 [`overrides`](06-tasks.md#根据条件修改参数)，每项包含 `if` 和 `params` |
| `strategy` | 改为 `override_strategy`，取值仍为 `first` 或 `merge` |

如果你已经在使用 v2，删除 `inputs` 各项里的 `type`，保留任务本身的 `type`。例如，把 `times: { type: int }` 改为 `times: {}`。

### 条件和分支

v1 的 `variants` 同时决定任务是否执行以及使用哪些参数。v2 由任务的 `if` 决定是否执行，`overrides` 只修改参数。**没有分支匹配时，v1 跳过任务，v2 仍按基础参数执行。**

要保留原来的跳过行为，只有一个分支时，将条件直接写入任务的 `if`。例如，只在每周一打剿灭，可在 `Fight` 任务上设置 `if: { weekdays: [Mon], timezone: Game }`。

有多个分支时，在任务的 `if` 中用 `any` 列出所有分支的条件。如果其中有一个无条件执行的分支，可省略任务的 `if`。

分支中的 `params` 只能设置固定值。若各分支需要不同的输入选项，应拆成多个任务，分别设置互斥的 `if` 条件。

| v1 的 `condition.type` | v2 的 `if`（删除 `type`） |
| --- | --- |
| `Always` | 任务本身省略 `if`。使用 `first` 时，若最后一个分支是默认分支，可用 `not` 对前面所有条件的 `any` 取反 |
| `Weekday` | `weekdays` |
| `DayMod` | `divisor`、`remainder` |
| `Time` 的 `start`、`end` | `time_from`、`time_until` |
| `DateTime` 的 `start`、`end` | `date_from`、`date_until` |
| `OnSideStory` | `on_side_story: true`。删除 `client`，按 profile 的 `client_type` 判断活动 |
| `And` 或 `Combined` 的 `conditions` | `all` |
| `Or` 的 `conditions` | `any` |
| `Not` 的 `condition` | `not` |

### 时区

省略 `timezone` 或使用整数时，保留原有写法。如果原来用客户端名称指定时区，需区分[游戏日期和服务器时间](06-tasks.md#时区)。

- `Weekday` 和 `DayMod` 改用 `timezone: Game`，按 profile 对应区服的凌晨 4 点换日。`Weekday` 中的旧字段 `client` 也改为 `timezone: Game`。
- `Time` 和 `DateTime` 在 v1 中按服务器时间减去 4 小时判断，v2 的 `Game` 直接使用服务器时间。例如，官服 v1 的 12:00 对应 v2 游戏时间的 16:00。

若要保持 `Time` 和 `DateTime` 原有的生效时段且不修改起止时间，可将客户端名称替换为对应的整数偏移。官服、B 服和繁中服填 `4`，国际服填 `-11`，日服和韩服填 `5`。

### 对照试运行结果

`--dry-run` 不连接设备。以 v1 的 `default` 和 `daily`、v2 的 `default-v2` 和 `daily-v2` 为例，在 0.8 中分别预览两份配置。

```bash
maa run daily -p default --dry-run --batch -vv
maa run daily-v2 -p default-v2 --dry-run --batch
```

`--batch` 使用默认答案。没有默认值或需要核对其他选项时，去掉 `--batch` 并在终端输入相同的答案。v2 在标准输入来自管道时会自动进入批处理模式，忽略管道传入的答案。

v1 的预览需要已安装的 MaaCore 和资源。摘要中的 `Unstarted` 表示未实际执行，任务参数见标准错误中的 `Adding task` 日志。v2 直接打印[执行计划](05-commands.md#执行计划)。核对以下内容后，再切换脚本和定时计划中的任务名及 `-p` 参数。

- 任务顺序、关卡、作战次数、理智药和源石用量上限是否一致。
- 条件满足时是否应用预期参数，不满足时是否按预期跳过任务。每次预览只反映当前条件。
- 客户端、账号和上报设置是否对应。预览不验证设备连接和触控方式，需另行核对设备设置。
- 游戏启停和掉线重连是否符合预期。只有在本次运行中启动游戏，v2 才能自动重新登录。设置 `start_game: false` 时，`auto_reconnect = "always"` 也不会触发重登。

### 让 Agent 协助迁移

以下提示词适用于保留原文件、另存 v2 配置并对照预览的迁移方式。

```text
运行 maa --version，用对应的版本标签（Nightly 用 nightly）替换 <ref>，按 https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/<ref>/docs/zh-CN/09-migration.md 将我的 v1 配置迁移到 v2。
用 maa dir config 定位配置目录，检查相关脚本和定时任务，列出实际搭配的 profile 与任务文件。保留原文件并为新文件另取名称。涉及账号、登录、上报、理智药或源石用量时，先征求我的意见。不要在回复中贴出完整账号或上报 ID。
用相同的输入分别预览两份配置，旧版使用 --dry-run -vv，新版使用 --dry-run。列出差异、未覆盖的条件和预览无法验证的行为。不要实际执行任务，也不要修改脚本或定时任务。
```

## 迁移 `cli.toml` 中的资源设置

请从 `cli.toml` 中删除 `[core.components]` 和 `[cli.components]` 两节，并从安装或更新脚本中移除 `--no-resource`。这两节配置已不再生效。MaaCore 的动态库和基础资源随同一个安装包更新，`binary = false` 也不再阻止 `maa self update` 更新命令行程序。

maa-cli 不再对 MaaCore 下载镜像测速。请从安装和更新脚本中移除 `--test-time`（`-t`），否则命令会报错。`cli.toml` 中的 `core.test_time` 仍可保留，但不再生效。

使用 Mirror酱 时，每次自动检查都会查询最新资源版本。旧的 `resource.source.check_interval` 会被忽略。`hot_update.check_interval` 仍控制活动数据和紧急修复文件的检查间隔。

0.8 仍接受 `resource.backend` 和 `[resource.remote]`。省略 `backend` 或沿用 `"libgit2"` 时，默认使用内置的 `gix`。若需继续使用系统 Git，请显式设置 `backend = "git"` 并安装 Git 2.41 或更高版本。

改用 [`[resource.source]`](08-update.md#资源) 时，需同时移除 `resource.backend` 和 `[resource.remote]`，新旧设置不能混用。以下配置使用系统 Git 更新资源。

```toml
[resource]
auto_update = true

[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

## 迁移 WPF GUI 的任务

`maa migrate wpf` 将 Windows 图形界面导出的 JSON 配置中的任务队列转换为 v2 任务文件。此功能仍处于试验阶段，仅转换任务，需要另行[创建 v2 profile](02-quickstart.md#创建-profile)。

### 转换与导入

将 GUI 导出的文件保存为 `gui.json`，执行以下命令生成 `wpf.yaml` 并导入 `tasks/`。输出文件和导入的任务名均不能与已有文件重名。

```bash
maa migrate wpf gui.json wpf.yaml
maa import wpf.yaml
```

若导出文件包含多份配置，转换时可交互选择，也可通过 `--profile-name Default` 指定名为 `Default` 的配置。转换结束后，终端会列出未能转换的任务和设置。

### 核对转换结果

| 项目 | 核对内容 |
| --- | --- |
| 客户端 | 按转换结果在 profile 中设置 [`client_type`](03-profile.md#客户端)，与 GUI 使用的客户端保持一致 |
| 启动和关闭游戏 | 已启用的“开始唤醒”会转换为 `start_game: true`。生成的任务默认设置 `close_game: false`，如需自动关闭游戏请修改此项 |
| 已停用的任务 | 已停用的“开始唤醒”会被忽略。其余支持转换的已停用任务会保留，并设置 `params.enable: false` |
| 活动关卡 | 转换结果记录转换时查到的活动时间，之后不会随活动更新 |
| 自定义基建计划 | 确认 `filename` 指向可用的 JSON 文件。运行时相对路径以 `$MAA_CONFIG_DIR/infrast` 为基准。原配置启用了自定义排班时，可在转换命令中通过 `--custom-schedule <文件>` 指定计划文件 |
| 黑流树海刷开局 | 检查 `blackflow_start_animals` 和 `blackflow_start_rewards`。未指定动物或奖励时，转换结果会保留 `[]` 和 `0` |

最后通过 `maa run wpf --dry-run` 预览任务。若新建的 v2 profile 名称不是 `default`，请加上 `-p <名称>`。

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/zh-CN/config.md
