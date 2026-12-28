# 从 0.7 升级

0.8 使用新的 v2 配置格式，支持多个账号，并在运行前检查配置中的错误。旧的 v1 格式在 0.8 中仍然可以通过 `maa run` 运行，0.9 将不再支持，请参考 [0.7.9 的文档][v1-doc]了解它的写法。

## 不兼容的变化

| 变化 | 需要做什么 |
| --- | --- |
| Linux 的预编译版本需要 glibc 2.39 或更高版本 | 在更旧的系统上[从源码编译](install.md#从源码编译) |
| `maa fight` 等[预定义任务](usage.md#预定义任务)需要 v2 的 profile | 使用 `maa init` 创建，或者[迁移](#迁移-v1-配置)已有的 profile |
| `maa startup`、`maa closedown` 和 `maa fight` 不再接受客户端、账号和上报的参数 | 写在 [profile](config.md#profile) 中 |
| v1 和 v2 均不再接受 `-a` 和 `--addr` | 地址写入 profile，v1 用 `connection.address`，v2 用 `device.controller.address`（AVD 用 `device.address`）。脚本和定时任务改用 `-p <名字>` 选择 profile |
| 不再读取 `overlays/` 中的文件，预定义任务有对应的文件时会报错 | 将需要的参数写在命令行或者[自定义任务](tasks.md)中，然后删除文件 |
| `maa init` 创建 v2 的 profile，默认使用 TOML 格式 | 已有 v1 的任务文件时，使用 `--name` 换一个名字，或者先迁移任务文件 |
| `maa migrate wpf` 生成 v2 的任务文件 | 配合 v2 的 profile 使用 |
| 通过 SSH 更新资源时，需要安装 `ssh`，并且不再读取 `passphrase` | 使用 ssh-agent，或者在终端中输入密码 |
| MaaCore 和资源的安装目录在每次更新后都会变化 | 脚本中通过 `maa dir library`、`maa dir resource` 和 `maa dir hot-update` 获取 |
| `maa remainder` 默认使用 v2 profile 的游戏时间，而不是本地时间 | 需要本地时间时加上 `--timezone=Local` |
| 删除了编译特性 `git2`、`vendored-openssl` 和 `vendored-libgit2`，内置的 Git 实现始终启用 | 从源码编译时修改 `--features` |

0.7 安装的 MaaCore 和资源可以继续使用，直到下次更新。更新会安装到新的目录，不修改 0.7 的文件，因此仍然可以换回 0.7。不再需要时，运行 `maa cleanup` 删除这些文件。

## 迁移 v1 配置

一次运行中，profile 和任务文件必须使用相同的版本，因此需要一起迁移。以 `profiles/default.toml` 和 `tasks/daily.toml` 为例：

1. 转换为新的文件。原文件保持不变，其中的注释不会保留：

   ```bash
   cd "$(maa dir config)"
   maa migrate v1 profile profiles/default.toml profiles/main.toml
   maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
   ```

2. 根据命令的提示检查 profile。旧的任务文件中包含了客户端和上报的设置，这些设置需要写在新的 profile 中：

   ```toml
   client_type = "Official"

   [report.penguin]
   enable = true
   id = "12345678"
   ```

3. 预览转换后的任务，确认后运行：

   ```bash
   maa run daily-v2 -p main --dry-run
   maa run daily-v2 -p main
   ```

全部迁移后，可以删除旧文件，并将新文件改为原来的名字。新旧文件不能只有扩展名不同，因为 maa-cli 只会读取其中一个。

任务文件中有 v2 无法表达的内容时，例如运行时选择客户端，命令会指出对应的位置，不生成文件。

### v1 和 v2 的区别

| v1 | v2 |
| --- | --- |
| 任务的 `variants` 决定参数，都不匹配时跳过任务 | [`overrides`](tasks.md#根据条件修改参数) 修改参数，[`if`](tasks.md#条件) 决定是否执行 |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"] }`，默认使用游戏时间 |
| `StartUp` 和 `CloseDown` 任务，或者 `startup` 和 `closedown` | [`start_game` 和 `close_game`](tasks.md#启动和关闭游戏)，默认在所有任务之前启动游戏，之后关闭游戏 |
| 需要输入的参数写在 `params` 中 | 写在 [`inputs`](tasks.md#运行时输入参数) 中 |
| `StartUp` 的 `account_name` | profile 中的 [`account`](config.md#账号) 或者任务文件中的 [`sessions`](tasks.md#多个账号) |
| `[connection]` 和其中的 `preset` | [`[device]`](config.md#设备) 中的 `type` 指定设备。普通 ADB 连接选 `Generic`，连接参数写在 `[device.controller]` 中 |
| `[instance_options]` 中的 `touch_mode` | `device.controller.touch_mode`，默认值从 `MiniTouch` 改为 `MaaTouch`。迁移时遇到 `MaaFwAdb` 会提示并改用 `MaaTouch` |
| `[resource]` 中的 `global_resource` 和 `platform_diff_resource` | 由 [`client_type`](config.md#客户端) 和设备类型决定 |
| 掉线后总是重新登录 | [`behavior.auto_reconnect`](config.md#其他选项) 默认为 `"once"`，每个账号最多一次 |

## 迁移 `cli.toml` 中的资源设置

`cli.toml` 不需要迁移。`resource.backend` 和 `[resource.remote]` 仍然可以使用，后端 `libgit2` 等同于 `gix`。改用 [`[resource.source]`](cli-config.md#资源) 时，需要删除这两项，新旧写法不能同时使用：

```toml
[resource]
auto_update = true

# 原来是 resource.backend 和 [resource.remote]
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

## 迁移 WPF GUI 的任务

`maa migrate wpf` 将 MAA 的 Windows 图形界面导出的配置转换为任务文件。这是实验功能，运行前请仔细检查生成的文件：

```bash
maa migrate wpf gui.json daily.yaml
maa migrate wpf gui.json daily.yaml --profile-name Default # 选择其中的某个配置
```

- 默认使用 GUI 当前的配置。省略输出文件时，在 `gui.json` 旁边生成 `gui.toml`。已有同名文件时会报错。
- 命令会提示 GUI 使用的客户端，需要在 profile 中设置相同的 `client_type`。
- 关闭的任务会保留，并设置 `enable = false`。
- 活动关卡的开放时间来自迁移时的活动信息，之后不会自动更新。
- 基建计划文件的路径保持不变，需要确认在当前设备上能够访问。

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/zh-CN/config.md
