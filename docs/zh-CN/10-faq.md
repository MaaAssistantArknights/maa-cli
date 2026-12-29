# 常见问题

## 无法连接设备

先核对当前使用的 profile。未指定 `-p` 时，maa-cli 使用 `default`。其中的 `device.type` 应与[设备类型](04-devices.md)一致。

区分设备连接失败和游戏未启动这两种情况。除 `maa startup` 外，预定义任务都要求游戏已经运行。例如，执行 `maa fight` 前应先进入游戏主界面。排查连接问题时，可运行 `maa startup -vv` 查看启动和连接过程。

| 现象 | 检查方法 |
| --- | --- |
| `adb devices` 中没有目标设备 | 检查真机或模拟器是否开启 ADB 调试。通过网络连接时，执行 `adb connect <地址>` 后重新查看列表 |
| 设备状态为 `unauthorized` | 在设备上确认 ADB 调试授权，直到 `adb devices` 中的状态变为 `device` |
| 连接到了其他模拟器实例 | 核对 MuMu 或雷电模拟器的实例编号 `index`。手动配置了 `address` 时，核对该实例的 [ADB 端口][emulator-ports] |
| 无法连接 PlayCover | 在 PlayCover 中启用 MaaTools，核对 `address` 的端口与游戏窗口标题栏显示的端口是否一致 |
| 日志中出现 `UnsupportedResolution` | 将游戏画面的宽高比设为 16:9，分辨率不低于 1280 × 720 |

如果已连接设备，但 MAA 无法识别画面或点击位置有误，请查看对应设备的 [MaaCore 日志](05-commands.md#maacore-的日志)。

## There is no profile `default`

未指定 `-p` 时，maa-cli 会在配置目录的 `profiles/` 下查找名为 `default` 的文件。通过 `maa dir config` 确认实际使用的配置目录。

首次使用时需要[创建 profile](02-quickstart.md#创建-profile)。如果已有其他名称的 profile，可以直接通过 `-p` 指定文件名，无需改名或复制文件。例如，`profiles/mumu.toml` 对应的启动命令为 `maa startup -p mumu`。

如果同一条命令在终端中能运行，在定时任务中却找不到配置，请检查添加计划时的[运行环境](07-background.md#运行环境)。

## uses config v1, but config v2 is required

`maa fight` 等预定义命令需要 v2 profile，`maa run` 要求 profile 和任务文件的版本一致。没有版本号的文件会按 v1 读取。

- 从 0.7 沿用的配置需要[按字段迁移到 v2](09-migration.md#迁移-v1-配置)，仅修改版本号无法转换配置。
- 已按 v2 格式编写的文件应在顶层声明版本。TOML 的 `version = 2` 要写在第一个表头之前，YAML 的 `version: 2` 与 `tasks` 同级。

## has no effect any more, please remove it

0.8 不再读取 `overlays/` 中的预定义任务参数。为防止理智药用量上限等设置失效后仍继续作战，maa-cli 在发现对应的旧文件时会停止运行。

先将仍需保留的参数改为命令行选项或写入[自定义任务](06-tasks.md)，再把报错中列出的文件移出 `overlays/`。

## the activities of the game are unknown

任务包含 `on_side_story` 条件，但本地没有可用的[活动信息](08-update.md#活动信息)。正常运行任务时，maa-cli 会自动检查活动信息。使用 `--dry-run` 预览时只读取本地文件。

执行 `maa hot-update` 下载活动信息后，重新运行原命令。若下载失败，请先[检查下载来源](#下载-maacore-或资源失败)。

## 看不到任务的进度

默认情况下，maa-cli 在终端显示任务进度。若只看到任务编号、警告或最终的任务总结，请检查启动选项和日志设置。

| 启动时的设置 | 进度查看方式 |
| --- | --- |
| `-d` | 命令在提交成功后退出。通过 `maa ps` 查询任务编号，再执行 `maa watch <编号>`。只有一个未结束的任务时可省略编号 |
| `--log-file` | 进度写入指定的日志文件。省略文件名时，日志保存在 `maa dir log` 显示的[日志目录](05-commands.md#日志)中 |
| `-q` 或环境变量 `MAA_LOG` 设为 `Warn`、`Error` | 进度信息被过滤。下次运行时去掉 `-q` 或取消相应的环境变量设置 |

## 下载 MaaCore 或资源失败

安装和更新包含多个下载步骤。根据报错中的组件和地址选择对应的设置，避免只更换安装包镜像后，版本查询或资源下载仍然失败。

| 失败的步骤 | 检查位置 |
| --- | --- |
| 查询 MaaCore 或 maa-cli 的版本 | `cli.toml` 中对应的 [`core.api_url`](08-update.md#maacore) 或 [`cli.api_url`](08-update.md#maa-cli) |
| 从 GitHub Releases 下载安装包 | [下载代理](08-update.md#下载较慢) |
| 拉取 MaaResource 仓库 | [Git 仓库地址、分支和 SSH 密钥](08-update.md#git) |
| 从 Mirror酱 下载资源 | [CDK 的来源](08-update.md#mirror酱)和下载额度 |
| 下载活动信息或紧急修复文件 | [`hot_update.api_url`](08-update.md#活动信息) |

## 在 macOS 上使用 `~/.config/maa` 作为配置目录

macOS 上的默认配置目录是 `~/Library/Application Support/com.loong.maa/config`。可通过 `maa dir config` 查看当前路径。更改路径不会自动迁移文件，已有配置需先复制到 `~/.config/maa`。

| 适用范围 | 设置 |
| --- | --- |
| 仅更改 maa-cli 的配置目录 | `export MAA_CONFIG_DIR="$HOME/.config/maa"` |
| 同时更改遵循 XDG 约定的程序的配置根目录 | `export XDG_CONFIG_HOME="$HOME/.config"`，maa-cli 自动查找其中的 `maa` 子目录 |

两项同时设置时，`MAA_CONFIG_DIR` 优先。要让新开的终端沿用该设置，可将对应的 `export` 命令写入 shell 启动文件。

不依赖环境变量时，也可在默认位置创建符号链接。先确认 `maa dir config` 显示的是默认路径，并将该位置已有的配置目录移走。以下命令会在目标路径已有文件、目录或链接时跳过创建，避免把链接建在已有目录内。

```bash
config="$(maa dir config)"
if [ ! -e "$config" ] && [ ! -L "$config" ]; then
    mkdir -p "$HOME/.config/maa" "$(dirname "$config")"
    ln -s "$HOME/.config/maa" "$config"
fi
```

## 反馈问题

游戏画面识别错误、游戏更新后任务卡住等问题请在 [MAA 仓库][maa-issues]反馈。命令、配置、安装和更新相关问题请在 [maa-cli 仓库][issues]反馈。

请附上复现问题的命令、预期结果、实际结果、`maa version` 输出和相关的 profile、任务文件。诊断日志可在原命令中加上 `-vv` 获取。涉及游戏操作时，请同时附上 [MaaCore 日志](05-commands.md#maacore-的日志)。

发布前请移除配置、日志和预览结果中的账号、上报 ID、Mirror酱 CDK 等个人信息和凭据。

[emulator-ports]: https://maa.plus/docs/zh-cn/manual/connection.html#模拟器端口相关文档
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
