# 定时运行和后台服务

- [定时运行](#定时运行)：每天在指定时间执行自定义任务，无需启动后台服务。
- [后台服务](#后台服务)：关闭提交任务的终端后继续执行，或让同一设备上的任务排队执行。

## 定时运行

以[快速开始](02-quickstart.md#自定义任务)中的 `daily` 为例。定时运行时，maa-cli 不会询问关卡，默认选择 1-7。先用 `--batch` 模拟无人值守时的输入方式，配合 `--dry-run` 预览任务：

```bash
maa run daily --batch --dry-run
```

检查通过后，添加计划，每天按本机时间在 04:30 和 16:30 各执行一次 `daily`：

```bash
maa schedule add daily --at 04:30 --at 16:30
```

要限定执行日期，在任务文件中设置[条件](06-tasks.md#条件)。计划和条件默认都按本机时间，设置了 `timezone: Game` 的条件按[游戏时间](06-tasks.md#时区)判断。

### 管理计划

| 命令 | 作用 |
| --- | --- |
| `maa schedule list` | 列出计划名、执行时间和命令 |
| `maa schedule add <任务> --at <时间>` | 添加计划或替换同名计划 |
| `maa schedule remove <名字>` | 按计划名删除计划 |

计划名默认为任务名，只能包含英文字母、数字、`-` 和 `_`。任务名含中文等不支持的字符时，须用 `--name` 指定计划名。

修改时间时，用同名计划替换原计划，重新列出所有时间和参数。在 macOS 上，替换或删除计划会停止该计划正在执行的任务。

### 为计划传递参数

`--` 后面的参数会传给 `maa run`。同一计划的所有执行时间共用一组参数。例如，早晚都用 `main` 这份 profile 执行 `daily`：

```bash
maa schedule add daily --at 07:00 --at 17:00 -- -p main
```

如果早晚要刷不同的关卡，用 `--name` 给同一个任务创建两个计划，分别用 [`-S`](06-tasks.md#提前回答) 指定关卡：

```bash
maa schedule add daily --name morning --at 07:00 -- -S stage=1-7
maa schedule add daily --name evening --at 17:00 -- -S stage=2-5
```

`morning` 和 `evening` 不会替换原来的 `daily` 计划。如果希望根据实际执行时间选择关卡，也可以在任务文件中使用 [`overrides`](06-tasks.md#根据条件修改参数)。

### 错过的计划

- 电脑睡眠：唤醒后补执行一次。
- 电脑关机：Linux 和 Windows 在下次登录后补执行，macOS 不补执行。

## 后台服务

在一个终端中启动服务：

```bash
maa daemon serve
```

保持该终端打开。在另一个终端中提交 `daily` 并查看进度：

```bash
maa run daily -d
maa watch
```

服务启动后，其他终端中的任务会自动交给服务执行。`-d` 决定提交任务的终端是否等待任务结束：

- 加 `-d`：提交成功后命令立即返回，关闭提交任务的终端不影响执行。用 `maa watch` 或 `maa ps` 确认执行结果。
- 不加 `-d`：命令等待任务结束，关闭提交任务的终端会取消任务。

在运行 `maa daemon serve` 的终端中按 `Ctrl+C` 会停止所有任务并退出服务。无需保留终端时，可将服务设为[登录时自动启动](#登录时自动启动)。

### 查看和取消任务

| 命令 | 作用 |
| --- | --- |
| `maa ps` | 列出执行中、排队中和最近结束的任务及其编号 |
| `maa watch [编号]` | 从当前进度开始跟踪任务，结束时输出任务总结 |
| `maa cancel [编号]...` | 取消一个或多个任务，不关闭游戏 |

只有一个未结束的任务时，可省略编号。在 `maa watch` 中按 `Ctrl+C` 只退出查看，不会取消任务。

### 任务排队和设备连接

同一设备上的多个 `maa run` 按提交顺序执行，不同设备互不影响。预定义任务、截图和点击依赖特定的游戏界面，不参与排队。设备正在执行其他任务时，这些命令会直接报错。

任务成功且游戏未关闭时，服务默认保留设备连接 5 分钟，供下一个任务复用。期间其他 MAA 程序无法使用该设备。启动或安装服务时，可用 `--idle-timeout` 设置保留时间（秒），设为 `0` 则不保留连接。

### 登录时自动启动

如果已手动启动 `maa daemon serve`，先停止它，再安装系统服务：

```bash
maa daemon install
```

安装后服务立即启动，以后每次登录时自动启动。

| 命令 | 作用 |
| --- | --- |
| `maa daemon install` | 安装并启动服务，支持 `--idle-timeout`；再次执行会覆盖原设置 |
| `maa daemon status` | 查看安装和运行状态 |
| `maa daemon start` | 启动服务 |
| `maa daemon stop` | 停止服务，下次登录时仍会自动启动 |
| `maa daemon restart` | 重启服务 |
| `maa daemon uninstall` | 停止并删除服务 |

在 Windows 上，停止或重启服务会立即终止正在执行的任务。

### 更新 maa-cli 之后

`maa self update` 更新成功后会提醒使用后台服务的用户手动重启服务。更新不会自动重启服务，也不会中断正在执行的任务。

下次连接时，如果 maa-cli 和后台服务的版本不同，但通信协议兼容，maa-cli 会发出警告并继续使用该服务。如果协议不兼容，命令会报错，不会改在本地执行任务。即使连接成功，旧版服务也可能因与新版 Worker 的协议不兼容而无法启动任务。

等执行中和排队中的任务全部结束后，重启服务即可使用新版 maa-cli。

- 系统服务：执行 `maa daemon restart`。
- 手动启动的服务：按 `Ctrl+C` 退出，再执行 `maa daemon serve`。

## 运行环境

定时任务和系统服务不会读取当前终端临时设置的环境变量。

- Linux 和 macOS：maa-cli 在添加计划或安装服务时保存以下环境变量。变量更改后，重新添加同名计划或重新安装服务。
- Windows：使用登录时的环境变量。

<details>
<summary>Linux 和 macOS 保存的环境变量</summary>

- `PATH` 和代理变量
- 以 `MAA_` 开头的变量
- `XDG_*_HOME`
- `ANDROID_HOME` 和 `ANDROID_*_HOME`

</details>

使用 Waydroid 时，须在图形桌面的终端中添加计划或安装服务，不能通过 SSH 配置。

在 Linux 上通过 SSH 配置的计划和服务可能在退出登录后停止。执行 `loginctl enable-linger` 可让它们在退出登录后继续运行。

## 查看日志

定时任务和后台服务的日志不输出到终端。Linux 使用 `journalctl` 查询；macOS 和 Windows 先用 `maa dir log` 查看日志目录，再打开对应文件。下表以计划 `daily` 为例。

| 日志 | Linux | macOS 和 Windows |
| --- | --- | --- |
| 计划 | `journalctl --user -u maa-schedule-daily` | `schedule-daily.log` |
| 后台服务 | `journalctl --user -u maa-daemon` | `daemon.log` |
