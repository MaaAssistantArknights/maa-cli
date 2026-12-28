# 常见问题

## 无法连接设备

按顺序检查：

1. 模拟器和游戏启动了吗？除了 `maa startup`，其他预定义任务都不会启动它们。
2. 设备类型对吗？Profile 中的 `type` 要和你的[设备](04-devices.md)一致。
3. 用 ADB 连接时，运行 `adb devices` 能看到设备吗？它的状态应该是 `device`。如果是通过网络连接，但是没有看到设备，先运行 `adb connect <地址>`。
4. `address` 对吗？不同的模拟器使用不同的[端口][emulator-ports]，多开时每个实例的端口也不同。
5. 用 PlayCover 时，启用 MaaTools 了吗？`address` 中的端口要和游戏窗口标题栏上的一样。
6. 分辨率是 16:9，并且不低于 1280 × 720 吗？如果日志中有 `UnsupportedResolution`，就是分辨率的问题。

如果还是连不上，加上 `-vv` 再运行一次，或者查看 [MaaCore 的日志](05-commands.md#maacore-的日志)。

## There is no profile `default`

你还没有创建 profile。先按照[快速开始](02-quickstart.md#创建-profile)创建一个。

如果你创建的 profile 用的是其他名字，用 `-p <名字>` 选择它。

## uses config v1, but config v2 is required

你的 profile 还是 0.7 的 v1 格式，而 `maa fight` 等预定义任务只支持 v2。请[迁移 v1 配置](09-migration.md#迁移-v1-配置)。

## has no effect any more, please remove it

0.7 可以用 `overlays` 目录中的文件修改预定义任务的参数，0.8 不再支持。你可能在这些文件中限制了理智药的数量，为了不让这些限制悄悄失效，maa-cli 会报错。

把还需要的参数写在命令行或[自定义任务](06-tasks.md)中，然后删除报错中提到的文件。

## the activities of the game are unknown

任务使用了 `on_side_story` 条件，但是还没有活动信息。运行 `maa hot-update` 下载就可以。

平时运行任务会自动下载，但是用 `--dry-run` 预览时不会。

## 看不到任务的进度

进度默认会显示在终端中。如果没有看到，可能是以下原因：

- 使用了 `-q` 或 `--log-file`。
- 环境变量 `MAA_LOG` 设成了 `Warn` 或 `Error`。
- 使用了 `-d`。任务在后台执行，要用 `maa watch` 查看进度。

## 下载 MaaCore 或资源失败

一般是因为连不上 GitHub，可以使用代理或换一个下载来源，见[下载较慢](08-update.md#下载较慢)。

## 在 macOS 上使用 `~/.config/maa` 作为配置目录

在 macOS 上，配置目录默认是 `~/Library/Application Support/com.loong.maa/config`。如果想改用 `~/.config/maa`，有两种方法。

第一种方法是设置环境变量 `XDG_CONFIG_HOME`，maa-cli 会使用其中的 `maa` 目录：

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

第二种方法是创建符号链接，不用设置环境变量。如果默认的配置目录已经存在，先把它移动到 `~/.config/maa`：

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## 反馈问题

如果是识别错误，或者游戏更新后任务卡住，一般是 MaaCore 的问题，请到 [MAA 的仓库][maa-issues]反馈。其他问题请到 [maa-cli 的仓库][issues]反馈。

反馈时请附上以下内容，方便我们查找原因：

- `maa version` 的输出
- 你的 profile 和任务文件
- 加上 `-vv` 运行时的日志
- [MaaCore 的日志](05-commands.md#maacore-的日志)

这些内容中可能有你的账号名、上报 ID 和 Mirror酱 CDK，提交之前请先删掉。

[emulator-ports]: https://maa.plus/docs/zh-cn/manual/connection.html#模拟器端口相关文档
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
