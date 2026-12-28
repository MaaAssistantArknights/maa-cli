# 快速开始

跟着这一页，你可以连接设备、启动游戏，并运行第一个任务。开始之前，先[安装 maa-cli 和 MaaCore](01-install.md)。

## 创建 profile

Profile 是一份配置文件，告诉 maa-cli 连接哪台设备、使用哪个游戏客户端，以及登录哪个账号。一般只需要一个。如果你有多台设备或者玩多个服，可以各创建一个。

不同设备的连接方式不一样。在下表中找到你的设备，运行对应的命令：

| 系统 | 设备 | 命令 |
| --- | --- | --- |
| Windows | MuMu 模拟器 | `maa init MuMu` |
| Windows | 雷电模拟器 | `maa init LDPlayer` |
| Windows | 腾讯应用宝 | `maa init Androws` |
| macOS | MuMu 模拟器 Pro | `maa init MuMuPro` |
| macOS | PlayCover | `maa init PlayCover` |
| Linux | Waydroid | `maa init Waydroid` |
| 所有系统 | Android Emulator 或 ModAVD | `maa init AVD` |
| 所有系统 | 真机和其他安卓模拟器 | `maa init Generic` |

命令会创建名为 `default` 的 profile，并显示文件的位置。文件里列出了这类设备的所有设置，每一项都有注释。以 `#` 开头的设置没有启用，使用的是默认值。

大多数设备用默认设置就可以。以下设备还要做些准备：

- [Android Emulator](04-devices.md#android-emulator)：填写虚拟设备的名字，maa-cli 才能自动启动模拟器。
- [PlayCover](04-devices.md#playcover)：在 PlayCover 中启用 MaaTools。
- [真机和其他安卓模拟器](04-devices.md#真机和其他安卓模拟器)：安装 `adb`，并开启设备的 ADB 调试。

### 选择游戏客户端

Profile 默认使用官服。如果你玩的是其他服，打开刚才创建的文件，修改 `client_type`。例如，B 服要改为：

```toml
client_type = "Bilibili"
```

其他服的写法见[客户端](03-profile.md#客户端)。

## 启动游戏

打开模拟器或者连接真机，确认已经装好游戏，并且手动登录过一次。然后运行：

```bash
maa startup
```

maa-cli 会连接设备、启动游戏并登录，直到进入主界面。命令成功结束，就说明 profile 没有问题，可以运行其他任务了。如果出错，见[无法连接设备](10-faq.md#无法连接设备)。

## 运行任务

### 预定义任务

预定义任务用一条命令就能执行。例如，以下命令会一直打 1-7，直到理智用完：

```bash
maa fight 1-7
```

作战使用代理指挥，所以只能选已经解锁代理指挥的关卡。其他预定义任务见[命令](05-commands.md#预定义任务)。

### 自定义任务

如果每天要做好几件事，可以把它们写在一个文件里，用一条命令依次执行。

先用 `maa dir config` 查看配置目录的位置，然后在其中的 `tasks` 目录里创建 `daily.yaml`，写入以下内容：

```yaml
version: 2
tasks:
  - type: Fight    # 理智作战
    params:
      stage: "1-7"
  - type: Mall     # 获取信用并在信用商店购物
    params:
      shopping: true
  - type: Award    # 领取任务奖励
```

运行之前可以先预览，看看会执行哪些任务。预览不会连接设备：

```bash
maa run daily --dry-run
```

没有问题的话，去掉 `--dry-run` 就会真正执行：

```bash
maa run daily
```

maa-cli 会启动游戏并登录，依次完成这三项任务，最后关闭游戏。

## 下一步

- [自定义任务](06-tasks.md)：按日期或活动选择关卡，或者依次登录多个账号。
- [定时运行](07-background.md#定时运行)：每天在固定的时间自动运行。
- [更新](08-update.md)：游戏更新后，获取新的资源。
