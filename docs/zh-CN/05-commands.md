# 命令

用 `maa --help` 可以查看所有命令，用 `maa <命令> --help` 可以查看某个命令的完整说明，例如 `maa fight --help`。

## 预定义任务

| 命令 | 作用 |
| --- | --- |
| `maa startup` | 启动游戏并登录，直到进入主界面 |
| `maa closedown` | 关闭游戏 |
| `maa fight [关卡]` | 理智作战，例如 `maa fight 1-7` |
| `maa copilot <作业>...` | 按照[作业](#作业)自动战斗，可以依次执行多份作业 |
| `maa ssscopilot <作业>` | 按照作业执行保全派驻 |
| `maa paradoxcopilot <作业>...` | 按照作业执行悖论模拟 |
| `maa roguelike <主题>` | 集成战略，主题为 `Phantom`、`Mizuki`、`Sami`、`Sarkaz` 或者 `JieGarden` |
| `maa reclamation <主题>` | 生息演算，主题为 `Tales` |

只有 `maa startup` 会启动游戏和切换账号。其他任务直接操作正在运行的游戏，所以要先运行 `maa startup`，或者自己打开游戏。

用 `&&` 可以连接多个命令，前一个成功后才会执行下一个。例如，启动游戏，打 1-7 并使用最多 3 个理智药，然后关闭游戏：

```bash
maa startup && maa fight 1-7 -m 3 && maa closedown
```

如果 `maa fight` 后面不写关卡，会打游戏中当前或上次选择的关卡。

游戏客户端、账号和上报要在 [profile](03-profile.md#profile) 中设置，不能写在命令行中。

### 作业

作业记录了一个关卡要用哪些干员、怎么操作。你可以使用[作业站](https://prts.plus)上的作业，也可以使用本地文件：

| 写法 | 含义 |
| --- | --- |
| `prts://12345` | 编号为 12345 的作业 |
| `prts://s12345` | 编号为 12345 的作业集，不能用于 `maa ssscopilot` |
| `./12345.json` | 本地的作业文件 |

### 自动战斗

运行 `maa copilot` 之前，要先在游戏中打开合适的界面。只打一场和连续打多场时，开始的界面不一样。

**只打一场**时，打开有“开始行动”按钮的编队界面。maa-cli 会列出作业要用的干员，等你编好队。如果加上 `--formation`，它会清空当前的编队，然后自动编队。

```bash
maa copilot prts://12345 --formation
```

**连续打多场**时，打开关卡所在区域的地图界面。maa-cli 会依次寻找关卡并自动编队，所以这些关卡要在同一个区域。

```bash
maa copilot prts://12345 prts://12346
```

作业集里只有一个关卡时，也算只打一场。但是如果加上 `--raid auto`，作业集总是从地图界面开始，并且自动编队。

### 突袭难度

`--raid` 指定作战的难度：

| 选项 | 作用 |
| --- | --- |
| `--raid normal`（默认） | 只完成普通难度 |
| `--raid raid` | 只完成突袭难度 |
| `--raid both` | 普通难度和突袭难度各完成一次 |
| `--raid auto` | 使用每份作业声明的难度，没有声明时使用普通难度 |

如果只打一场突袭，要先在游戏中切换到突袭难度。如果同一份作业要打两种难度，就算多场，从地图界面开始。

用 `--raid both` 打单份作业时，不会自动编队，要自己编队或者加上 `--formation`。

### 保全派驻

运行 `maa ssscopilot` 之前，要先在游戏中完成开始前的准备，然后停在有“开始部署”按钮的关卡详情界面。

## 自定义任务

`maa run` 执行[任务文件](06-tasks.md)中的任务，任务名就是文件名去掉扩展名：

```bash
maa run daily
```

加上 `--dry-run` 可以先预览，不会连接设备。你可以看到每个账号会执行哪些任务、使用什么参数，以及为什么跳过某个任务。

```text
Account 1234
- StartUp
- Fight: {"stage":"CE-6","client_type":"Official","server":"CN"}
  overrides[0] applies
- Mall: skipped, condition not met: time_from: "16:00:00"
Close the game
```

预览中有你的账号和上报 ID，发给别人之前记得删掉。

`maa list` 列出所有自定义任务。

## 常用选项

以下选项可以用于预定义任务和 `maa run`：

| 选项 | 作用 |
| --- | --- |
| `-p <名字>` | 使用指定的 profile，默认为 `default` |
| `--dry-run` | 只预览将要执行的任务 |
| `--batch` | 不提示输入，使用默认值。没有默认值时报错 |
| `--no-auto-reconnect` | 游戏掉线后不重新登录 |
| `--user-resource` | 加载[自定义资源](03-profile.md#自定义资源) |
| `--no-summary` | 不输出任务总结 |
| `-d`、`--detach` | 在后台执行，需要先启动[后台服务](07-background.md#后台服务) |

## 停止任务

按下 `Ctrl+C` 会停止任务并退出，游戏会停在当前的界面。如果等了一会还没有退出，再按一次就会立即退出。

任务失败或者被停止时，命令的退出状态不是零，脚本可以据此判断任务是否成功。

## 任务总结

运行结束后，maa-cli 会列出每个任务的开始时间、结束时间和结果。有多个账号时，会按账号分组。

```text
Summary
----------------------------------------
[Fight] 22:55:25 - 23:00:23 (4m 58s) Completed
Fight AP-5 2 times, drops:
1. 采购凭证 × 41, 龙门币 × 720
2. 采购凭证 × 42, 龙门币 × 720
total drops: 采购凭证 × 83, 龙门币 × 1440
```

以下任务还有详细的结果：

- 理智作战：关卡、次数、使用的理智药和掉落
- 基建换班：制造站和贸易站的产物，以及各个设施中的干员
- 公开招募：每次的标签、星级和是否招募
- 集成战略：探索和投资的次数

## 日志

运行任务时，终端中会显示进度，例如开始战斗和获得的掉落。用以下选项可以显示更多或更少的内容：

| 选项 | 日志级别 | 显示的内容 |
| --- | --- | --- |
| `-vv` | `Trace` | 所有内容，包括子任务和无法识别的消息 |
| `-v` | `Debug` | 调试信息，例如分辨率和截图耗时 |
| 不加选项 | `Info` | 任务进度、警告和错误 |
| `-q` | `Warn` | 警告和错误 |
| `-qq` | `Error` | 错误 |
| `-qqq` | 关闭 | 不输出日志 |

用环境变量 `MAA_LOG` 可以修改默认的级别，例如 `MAA_LOG=Warn`，`-v` 和 `-q` 会在它的基础上增减。

加上 `--log-file`，日志会保存到文件，不再显示在终端中。文件在日志目录中，以运行的时间命名，用 `maa dir log` 可以查看目录的位置。你也可以自己指定文件，例如 `--log-file=run.log`。

日志写入标准错误，任务总结写入标准输出，可以分别重定向。

<details>
<summary>日志的前缀</summary>

每行日志默认以时间和级别开头。环境变量 `MAA_LOG_PREFIX` 设置为 `Never` 时去掉这个前缀，设置为 `Auto` 时只在写入文件时保留。

</details>

### MaaCore 的日志

MaaCore 有自己的日志，记录了识别和点击的细节。如果任务的结果和你想的不一样，可以在这里找原因。

每台设备的日志是分开的，位于日志目录旁边的 `devices/<设备>/debug/asst.log`。例如，在 Linux 上，地址为 `127.0.0.1:5555` 的设备的日志是：

```text
~/.local/state/maa/devices/127.0.0.1_5555/debug/asst.log
```

## 截图和点击

以下命令直接操作设备，可以用来检查连接，也可以写进脚本：

| 命令 | 作用 |
| --- | --- |
| `maa screencap <文件>` | 将截图保存为 PNG 文件，大小为 1280 × 720。文件名为 `-` 时写入标准输出 |
| `maa click <x> <y>` | 点击截图上的坐标，例如 `maa click 640 360` |

这两个命令不会启动模拟器或游戏。如果设备正在执行任务，命令会报错。

如果连接已经断开，`maa click` 会重新连接再点一次，所以设备可能会收到两次点击。

## 命令补全

用包管理器安装的 maa-cli 一般已经带有补全脚本。如果是用其他方式安装的，在 shell 的配置文件中加入以下命令。以 Bash 为例：

```bash
source <(MAA_COMPLETE=bash maa)
```

这种方式还可以补全自定义任务的名字。你也可以用 `maa complete <shell>` 生成静态脚本，支持 `bash`、`zsh`、`fish`、`powershell` 和 `elvish`，但是它不能补全任务名。

## 其他命令

| 命令 | 作用 |
| --- | --- |
| `maa init <设备类型>` | [创建 profile](02-quickstart.md#创建-profile) |
| `maa device start`、`maa device stop` | [启动和停止模拟器](04-devices.md#启动和停止模拟器) |
| `maa schedule` | 设置[定时运行](07-background.md#定时运行) |
| `maa daemon`、`maa ps`、`maa watch`、`maa cancel` | 管理[后台服务](07-background.md#后台服务)和其中的任务 |
| `maa install`、`maa update`、`maa hot-update`、`maa self update` | [安装](01-install.md)和[更新](08-update.md) |
| `maa activity [客户端]` | 查看当前开放的活动和关卡，默认为官服 |
| `maa remainder <周期>` | 计算当天在[自定义周期](06-tasks.md#自定义周期)中的余数 |
| `maa dir <目录>` | 输出目录的路径，例如 `maa dir config` 输出配置目录 |
| `maa version` | 查看 maa-cli 和 MaaCore 的版本 |
| `maa convert <输入> [输出]` | 在 TOML、YAML 和 JSON 之间转换配置文件 |
| `maa import <文件或 URL>` | 将文件导入配置目录，默认导入为任务文件，其他类型通过 `-t` 指定 |
| `maa migrate` | [迁移旧配置](09-migration.md) |
| `maa cleanup` | 删除缓存、日志、调试文件，以及 0.7 留下的不再使用的文件。删除之前会列出这些文件并要求确认，直接按回车即确认删除 |
| `maa mangen --path <目录>` | 生成 man 手册 |
