# 从 0.7 升级

升级到 0.8 后，原来安装的 MaaCore 和资源仍然可用。是否需要立即迁移配置，取决于你平时用哪些命令：

- **用 `maa run` 执行任务**：0.8 仍能读取 0.7 的 v1 配置。旧 profile 和旧任务文件可以继续搭配使用，但不能和 v2 文件混用。
- **直接运行 `maa fight` 等预定义任务**：需要 v2 profile。可以[迁移旧配置](#迁移-v1-配置)，也可以用 `maa init <设备类型>` [新建一份](02-quickstart.md#创建-profile)。

v2 支持依次登录多个账号，并在执行任务前检查配置。0.9 将不再支持 v1，请在升级到 0.9 前完成迁移。旧版用法见 [0.7.9 文档][v1-doc]。

## 不兼容的变化

### 命令和脚本

| 0.7 中的用法 | 0.8 中的变化 |
| --- | --- |
| `maa startup`、`maa closedown` 或 `maa fight` 的客户端、账号或上报参数 | 改在 [profile](03-profile.md#profile) 中设置 |
| `-a` 或 `--addr` | v1 和 v2 都已移除这两个选项。v1 用 `connection.address`，v2 按[设备类型](04-devices.md#连接地址)设置地址。脚本和定时任务用 `-p <名称>` 选择 profile |
| `overlays/` 中的参数文件 | 把仍需使用的参数写进命令行或[自定义任务](06-tasks.md)，再移走原文件。运行对应的预定义任务时，如果旧文件仍在，命令会报错 |
| `maa init` | 现在用 `maa init <设备类型>` 生成 TOML 格式的 v2 profile。要保留原来的 v1 配置，用 `--name` 指定新名称 |
| `maa migrate wpf` | 生成的任务文件是 v2 格式，需搭配 v2 profile |

### 安装和更新

- **Linux 预编译版**需要 glibc 2.39 或更高版本。旧系统可以用 [Homebrew](01-install.md#包管理器) 安装或[从源码编译](01-install.md#从源码编译)。
- **从源码编译**时，移除 `--features` 中的 `git2`。内置 Git 现在始终启用。
- **通过 SSH 更新资源**时，系统需要安装 `ssh`。删除旧配置中的 `passphrase`，改用 ssh-agent 或在终端输入密码。
- **脚本中引用安装路径**时，用 `maa dir library`、`maa dir resource` 和 `maa dir hot-update` 获取当前路径。更新后，MaaCore 和资源所在的目录可能会变。

首次更新时，0.8 会把 MaaCore 和资源装到新目录，保留旧文件以便回退到 0.7。确认不再需要回退后，再运行 `maa cleanup` 清理旧文件。

## 迁移 v1 配置

用 `maa dir config` 找到配置目录。保留原文件，给新文件取不同的名称。新的 profile 和任务文件都要在顶层写 `version: 2`（TOML 用 `version = 2`）。

### 写入 [profile](03-profile.md)（`profiles/`）

| v1 中的位置 | v2 profile |
| --- | --- |
| `connection.preset` | `device.type`。普通 ADB 连接用 `Generic`，其他预设见[设备](04-devices.md) |
| `connection.address`、`connection.adb_path` | `device.address`、`device.adb_path`。设备自动获取地址时省略 `address` |
| `connection.config` | `device.controller.config` |
| `instance_options.touch_mode` | `device.controller.touch_mode`。`MacPlayTools` 改用 `device.type = "PlayCover"`，省略 `touch_mode` |
| `instance_options.adb_lite_enabled` | `device.controller.adb_lite` |
| `instance_options.kill_adb_on_exit` | 删除，v2 没有对应设置 |
| `instance_options.deployment_with_pause` | `behavior.deployment_with_pause` |
| `resource.global_resource`、`resource.platform_diff_resource` | 删除，由 `client_type` 和 `device.type` 决定 |
| `resource.user_resource` | `advanced.user_resource` |
| `static_options.cpu_ocr`、`static_options.gpu_ocr` | `advanced.inference_engine`。CPU 用 `"cpu"`，GPU 选择器写成字符串，如 `"webgpu:0"` |
| `behavior.auto_reconnect` | `true` 改为 `"always"`，`false` 改为 `"never"`。省略时从每次重连变为[每个账号最多一次](03-profile.md#掉线后重新登录) |
| 任务文件中的 `client_type` 或 `params.client_type` | `client_type`。删除任务中的 `params.server`，上报服务器由客户端决定 |
| `StartUp` 的 `params.account_name` | [`account`](03-profile.md#账号)。多个账号改在任务文件的 [`sessions`](06-tasks.md#多个账号) 中分别写 `account`，并启用 `start_game` |
| `params.report_to_penguin`、`params.penguin_id` | `report.penguin.enable`、`report.penguin.id` |
| `params.report_to_yituliu`、`params.yituliu_id` | `report.yituliu.enable`、`report.yituliu.id` |

使用 ADB 控制器时，设置 `device.controller.type` 为 `ADB`。客户端、[上报](03-profile.md#上报)开关或 ID 不同时，分别建 profile，用 `-p` 选择。

v2 不再支持 `MaaFwAdb` 触控模式。请改用 `MaaTouch`。如果原来使用 `MaaFwAdb` 加速模拟器截图，请在 profile 中选择[对应的模拟器类型](04-devices.md)。

### 写入[任务文件](06-tasks.md)（`tasks/`）

| v1 中的位置 | v2 任务文件 |
| --- | --- |
| `StartUp` 和 `CloseDown` 任务，或 `startup` 和 `closedown` | 删除这两类任务，在文件顶层设置 `start_game` 和 `close_game`。两者默认都是 `true`，原来不启动或不关闭游戏的要显式设为 `false` |
| `params` | 固定值留在 `params`。需要提问的参数移到同级的 [`inputs`](06-tasks.md#运行时输入参数)，同一参数只写一处 |
| `alternatives` | 改为 `options`。`default_index` 仍从 1 开始，原来省略且想默认选第一项的要写 `default_index: 1` |
| `deps` | 删除 `deps`。v2 不能按其他参数的回答决定是否提问，请把不同的选择分开配置。 |
| `variants` | 只有一个分支时，把条件写在任务的 [`if`](06-tasks.md#条件)，参数并入 `params`。多个分支用 [`overrides`](06-tasks.md#根据条件修改参数)，每项写 `if` 和 `params` |
| `strategy` | `override_strategy` (`first` / `merge`) |

**注意跳过条件。** v1 没有匹配的分支时跳过任务。v2 没有匹配的 `overrides` 时仍会执行基础参数。要保留跳过行为，在任务的 `if` 中用 `any` 列出所有分支的条件。如果某个分支始终生效，省略任务的 `if`。

`overrides` 只能设置固定值。各分支要问的问题不同时，拆成 `if` 互斥的任务。

| 条件中的 `type` | `if` 中的写法（删除 `type`） |
| --- | --- |
| `Always` | 任务本身省略 `if`。使用 `first` 时，最后的默认分支用 `any` 汇总前面的条件，再用 `not` 取反 |
| `Weekday` | `weekdays` |
| `DayMod` | `divisor`、`remainder` |
| `Time` + `start`、`end` | `time_from`、`time_until` |
| `DateTime` + `start`、`end` | `date_from`、`date_until` |
| `OnSideStory` | `on_side_story: true`。删除 `client`，活动按 profile 的 `client_type` 判断 |
| `And` / `Combined` + `conditions` | `all` |
| `Or` + `conditions` | `any` |
| `Not` + `condition` | `not` |

`timezone` 原来填客户端名称的改为 `Game`，按 profile 中的客户端计算。原来省略或填整数的保持不变。

### 对照试运行结果

在 0.8 中分别预览新旧组合。以下命令用 `--batch` 选择默认答案。没有默认值或需要核对其他选项时，去掉 `--batch`，在终端里给出相同的答案。通过管道传入答案时，v2 会自动进入批处理模式，忽略管道输入。

```bash
maa run daily -p default --dry-run --batch -vv
maa run daily-v2 -p default-v2 --dry-run --batch
```

v1 需要已安装的 MaaCore 和资源。摘要里的 `Unstarted` 表示没有实际执行，参数见 `-vv` 输出到标准错误的 `Adding task` 日志。v2 直接打印计划。按顺序核对任务、关卡、次数、客户端和上报设置，无需逐行比较文本。预览只反映当前条件，记得分别检查执行、覆盖和跳过的情况。

`--dry-run` 不会连接设备。另行核对触控模式。v2 只有在本次运行中启动游戏才会自动重新登录，`start_game: false` 时即使设为 `"always"` 也不会重登。确认后再更新脚本和定时任务中的任务名及 `-p` 参数。

### 让 Agent 协助迁移

```text
先运行 maa --version，用对应的版本标签（Nightly 用 nightly）替换 <ref>，再阅读 https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/<ref>/docs/zh-CN/09-migration.md 帮我把 maa-cli 的 v1 配置迁移到 v2。先用 maa dir config 找到并阅读整个配置目录，检查相关脚本和定时任务，列出任务与 profile 的实际搭配。
保留全部原文件，另取新名称写入 v2 配置。遇到账号、登录、上报或消耗理智药、源石等资源的设置，先问我再决定。不要在回复中贴出完整账号或上报 ID。
分别用 --dry-run -vv 预览旧配置、用 --dry-run 预览新配置，使用相同的答案，逐项对照任务和参数。列出差异、未覆盖的条件和无法从预览验证的行为。不要实际执行任务，也不要修改脚本或定时任务。
```

## 迁移 `cli.toml` 中的资源设置

0.8 仍支持 `resource.backend` 和 `[resource.remote]`。如果改用新的 [`[resource.source]`](08-update.md#资源)，请同时删除这两项旧设置。两种写法不能混用。

例如，使用系统的 Git 下载资源：

```toml
[resource]
auto_update = true

[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

`libgit2` 后端已移除。旧配置如果指定了 `libgit2`，maa-cli 会自动改用内置的 `gix`。

## 迁移 WPF GUI 的任务

从 MAA 的 Windows 图形界面导出 `gui.json`，再将它转换为 v2 任务文件并导入：

```bash
maa migrate wpf gui.json daily.yaml
maa import daily.yaml
```

如果 `gui.json` 包含多份配置，转换时会提示你选择。也可以在 `maa migrate wpf` 命令中加上 `--profile-name Default`，直接选择名为 `Default` 的配置。

这项功能仍在试验阶段。首次运行前，请检查以下几项：

- **客户端**：按命令提示，在 v2 profile 中设置与 GUI 一致的 [`client_type`](03-profile.md#客户端)。
- **已停用的任务**：除已停用的“开始唤醒”外，其余任务都会保留，停用状态在 YAML 中写作 `enable: false`。
- **活动关卡**：文件中记录的是转换时查到的活动时间，之后不会自动更新。
- **自定义基建计划**：检查 `filename`。相对路径以 `$MAA_CONFIG_DIR/infrast` 为基准，也可以在转换时用 `--custom-schedule <文件>` 指定计划文件。
- **黑流树海刷开局**需要 `blackflow_start_animals` 和 `blackflow_start_rewards`。没有指定动物或奖励时，转换结果会保留 `[]` 和 `0`。

最后，预览导入的任务：

```bash
maa run daily --dry-run
```

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/zh-CN/config.md
