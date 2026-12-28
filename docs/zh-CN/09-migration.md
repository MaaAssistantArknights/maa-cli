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
- **从源码编译**时，移除 `--features` 中的 `git2`、`vendored-openssl` 和 `vendored-libgit2`。内置 Git 现在始终启用。
- **通过 SSH 更新资源**时，系统需要安装 `ssh`。删除旧配置中的 `passphrase`，改用 ssh-agent 或在终端输入密码。
- **脚本中引用安装路径**时，用 `maa dir library`、`maa dir resource` 和 `maa dir hot-update` 获取当前路径。更新后，MaaCore 和资源所在的目录可能会变。

首次更新时，0.8 会把 MaaCore 和资源装到新目录，保留旧文件以便回退到 0.7。确认不再需要回退后，再运行 `maa cleanup` 清理旧文件。

## 迁移 v1 配置

从 0.8.0-beta.2 起，已移除逐文件转换的 `maa migrate v1`。先用 `maa dir config` 找到配置目录，核对脚本、定时任务和常用命令中每个任务搭配的 profile。保留原文件，为 v2 文件取新名称。只改扩展名会让 maa-cli [只读到其中一份](03-profile.md#文件格式)。

### 两个任务共用一个旧 profile

下面的 `maa run daily` 和 `maa run jp` 都用同一台 ADB 设备。前者使用官服，匿名向企鹅物流上报；后者使用日服，不上报。两个任务都在已经打开的游戏中执行，结束后保持游戏开启。

`profiles/default.yaml`

```yaml
connection:
  preset: ADB
  address: "127.0.0.1:5555"
```

`tasks/daily.yaml`

```yaml
client_type: Official
tasks:
  - type: Fight
    params:
      times: { default: 2 }
      report_to_penguin: true
    variants:
      - condition: { type: Weekday, weekdays: [Mon, Wed], timezone: Official }
        params: { stage: "1-7" }
      - condition: { type: Weekday, weekdays: [Tue, Thu], timezone: Official }
        params: { stage: CE-6 }
```

`tasks/jp.yaml`

```yaml
client_type: YoStarJP
tasks:
  - type: Fight
    params:
      stage: { alternatives: ["1-7", "1-8"], default_index: 1 }
      times: 1
```

### 按客户端和上报设置拆分 profile

v2 把客户端和上报设置移到了 profile。为这两组设置各建一份 profile，执行时用 `-p` 选择。即便客户端相同，只要上报开关或 ID 不同，也要分别配置。若原来指定了账号，核对 [`account`](03-profile.md#账号) 或 [`sessions`](06-tasks.md#多个账号)，并启用登录。

`profiles/cn.yaml`

```yaml
version: 2
client_type: Official
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
report:
  penguin: { enable: true }
```

`profiles/jp.yaml`

```yaml
version: 2
client_type: YoStarJP
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
```

### 改写条件和提问

`daily` 只在游戏日的周一至周四执行。v1 没有匹配的 `variants` 时跳过任务，而 v2 没有匹配的 `overrides` 时仍会执行基础参数。因此先用 `if` 限定执行日期，再用 `overrides` 把周二、周四的关卡改为 CE-6。次数从 `params` 移到 `inputs`，直接回车仍为 2 次。

`tasks/daily-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    if: { weekdays: [Mon, Tue, Wed, Thu], timezone: Game }
    params: { stage: "1-7" }
    inputs:
      times: { default: 2 }
    overrides:
      - if: { weekdays: [Tue, Thu], timezone: Game }
        params: { stage: CE-6 }
```

如果原来用 `strategy: merge` 叠加多个匹配项，改用 `override_strategy: merge`，保持原顺序。若不同条件下要问不同的问题，把它们拆成 `if` 互斥的任务。

`jp` 把关卡选项从 `alternatives` 改为 `options`。`default_index` 仍从 1 开始，固定次数留在 `params`。

`tasks/jp-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    params: { times: 1 }
    inputs:
      stage: { options: ["1-7", "1-8"], default_index: 1 }
```

### 对照试运行结果

在 0.8 中分别预览新旧组合。以下命令用 `--batch` 选择默认答案。没有默认值或需要核对其他选项时，去掉 `--batch`，在终端里给出相同的答案。通过管道传入答案时，v2 会自动进入批处理模式，忽略管道输入。

```bash
maa run daily --dry-run --batch -vv
maa run daily-v2 -p cn --dry-run --batch
maa run jp --dry-run --batch -vv
maa run jp-v2 -p jp --dry-run --batch
```

v1 需要已安装的 MaaCore 和资源。摘要里的 `Unstarted` 表示没有实际执行，参数见 `-vv` 输出到标准错误的 `Adding task` 日志。v2 直接打印计划。按顺序核对任务、关卡、次数、客户端和上报设置，无需逐行比较文本。预览只反映当前条件，记得分别检查执行、覆盖和跳过的情况。

`--dry-run` 不会连接设备。另行核对触控模式和掉线重连策略。上面的两个新 profile 显式指定了 `MiniTouch` 和 `auto_reconnect: always`。v2 只有在本次运行中启动了游戏才会自动重新登录，因此示例中即使设为 `always`，`start_game: false` 也会使这项设置失效。确认后再更新脚本和定时任务中的任务名和 `-p` 参数。

### 让 Agent 协助迁移

```text
请阅读 https://github.com/MaaAssistantArknights/maa-cli/blob/v0.8.0-beta.2/docs/zh-CN/09-migration.md 帮我把 maa-cli 的 v1 配置迁移到 v2。先用 maa dir config 找到并阅读整个配置目录，检查相关脚本和定时任务，列出任务与 profile 的实际搭配。
保留全部原文件，另取新名称写入 v2 配置。遇到账号、登录、上报或消耗理智药、源石等资源的设置，先问我再决定。不要在回复中贴出完整账号或上报 ID。
分别用 --dry-run -vv 预览旧配置、用 --dry-run 预览新配置，使用相同的答案，逐项对照任务和参数。列出差异、未覆盖的条件和无法从预览验证的行为。不要实际执行任务，也不要修改脚本或定时任务。
```

### v1 和 v2 的区别

| v1 | v2 |
| --- | --- |
| `variants` 决定任务参数，没有匹配项时跳过任务 | 用 [`if`](06-tasks.md#条件) 决定是否执行，用 [`overrides`](06-tasks.md#根据条件修改参数) 修改参数 |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"], timezone = "Game" }`，不接受客户端名称 |
| `StartUp` 和 `CloseDown` 任务，或 `startup` 和 `closedown` | [`start_game` 和 `close_game`](06-tasks.md#启动和关闭游戏)，默认在任务开始前启动游戏、结束后关闭游戏 |
| 需要交互输入的参数写在 `params` 中 | 改写在 [`inputs`](06-tasks.md#运行时输入参数) 中 |
| `StartUp` 的 `account_name` | profile 的 [`account`](03-profile.md#账号) 或任务文件的 [`sessions`](06-tasks.md#多个账号) |
| `[connection]` 和 `preset` | [`[device]`](04-devices.md) 和 `type`。触控模式在 `[device.controller]` 中设置，默认值取决于设备类型 |
| `[resource]` 中的 `global_resource` 和 `platform_diff_resource` | 由 [`client_type`](03-profile.md#客户端) 和设备类型决定 |
| 每次掉线都重新登录 | [`behavior.auto_reconnect`](03-profile.md#掉线后重新登录) 默认为 `"once"`，每个账号最多重新登录一次 |

v2 不再支持 `MaaFwAdb` 触控模式。请改用 `MaaTouch`。如果原来使用 `MaaFwAdb` 加速模拟器截图，请在 profile 中选择[对应的模拟器类型](04-devices.md)。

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
