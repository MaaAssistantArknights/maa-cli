# 常见问题

## 无法连接设备

先确认设备已连接、游戏已启动。除 `maa startup` 外，预定义任务不会自动启动模拟器和游戏。如果用 `maa startup` 也无法连接，检查 profile 中 `[device]` 下的 `type` 是否与[实际设备](04-devices.md)一致。

接下来只需检查你使用的连接方式：

- **ADB**：运行 `adb devices`。设备应出现在列表中，状态为 `device`。如果通过网络连接但列表中没有这台设备，先运行 `adb connect <地址>`。如果指定了 `address`，请核对[模拟器端口][emulator-ports]。多开时每个实例的端口不同。
- **PlayCover**：在 PlayCover 中启用 MaaTools。检查 `address` 中的端口是否与游戏窗口标题栏显示的一致。

如果日志中出现 `UnsupportedResolution`，请把游戏画面的宽高比设为 16:9，分辨率不低于 1280 × 720。

仍然无法连接时，在原命令后加上 `-vv` 再运行一次，例如 `maa startup -vv`，并查看 [MaaCore 的日志](05-commands.md#maacore-的日志)。

## There is no profile `default`

没有指定 profile 时，maa-cli 会查找名为 `default` 的配置。第一次使用请先[创建 profile](02-quickstart.md#创建-profile)。

如果已经创建了其他名称的 profile，用 `-p` 指定名称。例如，使用 `profiles/phone.toml` 启动游戏：

```bash
maa startup -p phone
```

## uses config v1, but config v2 is required

`maa fight` 等预定义任务需要 v2 profile。maa-cli 会把没有版本号的配置文件当作 v1 读取。

- 如果沿用的是 0.7 的配置，请[迁移到 v2](09-migration.md#迁移-v1-配置)，不能只改版本号。
- 如果文件已经按 v2 格式编写，检查是否遗漏了版本号。TOML 文件应在第一个表头之前写明 `version = 2`。

## has no effect any more, please remove it

0.8 不再读取 `overlays/` 中的预定义任务参数。为了避免理智药用量上限等设置失效后任务仍继续执行，maa-cli 检测到对应的旧文件时会报错并停止。

先把需要保留的参数写进命令行或[自定义任务](06-tasks.md)，再移走报错中列出的文件。

## the activities of the game are unknown

任务用 `on_side_story` 判断活动是否开放，但本地还没有活动信息。正常运行任务时会自动下载，使用 `--dry-run` 预览时则不会。

先更新活动信息，再重新预览：

```bash
maa hot-update
```

## 看不到任务的进度

默认情况下，任务进度显示在终端里。根据启动任务时使用的选项，检查进度输出到了哪里：

| 启动时的设置 | 如何查看进度 |
| --- | --- |
| `-d` | 任务在后台执行。用 `maa watch` 查看；如果有多个任务，先用 `maa ps` 查编号，再运行 `maa watch <编号>` |
| `--log-file` | 查看指定的日志文件。未指定文件名时，用 `maa dir log` 查找[日志目录](05-commands.md#日志) |
| `-q` 或 `MAA_LOG` 设为 `Warn`、`Error` | 进度信息被过滤。下次运行时去掉 `-q`，或取消 `MAA_LOG` 设置 |

## 下载 MaaCore 或资源失败

如果日志显示无法连接 GitHub，可以[配置代理或更换下载源](08-update.md#下载较慢)，再重试原命令。

## 在 macOS 上使用 `~/.config/maa` 作为配置目录

macOS 的默认配置目录是 `~/Library/Application Support/com.loong.maa/config`。如果已有配置，先把原目录中的文件迁移到 `~/.config/maa`，再选择下面一种方式。

**只更改 maa-cli 的配置目录**，设置 `MAA_CONFIG_DIR`：

```bash
export MAA_CONFIG_DIR="$HOME/.config/maa"
```

**让遵循 XDG 约定的程序共用 `~/.config`**，设置 `XDG_CONFIG_HOME`。maa-cli 会在这个目录下查找 `maa` 子目录：

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

**不修改环境变量**，可以让默认目录指向 `~/.config/maa`。先用 `maa dir config` 确认当前使用的是默认路径。如果该路径已有目录，请先将它移走，避免在目录内创建同名链接。

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## 反馈问题

- 游戏画面识别错误、游戏更新后任务卡住等问题，请到 [MAA 仓库][maa-issues]反馈。
- 命令、配置、安装和更新等问题，请到 [maa-cli 仓库][issues]反馈。

请说明你执行了什么命令、预期结果和实际结果，并附上 `maa version` 的输出、相关的 profile 和任务文件，以及加上 `-vv` 后的日志。涉及游戏操作时，请同时附上 [MaaCore 的日志](05-commands.md#maacore-的日志)。

**发布前请删去配置和日志中的账号名、上报 ID 和 Mirror酱 CDK。**

[emulator-ports]: https://maa.plus/docs/zh-cn/manual/connection.html#模拟器端口相关文档
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
