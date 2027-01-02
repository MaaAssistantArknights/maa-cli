# 命令

maa-cli 提供两种运行任务的方式。预定义命令直接执行一项操作，例如在游戏内刷指定关卡。自定义任务将作战、基建换班、领取奖励等操作编排在任务文件中，由 `maa run` 统一执行。

本页说明 v2 配置下的命令行为。沿用 0.7 配置时，参见[从 0.7 升级](09-migration.md)。`maa --help` 列出当前版本提供的命令，`maa <命令> --help` 列出该命令的完整参数。

## 预定义任务

预定义任务使用 [profile](03-profile.md#profile) 中的设备、游戏客户端和上报设置。只有 `maa startup` 会启动游戏并按 profile 的设置登录账号。其他命令直接操作当前运行的游戏，不会切换账号。

| 命令 | 作用 |
| --- | --- |
| `maa startup` | 启动游戏并登录到主界面 |
| `maa closedown` | 关闭游戏，保留模拟器 |
| `maa fight [关卡]` | 使用代理指挥作战 |
| `maa copilot <作业>...` | 按[作业](#作业)自动战斗 |
| `maa ssscopilot <作业>` | 执行保全派驻作业 |
| `maa paradoxcopilot <作业>...` | 执行悖论模拟作业 |
| `maa roguelike <主题>` | 探索集成战略，主题为 `Phantom`、`Mizuki`、`Sami`、`Sarkaz`、`JieGarden` 或 `BlackFlow`。黑流树海（`BlackFlow`）仅支持刷分（默认）和刷源石锭（`--mode 1`） |
| `maa reclamation <主题>` | 执行生息演算，目前支持 `Tales` |

### 理智作战

`maa fight` 省略关卡名时，使用当前或上次选中的关卡。默认不限作战次数，理智不足时停止。常用的限制有三种。

| 选项 | 含义 |
| --- | --- |
| `--times 3` | 最多作战 3 次 |
| `-m 1` 或 `--medicine 1` | 最多使用 1 个理智药，默认不使用 |
| `-D 30012=10` | 累计获得 10 个固源岩后停止。重复指定 `-D` 时，任一材料达到目标即可停止 |

例如，以下命令依次启动游戏、在 1-7 作战一次并关闭游戏。支持 `&&` 的终端只在上一条命令成功后执行下一条，其他终端可分开运行。

```bash
maa startup && maa fight 1-7 --times 1 && maa closedown
```

## 自定义任务

`maa list` 列出配置目录下的[自定义任务](06-tasks.md)。`maa run <任务名>` 按文件中的顺序执行各项任务，任务名为文件名去掉扩展名的部分。例如，`maa run daily` 对应 `tasks/daily.yaml`。

任务文件中的[输入参数](06-tasks.md#运行时输入参数)可以在运行时交互填写，也可以通过 `-S <id>=<值>`（`--set`）提前指定。以[快速开始](02-quickstart.md#自定义任务)中的作战和领奖任务为例，`stage` 是关卡输入项的 ID。以下命令指定关卡为 1-7，执行前无需再输入关卡名。

```bash
maa run daily -S stage=1-7
```

### 执行计划

`--dry-run` 根据当前条件和输入生成执行计划，不连接设备。计划按账号列出各项任务及其最终参数，并标明生效的条件覆盖、输入来源和跳过任务的原因。

例如，`maa run daily --dry-run --batch` 使用任务文件中指定的默认答案。上述任务在通过 ADB 连接的官服客户端上使用当前账号时，预览结果如下。

```text
Account (current)
- StartUp
- Fight: {"stage":"1-7","times":1,"client_type":"Official","server":"CN"}
  stage comes from its input
- Award: {}
Close the game
```

预览结果可能包含账号和上报 ID，分享前请删除这些信息。

## 常用选项

下列选项适用于预定义任务和 `maa run`。

| 选项 | 作用 |
| --- | --- |
| `-p <名称>`、`--profile <名称>` | 选择 profile，默认为 `default` |
| `--dry-run` | 预览执行计划 |
| `--batch` | 关闭交互，未提前指定答案的输入项使用默认值，没有默认值时报错 |
| `--no-auto-reconnect` | 本次运行中，游戏掉线后不再自动登录 |
| `--user-resource` | 加载[自定义资源](03-profile.md#自定义资源) |
| `--no-summary` | 不输出任务总结 |
| `-d`、`--detach` | 向[后台服务](07-background.md#后台服务)提交任务后立即退出，与 `--dry-run` 互斥 |

## 作业

作业记录关卡所需的干员和作战步骤。`maa copilot`、`maa ssscopilot` 和 `maa paradoxcopilot` 接受[作业站](https://prts.plus)上的作业编号或本地 JSON 文件。

| 作业来源 | 写法 |
| --- | --- |
| 单份作业 | `prts://12345`，其中 `12345` 为作业编号 |
| 作业集 | `prts://s12345`，其中 `12345` 为作业集编号。保全派驻只接受单份作业 |
| 本地文件 | 文件的绝对路径，或相对于作业缓存目录的路径 |

作业缓存目录为 `maa dir cache` 输出目录下的 `copilot/`。预定义命令中的 `./12345.json` 也从该目录查找。自定义任务中 `filename` 的路径规则见[任务参数](06-tasks.md#任务参数)。

### 自动战斗

`maa copilot` 的起始界面取决于实际执行的场次。单场作战从有“开始行动”按钮的编队界面开始。连续作战从关卡所在区域的地图开始，所有关卡必须在同一区域。

| 作业和难度 | 起始界面 | 编队方式 |
| --- | --- | --- |
| 单份作业，执行一场 | 编队界面 | 默认手动 |
| 只含一份作业的作业集，指定 `normal` 或 `raid` | 编队界面 | 默认手动 |
| 多份作业，或包含多份作业的作业集 | 区域地图 | 自动 |
| 单份作业或只含一份作业的作业集，指定 `--raid both` | 区域地图 | 默认手动 |
| 指定 `--raid auto`，且使用作业集或单份作业包含两种难度 | 区域地图 | 自动 |

手动编队时，maa-cli 会列出所需干员，等待编队完成后再继续。指定 `--formation` 可启用自动编队。**自动编队会清空所选编队**，再按作业选择干员。`--formation-index` 取 `1` 至 `4` 指定编队，省略或填 `0` 时使用当前编队。

例如，以下两条命令分别执行一份作业并自动编队，以及连续执行两份作业。实际使用时请替换为对应的作业编号。

```bash
maa copilot prts://12345 --formation
maa copilot prts://12345 prts://12346
```

### 突袭难度

`maa copilot` 默认执行普通难度。单场突袭需提前在游戏中切换到突袭难度。

| 选项 | 执行难度 |
| --- | --- |
| `--raid normal` | 仅普通 |
| `--raid raid` | 仅突袭 |
| `--raid both` | 先普通，后突袭 |
| `--raid auto` | 按每份作业声明的难度执行，未声明时使用普通难度 |

### 保全派驻

`maa ssscopilot` 要求预先完成战前准备。开始执行时，游戏应停留在有“开始部署”按钮的关卡详情界面。

## 停止任务

前台运行时，按 `Ctrl+C` 会请求停止当前任务并等待任务结束，游戏保持开启。再次按 `Ctrl+C` 可强制退出当前命令。

后台任务通过 `maa cancel <编号>` 取消。查看进度时，`Ctrl+C` 只退出 `maa watch`，不影响任务执行。详见[后台服务](07-background.md#后台服务)。

前台任务失败或中途停止时，命令返回非零退出码。使用 `-d` 时，退出码只反映任务是否提交成功，最终结果可通过 `maa watch` 查看。

## 任务总结

任务结束后，maa-cli 按账号列出各项任务的起止时间、耗时和执行结果。理智作战还会统计关卡、次数、理智药消耗和掉落。例如，以下记录表示在 AP-5 作战两次，共获得 83 张采购凭证。

```text
Summary
----------------------------------------
[Fight] 22:55:25 - 23:00:23 (4m 58s) Completed
Fight AP-5 2 times, drops:
1. 采购凭证 × 41, 龙门币 × 720
2. 采购凭证 × 42, 龙门币 × 720
total drops: 采购凭证 × 83, 龙门币 × 1440
```

基建换班会列出制造站和贸易站的产物及各设施的干员，公开招募会列出标签、星级和招募结果，集成战略会统计探索和投资次数。

干员识别默认只显示已识别的干员数量。加上 `-v` 后，运行结束时会在日志中输出完整图鉴和已识别干员的养成信息。后台任务结束后，也可以用 `maa watch 3 -v` 查看编号为 `3` 的运行结果。识别未完成时，不能据此判断哪些干员尚未获得。

## 日志

默认情况下，任务总结写入标准输出，日志写入标准错误。两者可分别重定向。日志包括执行进度、掉落信息及诊断信息。

### 日志级别

`MAA_LOG` 设置默认日志级别，`-v` 和 `-q` 分别提高和降低输出的详细程度。未设置 `MAA_LOG` 时，各选项对应的级别如下。

| 选项 | 日志级别 | 输出内容 |
| --- | --- | --- |
| `-vv` | `Trace` | 全部日志，包括子任务和未识别的消息 |
| `-v` | `Debug` | 调试信息，例如分辨率和截图耗时 |
| 无 | `Info` | 任务进度、警告和错误 |
| `-q` | `Warn` | 警告和错误 |
| `-qq` | `Error` | 错误 |
| `-qqq` | 关闭 | 不输出日志 |

### 日志文件

`--log-file` 将日志写入文件，终端不再显示日志。默认文件以运行时间命名，保存在 `maa dir log` 输出的目录中。也可通过 `--log-file=run.log` 指定文件。

每行日志默认带有时间和级别前缀。环境变量 `MAA_LOG_PREFIX` 可设为 `Always`（默认）、`Never`（不显示前缀）或 `Auto`（仅写入文件时显示前缀）。

### MaaCore 的日志

MaaCore 为每台设备单独记录日志，包含画面识别和设备操作的详细信息。日志位于 `maa dir log` 输出目录的上一级目录下，路径为 `devices/<设备>/debug/asst.log`。

例如，Linux 上地址为 `127.0.0.1:5555` 的设备默认使用以下路径。

```text
~/.local/state/maa/devices/127.0.0.1_5555/debug/asst.log
```

## 截图和点击

`maa screencap` 和 `maa click` 直接操作 v2 profile 指定的设备。两个命令都接受 `-p <名称>`，不会启动模拟器或游戏。设备正在执行任务时，命令直接报错，不参与排队。

| 命令 | 作用 |
| --- | --- |
| `maa screencap <文件>` | 将 1280 × 720 的画面保存为 PNG。文件名为 `-` 时，向标准输出写入 PNG 数据 |
| `maa click <x> <y>` | 点击截图中指定的像素，横坐标范围为 0 至 1279，纵坐标范围为 0 至 719 |

点击坐标以截图为准，例如 `maa click 640 360` 点击画面中心。连接中断时，`maa click` 会尝试重连并重试一次，设备可能收到两次点击。

## 命令补全

包管理器通常会安装命令补全脚本。动态补全还支持自定义任务名，例如在 Bash 配置文件中加入以下命令。

```bash
source <(MAA_COMPLETE=bash maa)
```

`maa complete <shell>` 为 `bash`、`zsh`、`fish`、`powershell` 或 `elvish` 生成静态补全脚本。静态脚本不支持补全自定义任务名。

## 其他命令

### 配置文件

| 命令 | 作用 |
| --- | --- |
| `maa init <设备类型>` | [创建 profile](02-quickstart.md#创建-profile) |
| `maa convert <输入> [输出]` | 在 TOML、YAML 和 JSON 之间转换文件格式，保留原有字段和配置版本 |
| `maa import <文件或 URL>` | 将配置导入配置目录。默认为任务文件，其他类型用 `-t` 指定 |
| `maa migrate wpf <输入> [输出]` | 将 [WPF GUI 的任务](09-migration.md#迁移-wpf-gui-的任务)转换为 v2 任务文件 |

### 设备和调度

| 命令 | 作用 |
| --- | --- |
| `maa device start`、`maa device stop` | [启动和停止模拟器](04-devices.md#启动和停止模拟器) |
| `maa schedule` | 管理[定时任务](07-background.md#定时运行) |
| `maa daemon` | 管理[后台服务](07-background.md#后台服务) |
| `maa ps`、`maa watch`、`maa cancel` | 查看任务队列、跟踪进度和取消任务 |

### 查询与维护

| 命令 | 作用 |
| --- | --- |
| `maa activity [客户端]` | 查看当前开放的活动和关卡，默认官服 |
| `maa remainder <周期>` | 计算当天在[自定义周期](06-tasks.md#自定义周期)中的余数，`--timezone` 可指定时区或客户端 |
| `maa dir <目录>` | 输出目录路径，例如 `maa dir config` 输出配置目录 |
| `maa version` | 查看 maa-cli 和 MaaCore 版本 |
| `maa install` | [安装 MaaCore 和资源](01-install.md#安装-maacore) |
| `maa update` | [更新 MaaCore 和资源](08-update.md) |
| `maa hot-update` | 更新资源和活动数据，保留当前 MaaCore 版本 |
| `maa self update` | 更新命令行工具 maa-cli |
| `maa cleanup` | 列出要清理的缓存、日志、调试文件和 0.7 遗留文件，按回车确认。跳过正在使用的下载文件，保留 MaaResource 仓库。若已安装 Git，则尝试运行 `git gc --auto` |
| `maa mangen --path <目录>` | 生成 man 手册 |
