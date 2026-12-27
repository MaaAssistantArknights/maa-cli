# 常见问题

## 无法连接设备

1. 确认模拟器和游戏已经启动。除 `maa startup` 外的预定义任务不会启动游戏。
2. 使用 ADB 连接时，运行 `adb devices` 确认能看到设备，并且状态为 `device`。没有看到设备时，先运行 `adb connect <地址>`。[模拟器的端口][emulator-ports]可能与 profile 中的 `address` 不同，多开时每个模拟器的端口也不同。
3. 使用 PlayCover 时，确认已经启用 MaaTools，并且 `address` 中的端口与游戏窗口标题栏中的相同。如果游戏窗口超出屏幕，PlayTools 可能无法提供画面。请调高 macOS 的分辨率，或者在 PlayCover 中调低游戏的分辨率。
4. 将分辨率设置为 16:9，并且不低于 1280x720。日志中出现 `UnsupportedResolution` 说明分辨率不受支持。
5. 使用 `-vv` 再次运行，或者查看 [MaaCore 的日志](usage.md#maacore-的日志)。

## There is no profile `default`

还没有创建 profile。运行 `maa init`，按照提示选择游戏客户端和设备类型。已经创建了其他名字的 profile 时，用 `-p <名字>` 选择它。

## uses config v1, but config v2 is required

Profile 使用旧的 v1 格式，`maa fight` 等预定义任务只支持 v2。请参考[迁移 v1 配置](migration.md#迁移-v1-配置)。

## has no effect any more, please remove it

0.8 不再读取 `overlays/` 中的文件。为了避免其中的限制悄悄失效，例如理智药的数量，对应的预定义任务会报错。请将需要的参数写在命令行或者[自定义任务](tasks.md)中，然后删除这个文件。

## the activities of the game are unknown

使用 `on_side_story` 条件时需要活动信息，运行 `maa hot-update` 下载。它通常在运行任务时自动更新，但是 `--dry-run` 不会更新。

## 看不到任务的进度

默认只输出警告和错误，加上 `-v` 输出进度，参见[日志](usage.md#日志)。

## 任务失败

`Stuck at …` 列出 MaaCore 在失败前等待的步骤。请在总结末尾的目录中查看对应时间的截图，结合 [MaaCore 的日志](usage.md#maacore-的日志) `asst.log` 排查识别和点击问题。

## 下载 MaaCore 或者资源失败

参见[下载较慢](cli-config.md#下载较慢)。

## 在 macOS 上使用 `~/.config/maa` 作为配置目录

maa-cli 在 macOS 上默认使用 `~/Library/Application Support/com.loong.maa/config`。设置环境变量 `XDG_CONFIG_HOME` 后，会使用其中的 `maa` 目录：

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

也可以创建符号链接，这时不需要设置环境变量。如果默认的配置目录已经存在，请先将它移动到 `~/.config/maa`：

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## 如何反馈问题

请在 [GitHub][issues] 上提交 issue，并附上 `maa version` 的输出、使用的配置文件、加上 `-vv` 运行时的日志，以及 [MaaCore 的日志](usage.md#maacore-的日志)。

提交前，请删除其中的个人信息。配置文件中可能有账号、上报使用的 ID 和 Mirror酱 的 CDK，MaaCore 的日志中也会记录账号和上报使用的 ID。

识别错误或者游戏更新后任务卡住等问题，通常来自 MaaCore，请在 [MAA 的仓库][maa-issues]中反馈。

[emulator-ports]: https://maa.plus/docs/zh-cn/manual/connection.html#模拟器端口相关文档
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
