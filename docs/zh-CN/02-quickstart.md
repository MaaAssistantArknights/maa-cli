# 快速开始

本节从一次 1-7 作战开始，先通过命令行启动游戏并作战，再将作战和领取奖励组合成一份日常任务。

开始前，请[安装 maa-cli 和 MaaCore](01-install.md)，并在设备上手动登录一次明日方舟。如果 1-7 尚未解锁代理指挥，请将示例中的关卡换成已解锁代理指挥的关卡。

## 创建 profile

maa-cli 将设备、游戏客户端和账号等设置保存在配置文件中，称为 *profile*。按设备类型选择下表中的一条命令，创建名为 `default` 的 profile。命令会输出文件路径。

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

默认使用官服。其他区服需在刚创建的 profile 中指定 `client_type`。例如，B 服使用以下设置：

```toml
client_type = "Bilibili"
```

这一行应位于第一个表头（如 `[device]`）之前。如果模板中已有带 `#` 的 `client_type`，去掉行首的 `#` 并修改取值即可。各区服对应的取值见[客户端](03-profile.md#客户端)。

## 启动游戏

完成表中的准备工作后，运行：

```bash
maa startup
```

maa-cli 会连接设备，启动游戏并登录。支持[自动启动](04-devices.md#启动和停止模拟器)的模拟器无需提前打开。若连接失败，请参阅[无法连接设备](10-faq.md#无法连接设备)。

## 运行任务

### 预定义任务

等 `maa startup` 执行完毕，确认游戏停留在主界面，运行：

```bash
maa fight 1-7 --times 1
```

MAA 会使用代理指挥在 1-7 作战一次。这里的 `--times 1` 限制作战次数，省略后会反复作战，直至理智不足。

`maa fight` 只负责作战，不会启动游戏或领取任务奖励。要依次完成多项操作，可以将它们写入同一个任务文件。

### 自定义任务

运行 `maa dir config` 查看配置目录。在该目录的 `tasks` 子目录下新建 `daily.yaml`。如果 `tasks` 不存在，先创建该目录。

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

`Fight` 和 `Award` 分别表示理智作战和领取任务奖励。作战次数固定为一次，关卡在运行时选择，默认值为 `1-7`。

任务名取自文件名，省略扩展名。先预览这份任务：

```bash
maa run daily --dry-run
```

提示输入关卡时按回车。预览中应包含一次 1-7 作战，随后是领取奖励。预览不会连接设备，也不会保存本次输入。

确认顺序和参数后，运行 `maa run daily` 并按提示选择关卡，或通过 `-S` 直接指定关卡：

```bash
maa run daily -S stage=1-7
```

`maa run daily` 默认会启动游戏并登录，依次完成作战和领奖，最后关闭游戏。

## 下一步

- 在[自定义任务](06-tasks.md#日常)中加入基建换班、公开招募和信用商店购物。
- 为 `daily` 添加[定时计划](07-background.md#定时运行)，每天自动运行。
- 游戏更新后，按需[更新 MaaCore 和资源](08-update.md)。
