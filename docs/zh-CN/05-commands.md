# 命令

用 `maa --help` 查看所有命令，用 `maa <命令> --help` 查看完整参数，例如 `maa fight --help`。

## 预定义任务

只有 `maa startup` 会启动游戏并切换账号。运行其他预定义任务前，先执行 `maa startup` 或手动打开游戏。客户端、账号和上报参数只能在 [profile](03-profile.md#profile) 中设置，不能通过命令行指定。

例如，启动游戏，在 1-7 作战一次，最后关闭游戏：

```bash
maa startup && maa fight 1-7 --times 1 && maa closedown
```

`&&` 表示前一条命令成功后才执行下一条。不支持 `&&` 的终端可以逐条运行。

`maa fight` 省略关卡名时使用当前或上次选中的关卡。`--times` 限制作战次数，`-m` 限制理智药用量。例如 `-m 3` 表示最多使用 3 个理智药，不是作战 3 次。

| 命令 | 作用 |
| --- | --- |
| `maa startup` | 启动游戏并登录到主界面 |
| `maa closedown` | 关闭游戏 |
| `maa fight [关卡]` | 理智作战，例如 `maa fight 1-7` |
| `maa copilot <作业>...` | 按[作业](#作业)自动战斗，可一次执行多份 |
| `maa ssscopilot <作业>` | 按作业执行保全派驻 |
| `maa paradoxcopilot <作业>...` | 按作业执行悖论模拟 |
| `maa roguelike <主题>` | 集成战略，主题可选 `Phantom`、`Mizuki`、`Sami`、`Sarkaz` 或 `JieGarden` |
| `maa reclamation <主题>` | 生息演算，主题可选 `Tales` |

## 自定义任务

用 `maa list` 查看所有[自定义任务](06-tasks.md)。运行时只需指定文件名，不含扩展名。例如，运行 `tasks/daily.yaml`：

```bash
maa run daily
```

用 `maa run daily --dry-run` 预览每个账号的任务和参数，不会连接设备。[快速开始](02-quickstart.md#自定义任务)中的 `daily` 只有作战和领奖两项任务。如果还设置了条件和参数覆盖，预览会说明哪些设置生效、哪些任务被跳过。例如：

```text
Account 1234
- StartUp
- Fight: {"stage":"CE-6","client_type":"Official","server":"CN"}
  overrides[0] applies
- Mall: skipped, condition not met: time_from: "16:00:00"
Close the game
```

分享预览结果前，请删除其中的账号和上报 ID。

## 常用选项

以下选项适用于预定义任务和 `maa run`：

| 选项 | 作用 |
| --- | --- |
| `-p <名字>` | 指定 profile，默认 `default` |
| `--dry-run` | 只预览将要执行的任务 |
| `--batch` | 不交互询问。未[提前回答](06-tasks.md#提前回答)的输入使用默认值，没有默认值时报错 |
| `--no-auto-reconnect` | 游戏掉线后不重新登录 |
| `--user-resource` | 加载[自定义资源](03-profile.md#自定义资源) |
| `--no-summary` | 不输出任务总结 |
| `-d`、`--detach` | 在后台运行，需先启动[后台服务](07-background.md#后台服务) |

## 作业

作业指定了关卡所需的干员和作战步骤。可以使用[作业站](https://prts.plus)上的作业、作业集或本地文件：

| 写法 | 含义 |
| --- | --- |
| `prts://12345` | 编号为 12345 的作业 |
| `prts://s12345` | 编号为 12345 的作业集（`maa ssscopilot` 不支持） |
| `./12345.json` | 本地作业文件 |

### 自动战斗

运行 `maa copilot` 前，先根据场次打开对应的游戏界面。多场作战的关卡必须在同一区域。

| 作业 | 起始界面 | 编队方式 |
| --- | --- | --- |
| 单份作业或只含一个关卡的作业集（默认） | 有“开始行动”按钮的编队界面 | 默认手动，可加 `--formation` |
| 多份作业或展开为多场的作业集 | 关卡所在区域的地图 | 强制自动编队 |
| 作业集加 `--raid auto`，即使只有一个关卡 | 关卡所在区域的地图 | 强制自动编队 |
| 单份作业加 `--raid both` | 关卡所在区域的地图 | 默认手动，可加 `--formation` |

手动编队时，maa-cli 会列出所需干员，等待你完成编队。**自动编队会清空当前编队**，再按作业选择干员。

单场作战，使用自动编队：

```bash
maa copilot prts://12345 --formation
```

连续执行两份作业：

```bash
maa copilot prts://12345 prts://12346
```

### 突袭难度

用 `--raid` 指定难度。单场突袭开始前，先在游戏中切换到突袭难度。

| 选项 | 作用 |
| --- | --- |
| `--raid normal`（默认） | 只打普通难度 |
| `--raid raid` | 只打突袭难度 |
| `--raid both` | 普通和突袭各打一次 |
| `--raid auto` | 使用作业声明的难度，未声明时使用普通难度 |

### 保全派驻

运行 `maa ssscopilot` 前，先在游戏中完成战前准备，停在有“开始部署”按钮的关卡详情界面。

## 停止任务

按 `Ctrl+C` 停止任务并退出，游戏保留在当前界面。如果等待后仍未退出，再按一次 `Ctrl+C` 可强制退出。

任务失败或中途停止时，命令返回非零退出码。脚本可据此判断任务是否成功。

## 任务总结

任务结束后，maa-cli 会列出各项任务的起止时间和结果。多个账号的结果按账号分组。

```text
Summary
----------------------------------------
[Fight] 22:55:25 - 23:00:23 (4m 58s) Completed
Fight AP-5 2 times, drops:
1. 采购凭证 × 41, 龙门币 × 720
2. 采购凭证 × 42, 龙门币 × 720
total drops: 采购凭证 × 83, 龙门币 × 1440
```

以下任务还会列出详细统计：

- 理智作战：关卡、次数、理智药消耗和掉落
- 基建换班：制造站和贸易站的产物，以及各个设施里的干员
- 公开招募：每次的标签、星级和是否招募
- 集成战略：探索和投资次数

## 日志

默认情况下，终端显示任务进度、掉落等信息。日志写入标准错误，任务总结写入标准输出，可分别重定向。

| 选项 | 日志级别 | 输出内容 |
| --- | --- | --- |
| `-vv` | `Trace` | 全部日志，包括子任务和未识别的消息 |
| `-v` | `Debug` | 调试信息，例如分辨率和截图耗时 |
| 不加选项 | `Info` | 任务进度、警告和错误 |
| `-q` | `Warn` | 警告和错误 |
| `-qq` | `Error` | 错误 |
| `-qqq` | 关闭 | 不输出日志 |

环境变量 `MAA_LOG` 可更改默认日志级别，例如 `MAA_LOG=Warn`。`-v` 和 `-q` 在此基础上增减日志级别。

使用 `--log-file` 时，日志只写入文件，不在终端显示。默认文件以运行时间命名，保存在 `maa dir log` 显示的日志目录中。也可以指定文件，例如 `--log-file=run.log`。

<details>
<summary>日志前缀</summary>

每行日志默认以时间和级别开头。将环境变量 `MAA_LOG_PREFIX` 设为 `Never` 可去掉前缀，设为 `Auto` 则只在写入文件时保留前缀。

</details>

### MaaCore 的日志

排查识别或点击问题时，查看对应设备的 MaaCore 日志。每台设备单独记录，路径为日志目录同级的 `devices/<设备>/debug/asst.log`。

例如，在 Linux 上，地址为 `127.0.0.1:5555` 的设备日志位于：

```text
~/.local/state/maa/devices/127.0.0.1_5555/debug/asst.log
```

## 截图和点击

测试连接或编写脚本时，可以直接操作设备。这两个命令不会启动模拟器或游戏，设备正在执行任务时会报错。

| 命令 | 作用 |
| --- | --- |
| `maa screencap <文件>` | 把 1280 × 720 截图存为 PNG，文件名填 `-` 时输出到标准输出 |
| `maa click <x> <y>` | 点击截图上的像素（`0 ≤ x < 1280`，`0 ≤ y < 720`），例如 `maa click 640 360` |

如果连接已断开，`maa click` 会重连并重试，设备可能收到两次点击。

## 命令补全

通过包管理器安装的 maa-cli 通常自带补全。其他安装方式可在 shell 配置文件中启用动态补全，支持补全自定义任务名。以 Bash 为例：

```bash
source <(MAA_COMPLETE=bash maa)
```

`maa complete <shell>` 可为 `bash`、`zsh`、`fish`、`powershell` 和 `elvish` 生成静态补全脚本。静态脚本不支持补全自定义任务名。

## 其他命令

| 命令 | 作用 |
| --- | --- |
| `maa init <设备类型>` | [创建 profile](02-quickstart.md#创建-profile) |
| `maa device start`、`maa device stop` | [启动和停止模拟器](04-devices.md#启动和停止模拟器) |
| `maa schedule` | 管理[定时运行](07-background.md#定时运行) |
| `maa daemon`、`maa ps`、`maa watch`、`maa cancel` | 管理[后台服务](07-background.md#后台服务)和任务 |
| `maa install`、`maa update`、`maa hot-update`、`maa self update` | [安装](01-install.md)和[更新](08-update.md) |
| `maa activity [客户端]` | 查看当前开放的活动和关卡，默认官服 |
| `maa remainder <周期>` | 计算当天在[自定义周期](06-tasks.md#自定义周期)里的余数，可用 `--timezone` 指定时区或客户端 |
| `maa dir <目录>` | 打印目录路径，例如 `maa dir config` 看配置目录 |
| `maa version` | 查看 maa-cli 和 MaaCore 版本 |
| `maa convert <输入> [输出]` | 在 TOML、YAML 和 JSON 之间转换格式 |
| `maa import <文件或 URL>` | 导入文件到配置目录，默认为任务文件，其他类型用 `-t` 指定 |
| `maa migrate` | [迁移旧配置](09-migration.md) |
| `maa cleanup` | 清理缓存、日志、调试文件和 0.7 遗留文件；删除前列出文件，按回车确认删除 |
| `maa mangen --path <目录>` | 生成 man 手册 |
