# 从 0.7 升级

0.8 换用了新的 v2 配置格式，支持多个账号，还会在运行之前检查配置有没有写错。

在 0.8 中，旧的 v1 格式仍然可以用于 `maa run`，但是 `maa fight` 等预定义任务只支持 v2。0.9 将不再支持 v1，所以建议尽早[迁移](#迁移-v1-配置)。v1 格式的说明见 [0.7.9 的文档][v1-doc]。

## 不兼容的变化

升级之前，看看以下变化会不会影响你的配置和脚本：

| 变化 | 需要做什么 |
| --- | --- |
| Linux 的预编译版本需要 glibc 2.39 或更高版本 | 在更旧的系统上，使用 [Homebrew](01-install.md#包管理器) 安装或者[从源码编译](01-install.md#从源码编译) |
| `maa fight` 等[预定义任务](05-commands.md#预定义任务)需要 v2 的 profile | 使用 `maa init <设备类型>` 创建，或者[迁移](#迁移-v1-配置)已有的 profile |
| `maa startup`、`maa closedown` 和 `maa fight` 不再接受客户端、账号和上报的参数 | 写在 [profile](03-profile.md#profile) 中 |
| v1 和 v2 均不再接受 `-a` 和 `--addr` | 按[设备类型](04-devices.md#连接地址)配置地址（v1 用 `connection.address`），脚本和定时任务改用 `-p <名字>` 选择 profile |
| 不再读取 `overlays/` 中的文件，预定义任务有对应的文件时会报错 | 将需要的参数写在命令行或者[自定义任务](06-tasks.md)中，然后删除文件 |
| `maa init <设备类型>` 创建 v2 的 profile，使用 TOML 模板 | 已有 v1 的任务文件时，使用 `--name` 换一个名字，或者先迁移任务文件 |
| `maa migrate wpf` 生成 v2 的任务文件 | 配合 v2 的 profile 使用 |
| 通过 SSH 更新资源需要安装 `ssh` | 移除旧的 `passphrase` 设置，使用 ssh-agent，或者在终端中输入密码 |
| MaaCore 和资源的安装目录可能随更新变化 | 脚本中通过 `maa dir library`、`maa dir resource` 和 `maa dir hot-update` 获取 |
| `maa remainder` 有 v2 profile 时默认使用游戏时间 | 需要本地时间时加上 `--timezone=Local` |
| 删除了编译特性 `git2`、`vendored-openssl` 和 `vendored-libgit2`，内置的 Git 实现始终启用 | 从源码编译时修改 `--features` |

0.7 安装的 MaaCore 和资源可以继续使用，不用重新安装。下次更新时，新版本会安装到新的目录，不会动原来的文件，所以你还可以换回 0.7。确定不再需要后，运行 `maa cleanup` 删除它们。

## 迁移 v1 配置

Profile 和任务文件必须使用同一个版本，所以要一起迁移。maa-cli 可以帮你转换，它会生成新的文件，不会修改原来的，但是注释不会保留。

以下步骤以 `profiles/default.toml` 和 `tasks/daily.toml` 为例：

1. 转换 profile 和任务文件：

   ```bash
   cd "$(maa dir config)"
   maa migrate v1 profile profiles/default.toml profiles/main.toml
   maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
   ```

2. 检查新的 profile。v1 可以在任务文件中设置客户端和上报，而 v2 都写在 profile 中，所以要自己补上，命令会提示你检查哪些内容。例如，使用官服并上报到企鹅物流：

   ```toml
   client_type = "Official"

   [report.penguin]
   enable = true
   id = "12345678"
   ```

3. 预览转换后的任务，没有问题再运行：

   ```bash
   maa run daily-v2 -p main --dry-run
   maa run daily-v2 -p main
   ```

4. 全部迁移后，删除旧文件，再把新文件改成原来的名字。

新旧文件的名字不能只有扩展名不同，因为 maa-cli 只会读取其中一个。

有些 v1 的写法没法转换，例如在运行时选择客户端。这时命令会指出是哪里，不会生成文件，你要先修改原来的文件。

### v1 和 v2 的区别

如果你想自己改写，或者检查转换的结果，可以参考下表：

| v1 | v2 |
| --- | --- |
| 任务的 `variants` 决定参数，都不匹配时跳过任务 | [`overrides`](06-tasks.md#根据条件修改参数) 修改参数，[`if`](06-tasks.md#条件) 决定是否执行 |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"] }`，默认使用游戏时间 |
| `StartUp` 和 `CloseDown` 任务，或者 `startup` 和 `closedown` | [`start_game` 和 `close_game`](06-tasks.md#启动和关闭游戏)，默认在所有任务之前启动游戏，之后关闭游戏 |
| 需要输入的参数写在 `params` 中 | 写在 [`inputs`](06-tasks.md#运行时输入参数) 中 |
| `StartUp` 的 `account_name` | profile 中的 [`account`](03-profile.md#账号) 或者任务文件中的 [`sessions`](06-tasks.md#多个账号) |
| `[connection]` 和其中的 `preset` | [`[device]`](04-devices.md) 和其中的 `type`，触控模式写在 `[device.controller]` 中，默认值取决于设备 |
| `[resource]` 中的 `global_resource` 和 `platform_diff_resource` | 由 [`client_type`](03-profile.md#客户端) 和设备类型决定 |
| 掉线后总是重新登录 | [`behavior.auto_reconnect`](03-profile.md#掉线后重新登录) 默认为 `"once"`，每个账号最多一次 |

v2 不支持触控模式 `MaaFwAdb`，转换时会改为 `MaaTouch`。如果你原来用它来加快模拟器的截图，请改用[对应的设备类型](04-devices.md)。

## 迁移 `cli.toml` 中的资源设置

0.8 使用 [`[resource.source]`](08-update.md#资源) 设置资源的来源。原来的 `resource.backend` 和 `[resource.remote]` 仍然可以使用，不改也没关系。

如果改用新的写法，要删除原来的两项，它们不能同时使用：

```toml
[resource]
auto_update = true

# 原来是 resource.backend 和 [resource.remote]
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

后端 `libgit2` 已经移除，如果设置了它，会自动改用内置的 `gix`。

## 迁移 WPF GUI 的任务

如果你用过 MAA 的 Windows 图形界面，可以用 `maa migrate wpf` 把它的配置转换为任务文件。这个功能还在实验中，转换后请仔细检查。

先从 GUI 中导出配置，得到 `gui.json`，然后转换并导入：

```bash
maa migrate wpf gui.json daily.yaml
maa import daily.yaml
```

如果有多份配置，命令会让你选择一份。你也可以用 `--profile-name` 直接指定，例如 `--profile-name Default`。

转换之后，检查以下内容：

- **客户端**：命令会告诉你 GUI 使用的客户端，在 profile 中设置同样的 [`client_type`](03-profile.md#客户端)。
- **关闭的任务**：GUI 中关闭的任务会保留在文件中，并设置 `enable = false`。关闭的“开始唤醒”不会保留。
- **活动关卡**：活动的开放时间是转换时写入的，之后不会自动更新。
- **自定义基建计划**：检查 `filename` 是否指向正确的文件。相对路径相对于配置目录中的 `infrast` 目录。转换时也可以用 `--custom-schedule <文件>` 指定计划。

最后，预览转换后的任务：

```bash
maa run daily --dry-run
```

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/zh-CN/config.md
