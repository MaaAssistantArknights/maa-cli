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

下面把 `profiles/default.toml` 和 `tasks/daily.toml` 分别转换为 `profiles/main.toml` 和 `tasks/daily-v2.toml`。先用新名称测试，原来的 `maa run daily` 仍可使用旧配置。不要只改扩展名，否则 maa-cli [只会读取其中一份](03-profile.md#文件格式)。

### 转换文件

进入 `maa dir config` 显示的配置目录，运行：

```bash
maa migrate v1 profile profiles/default.toml profiles/main.toml
maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
```

迁移命令不会修改原文件，新文件不保留原有注释。如果遇到无法自动转换的设置，例如运行时选择客户端，命令会指出具体位置，不生成对应的文件。按提示调整后再转换。

### 核对客户端和上报设置

v1 允许在任务文件中指定客户端和上报选项，v2 把它们集中在 profile 中。按迁移命令的提示检查 `profiles/main.toml`，补上缺少的设置。

例如，使用官服并向企鹅物流上报时，确认第一个表头之前有 `client_type = "Official"`，再检查上报设置：

```toml
[report.penguin]
enable = true
id = "12345678"
```

将示例中的 `id` 换成自己的用户 ID，或省略这一行以匿名上报。

### 试运行并切换配置

先预览新任务，确认关卡、次数和执行顺序：

```bash
maa run daily-v2 -p main --dry-run
```

确认无误后，实际执行一次：

```bash
maa run daily-v2 -p main
```

同一份 profile 如果还供其他 v1 任务使用，先迁移这些任务。全部验证通过后，把旧文件移出配置目录，再把 `main.toml` 改名为 `default.toml`，把 `daily-v2.toml` 改名为 `daily.toml`。这样原来的 `maa run daily` 就会使用新配置。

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

v2 不再支持 `MaaFwAdb` 触控模式。迁移时会自动改为 `MaaTouch`。如果原来使用 `MaaFwAdb` 加速模拟器截图，请在 profile 中选择[对应的模拟器类型](04-devices.md)。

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
