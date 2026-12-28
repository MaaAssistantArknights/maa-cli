# 快速开始

先用 maa-cli 启动明日方舟，再试试刷 1-7。开始前，请[安装 maa-cli 和 MaaCore](01-install.md)，并在要使用的设备上安装游戏，手动登录一次。

## 创建 profile

maa-cli 把设备、游戏客户端和账号等设置保存在一份配置文件里，称为 *profile*。

在下表中找到你的设备，只运行对应的那条命令。命令会创建名为 `default` 的 profile，并显示文件路径。记下这个路径，稍后选择游戏客户端时可能会用到。

| 设备 | 创建命令 | 连接前的准备 |
| --- | --- | --- |
| Windows · [MuMu 模拟器](04-devices.md#mumu-模拟器) | `maa init MuMu` | 在模拟器设置中开启本地 ADB 调试 |
| Windows · [雷电模拟器](04-devices.md#雷电模拟器) | `maa init LDPlayer` | 在模拟器设置中开启本地 ADB 调试 |
| Windows · [腾讯应用宝](04-devices.md#mumu-模拟器-pro-和腾讯应用宝) | `maa init Androws` | 手动启动模拟器 |
| macOS · [MuMu 模拟器 Pro](04-devices.md#mumu-模拟器-pro-和腾讯应用宝) | `maa init MuMuPro` | 手动启动模拟器 |
| macOS · [PlayCover](04-devices.md#playcover) | `maa init PlayCover` | 在 PlayCover 中启用 MaaTools |
| Linux · [Waydroid](04-devices.md#waydroid) | `maa init Waydroid` | 安装 Waydroid，设置分辨率，另行安装 `adb` |
| [Android Emulator 或 ModAVD](04-devices.md#android-emulator) | `maa init AVD` | 在 profile 中填写虚拟设备名 `avd_name`，或手动启动模拟器 |
| [安卓真机和其他模拟器](04-devices.md#真机和其他安卓模拟器) | `maa init Generic` | 安装 `adb`，开启 ADB 调试，连接真机或启动模拟器 |

### 选择游戏客户端

如果你玩的是官服，可以直接[启动游戏](#启动游戏)。

玩其他服时，打开刚才创建的文件，在 `[device]` 之前设置 `client_type`。如果已有这一项，直接修改，注意去掉行首的 `#`。例如，B 服的设置是：

```toml
client_type = "Bilibili"
```

其他区服的取值见[客户端对照表](03-profile.md#客户端)。文件中其余以 `#` 开头的行都是注释，未指定的选项沿用默认值。

## 启动游戏

```bash
maa startup
```

maa-cli 会连接设备，启动游戏并登录。Windows 上的 MuMu 和雷电、Linux 上的 Waydroid，以及已指定 `avd_name` 的 Android Emulator 都可以由 maa-cli [自动启动](04-devices.md#启动和停止模拟器)。

看到游戏主界面后，等命令结束，保持游戏开启。如果连接失败，按[无法连接设备](10-faq.md#无法连接设备)中的步骤排查。

## 运行任务

### 预定义任务

先用代理指挥打一次 1-7。如果还没解锁这关的代理指挥，换成已解锁的关卡。

```bash
maa fight 1-7 --times 1
```

`--times 1` 限制作战次数。去掉它，MAA 会反复刷这关，直到理智用完。其他内置命令见[预定义任务](05-commands.md#预定义任务)。

### 自定义任务

如果想在作战后自动领取任务奖励，可以把两项任务写进同一个文件。先查看配置目录的位置：

```bash
maa dir config
```

在这个目录下创建 `tasks/daily.yaml`。如果还没有 `tasks` 目录，先创建它。

```yaml
version: 2
tasks:
  - type: Fight
    params:
      times: 1
    inputs:
      stage: { id: stage, default: "1-7" }
  - type: Award
```

文件名去掉扩展名就是任务名。先预览 `daily`，提示选择关卡时按回车使用默认值 `1-7`，也可以输入其他关卡名：

```bash
maa run daily --dry-run
```

预览不会连接设备，也不会保存这次输入。确认任务顺序后，任选一种方式运行：

- `maa run daily`：按提示输入关卡，或按回车使用默认值。
- `maa run daily -S stage=1-7`：直接在命令中[指定关卡](06-tasks.md#提前回答)，跳过输入提示。

两种方式都会启动游戏并登录，作战一次，领取任务奖励，最后关闭游戏。

## 下一步

- [自定义任务](06-tasks.md)：根据日期或活动选择关卡，或依次登录多个账号。
- [定时运行](07-background.md#定时运行)：让 `daily` 每天在指定时间自动执行。
- [更新](08-update.md)：游戏更新后，下载识别新关卡和新干员所需的资源。
