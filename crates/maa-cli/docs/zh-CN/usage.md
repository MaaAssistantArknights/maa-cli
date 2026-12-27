# 使用

运行任务前，需要先[安装 MaaCore](install.md#安装-maacore)，并通过 `maa init` 创建 [profile](config.md#profile)。

## 预定义任务

| 命令 | 作用 |
| --- | --- |
| `maa startup` | 启动游戏并登录，直到进入主界面 |
| `maa closedown` | 关闭游戏 |
| `maa fight [关卡]` | 刷理智，例如 `maa fight 1-7`。省略关卡时刷当前或者上次的关卡 |
| `maa copilot <作业>...` | 抄作业，可以依次执行多份[作业](#作业) |
| `maa ssscopilot <作业>` | 按照作业执行保全派驻 |
| `maa paradoxcopilot <作业>...` | 按照作业执行悖论模拟 |
| `maa roguelike <主题>` | 集成战略，主题为 `Phantom`、`Mizuki`、`Sami`、`Sarkaz` 或者 `JieGarden` |
| `maa reclamation <主题>` | 生息演算，主题为 `Tales` |

每个任务的参数可以通过 `maa <任务> --help` 查看。例如，启动游戏，使用最多 3 个理智药刷 BB-7，然后关闭游戏：

```bash
maa startup && maa fight BB-7 -m 3 && maa closedown
```

客户端、账号和上报设置从 profile 中读取。只有 `maa startup` 会启动游戏和切换账号，其他命令直接操作当前的游戏。

### 作业

作业可以是[作业站](https://prts.plus)上的作业，也可以是本地文件：

| 写法 | 含义 |
| --- | --- |
| `prts://12345` | 编号为 12345 的作业 |
| `prts://s12345` | 编号为 12345 的作业集，不能用于 `maa ssscopilot` |
| `./12345.json` | 本地的作业文件 |

使用 `maa copilot` 时，开始的界面和编队方式由作业的数量决定：

- **一份作业**：从有“开始行动”按钮的编队界面开始。默认需要手动编队，运行前会列出作业使用的干员。加上 `--formation` 会清空当前的编队并自动编队。
- **多份作业或者作业集**：从这些关卡所在区域的地图界面开始，依次寻找关卡并自动编队，因此所有关卡需要在同一个区域。

`--raid` 指定是否执行突袭：

- `normal`：只打普通难度，这是默认值
- `raid`：只打突袭难度
- `both`：普通和突袭各打一次
- `auto`：使用每份作业声明的难度，没有声明时打普通难度

`maa ssscopilot` 需要先手动完成初始的准备，从有“开始部署”按钮的关卡详情界面开始。

## 自定义任务

自定义任务将多个任务写在一个文件中依次执行，编写方法参见[自定义任务](tasks.md)。使用 `maa run` 运行，任务名是不包括扩展名的文件名：

```bash
maa run daily              # 运行 tasks 目录中的 daily.yaml
maa run daily --dry-run    # 只预览，不执行
maa run daily -p mumu      # 使用名为 mumu 的 profile
maa run daily -S stage=1-7 # 提前回答 id 为 stage 的输入
```

### 预览

`--dry-run` 列出每个账号将要执行的任务和最终的参数，以及跳过某个任务的原因，不会连接设备。修改任务文件后，可以先用它检查结果：

```text
Account 1**4
- StartUp
- Fight: {"stage":"CE-6","client_type":"Official","server":"CN"}
  overrides[0] applies
- Mall: skipped, condition not met: time_from: "16:00:00"
Close the game
```

账号和上报使用的 ID 只显示首尾的字符。

### 定时运行

`maa schedule` 让系统每天按本地时间执行 `maa run <任务> --batch`。添加计划时不会立即执行任务。

| 命令 | 作用 |
| --- | --- |
| `maa schedule add daily --at 04:30 --at 16:30` | 每天 04:30 和 16:30 执行 `daily` |
| `maa schedule add daily --at 12:00 --name noon -- -p other` | 另加名为 `noon` 的计划，每天 12:00 用 `other` profile 执行 `daily` |
| `maa schedule list` | 列出计划名称、时间和命令 |
| `maa schedule remove noon` | 移除 `noon` |

计划默认与任务同名，重名时替换原计划。名称只能包含英文字母、数字、`-` 和 `_`，中文任务名请用 `--name` 指定计划名。`--` 后的参数传给 `maa run`。星期等条件写在任务文件中。

- 睡眠期间错过的任务在唤醒后补跑一次。关机期间错过的任务，Linux 和 Windows 会在下次登录后补跑，macOS 不会。
- 在 macOS 上，替换或移除计划会停止该计划正在执行的命令。
- 在 Linux 上，使用 Waydroid 时请在图形会话中添加计划。在图形会话外添加的计划默认在退出登录后停止，执行 `loginctl enable-linger` 可使其继续运行。
- 日志位于 `maa dir log` 目录中的 `schedule-<计划名>.log`，在 Linux 上用 `journalctl --user -u maa-schedule-<计划名>` 查看。

## 常用选项

以下选项可以用于预定义任务和 `maa run`：

| 选项 | 作用 |
| --- | --- |
| `-p <名字>` | 使用 `profiles` 目录中的其他 profile，默认为 `default` |
| `-a <地址>` | 使用其他设备地址，覆盖 profile 中的 `address` |
| `--dry-run` | 只预览将要执行的任务 |
| `--batch` | 不提示输入，全部使用默认值 |
| `--no-auto-reconnect` | 游戏掉线后不重新登录 |
| `--no-summary` | 不输出任务总结 |
| `-d`、`--detach` | 在后台执行，需要先启动[后台服务](#后台服务) |

## 停止任务

按下 `Ctrl+C` 会停止当前的任务并退出，游戏保持当前的状态。再按一次会立即退出，不等待任务停止。

任务失败、连接失败或者中途停止时，命令以非零状态退出，因此可以用 `&&` 连接多个命令。

## 截图和点击

| 命令 | 作用 |
| --- | --- |
| `maa screencap <file>` | 将 1280 × 720 的截图保存为 PNG 文件，`-` 表示标准输出 |
| `maa click <x> <y>` | 点击截图上的坐标 `(x, y)`，例如 `maa click 640 360` |

这两个命令需要 v2 的 profile（`-p <名字>`，默认为 `default`），不会启动或关闭设备和游戏。设备有未结束的任务或被其他程序占用时会报错。重新连接时可能重复点击一次。

## 后台服务

默认情况下，每个命令单独加载 MaaCore 并连接设备，结束后断开。启动后台服务后，其他命令的任务都由它执行：

- **共用连接**：任务成功后，如果没有关闭游戏，设备会保持连接 5 分钟，因此下一个命令不需要重新加载 MaaCore。在此期间，其他程序不能使用这台设备。`--idle-timeout <秒>` 可以修改这个时间，`0` 表示不保持连接。
- **依次执行**：同一台设备上的 `maa run` 按顺序排队，不同的设备互不影响。其他命令依赖当前的游戏画面，因此设备正在使用时会直接报错。
- **查看和取消**：在任何终端中都可以查看和取消任务。

| 命令 | 作用 |
| --- | --- |
| `maa daemon serve` | 在当前终端启动后台服务，按下 `Ctrl+C` 会停止所有任务并退出 |
| `maa ps` | 列出正在执行、排队和最近结束的任务 |
| `maa watch [编号]` | 显示任务的进度直到它结束，然后输出任务总结。按下 `Ctrl+C` 只会停止显示，不影响任务 |
| `maa cancel [编号]...` | 取消一个或者多个任务，但不关闭游戏 |

只有一个未结束的任务时，`maa watch` 和 `maa cancel` 可以省略编号。

默认情况下，命令会等待任务结束，关闭终端会取消任务。加上 `-d` 时，命令在提交任务后立即退出，任务在后台继续执行：

```bash
maa run daily -d
maa watch
```

此时命令的退出状态只表示任务是否提交成功。停止后台服务会取消后台的任务。

后台服务只支持 v2 的 profile。更新 maa-cli 后，下次执行任务或操作设备时，空闲的系统服务会自动重启。在终端中启动的后台服务需要手动重启。没有后台服务时，`maa run` 也会等待其他命令结束，但不保证先后顺序。

### 登录时启动

将后台服务安装为系统服务后，系统会在登录时自动启动它，不需要保留终端。

| 命令 | 作用 |
| --- | --- |
| `maa daemon install` | 安装并立即启动服务，同样支持 `--idle-timeout`。再次安装会替换之前的设置 |
| `maa daemon uninstall` | 停止并删除服务 |
| `maa daemon start` | 启动已安装的服务。后台服务已在运行时不做任何操作 |
| `maa daemon stop` | 停止服务，直到下次登录或执行 `maa daemon start` |
| `maa daemon restart` | 重启服务 |
| `maa daemon status` | 显示服务是否已经安装、后台服务是否正在运行 |

- 如果在终端中启动了后台服务，请先在该终端按 `Ctrl+C` 退出，再停止、重启或卸载系统服务。
- 在 Linux（systemd）和 macOS（launchd）上，服务使用安装时的 `PATH`、代理、maa-cli 和 Android SDK 的环境变量，修改后需要重新安装。在 Windows（任务计划程序）上，服务使用系统设置中的环境变量。
- 在 Linux 上，使用 Waydroid 时请在图形会话中安装服务。在图形会话外安装的服务默认在退出登录后停止，执行 `loginctl enable-linger` 可使其继续运行。
- 在 Windows 上，停止或者重启服务会立即结束正在执行的任务。
- 日志位于 `maa dir log` 目录中的 `daemon.log`，在 Linux 上用 `journalctl --user -u maa-daemon` 查看。

## 任务总结

运行结束后，maa-cli 会输出每个任务的开始时间、结束时间和结果，有多个账号时按账号分组：

```text
Summary
----------------------------------------
[Fight] 22:55:25 - 23:00:23 (4m 58s) Completed
Fight AP-5 4 times, drops:
1. 采购凭证 × 41, 龙门币 × 720
2. 采购凭证 × 42, 龙门币 × 720
total drops: 采购凭证 × 83, 龙门币 × 1440
----------------------------------------
[Recruit] 23:00:23 - 23:01:28 (1m 5s) Failed: Stuck at RecruitBegin
----------------------------------------
Screenshots of failed tasks: /home/alice/.local/state/maa/devices/127.0.0.1_5555/debug/interface
```

如果 MaaCore 报告了失败原因，`maa run` 和 `maa watch` 会在 `Failed` 后显示原因，并在总结末尾列出该设备的截图目录。

以下任务会输出详细的结果：

- 刷理智：关卡、次数、使用的理智药和掉落
- 基建：制造站和贸易站的产物，以及各个设施中的干员
- 公招：每次的标签、星级和是否招募
- 集成战略：探索和投资的次数

## 日志

默认只输出警告和错误。`-v` 会输出任务的进度，每多写一个 `v` 会更加详细，例如 `-vv`，`-q` 则相反。也可以通过环境变量 `MAA_LOG` 设置日志级别，可选值为 `Error`、`Warn`、`Info`、`Debug` 和 `Trace`。

日志默认输出到终端。`--log-file` 将日志写入日志目录中以当前时间命名的文件，`--log-file=<路径>` 写入指定的文件。日志目录可以通过 `maa dir log` 获取。

每行日志的开头默认包含时间和级别。将环境变量 `MAA_LOG_PREFIX` 设置为 `Never` 会去掉它们，设置为 `Auto` 则只在写入文件时保留。

### MaaCore 的日志

MaaCore 有自己的日志，其中记录了识别和点击的细节，任务的执行结果不符合预期时可以查看。每台设备的日志分别保存在日志目录旁边的 `devices/<设备>/debug/asst.log` 中，例如在 Linux 上：

```text
~/.local/state/maa/debug/                                  # maa dir log
~/.local/state/maa/devices/127.0.0.1_5555/debug/asst.log   # 地址为 127.0.0.1:5555 的设备
~/.local/state/maa/devices/waydroid/debug/asst.log         # Waydroid
```

## 更新

```bash
maa update      # 更新 MaaCore 和资源
maa hot-update  # 只更新资源和活动信息
maa self update # 更新 maa-cli 自身
```

- 活动信息会在每次运行任务时自动更新。资源也可以自动更新，参见 [`resource.auto_update`](cli-config.md#资源)。
- 更新不会影响正在运行的任务，更新失败时仍然可以使用已安装的版本。
- 不要直接修改 MaaCore 和资源的安装目录中的文件，这些文件会被多个版本共用。需要修改资源时，请使用[自定义资源](config.md#自定义资源)。
- 通过包管理器安装的 maa-cli 和 MaaCore，需要通过包管理器更新。
- `maa self update` 只会安装更新的版本。从预发行版切换回稳定版时，使用 `maa self update stable --force`。

## 其他命令

| 命令 | 作用 |
| --- | --- |
| `maa list` | 列出所有自定义任务 |
| `maa activity [客户端]` | 查看当前开放的活动和关卡，默认为官服 |
| `maa remainder <周期>` | 计算当天在[自定义周期](tasks.md#自定义周期)中的余数，默认使用游戏时间 |
| `maa dir <目录>` | 输出目录的路径，例如 `maa dir config` 输出配置目录 |
| `maa version` | 查看 maa-cli 和 MaaCore 的版本 |
| `maa init` | 创建 profile |
| `maa convert <输入> [输出]` | 在 TOML、YAML 和 JSON 之间转换配置文件的格式 |
| `maa import <文件或 URL>` | 将文件导入配置目录，文件的类型通过 `-t` 指定，默认为任务文件 |
| `maa migrate` | [迁移旧的配置](migration.md) |
| `maa cleanup` | 删除缓存、日志、调试文件和 0.7 留下的不再使用的文件，正在使用的设备除外。会先列出这些文件，直接按回车即确认删除 |

其他选项可以通过 `maa help <命令>` 查看。
