# 设备

游戏画面的宽高比应为 16:9，分辨率不低于 1280 × 720。

在下表中找到设备类型，用 `maa init <设备类型>` 创建 profile。例如，Windows 上的 MuMu 模拟器用 `maa init MuMu`。如果已有 profile，检查 `[device]` 下的 `type` 是否与设备类型一致。

| 类型 | 设备 |
| --- | --- |
| [`MuMu`](#mumu-模拟器) | Windows 上的 MuMu 模拟器 |
| [`LDPlayer`](#雷电模拟器) | Windows 上的雷电模拟器 |
| [`Androws`](#mumu-模拟器-pro-和腾讯应用宝) | Windows 上的腾讯应用宝 |
| [`MuMuPro`](#mumu-模拟器-pro-和腾讯应用宝) | macOS 上的 MuMu 模拟器 Pro |
| [`Win32`](#win32) | Windows 原生客户端 |
| [`PlayCover`](#playcover) | macOS 上通过 PlayCover 运行的 iOS 客户端 |
| [`Waydroid`](#waydroid) | Linux 上的 Waydroid |
| [`AVD`](#android-emulator) | Android Emulator，包括 ModAVD |
| [`Generic`](#真机和其他安卓模拟器) | 通过 ADB 连接的真机和其他模拟器 |

优先选择模拟器对应的专用类型。maa-cli 可自动查找设备，部分类型还支持自动启动和截图加速。只有真机和表中未列出的安卓模拟器才需要使用 `Generic`。

各设备的配置示例见下文。通用设置见[连接地址](#连接地址)、[启动和停止模拟器](#启动和停止模拟器)和[截图和触控](#截图和触控)。

## MuMu 模拟器

在模拟器设置中开启本地 ADB 调试。多开时，在多开管理器中查看实例编号，填入 `index`（默认 `0`）。

```toml
version = 2

[device]
type = "MuMu"
index = 0
```

如果 maa-cli 找不到模拟器，在 `[device]` 中指定安装目录，例如 `path = 'C:\Program Files\Netease\MuMu'`。

使用默认的 `MuMu` 控制器时，可在 `[device.controller]` 中设置 `touch_mode = "MuMu"`，使用模拟器自带的触控接口。

## 雷电模拟器

在模拟器设置中开启本地 ADB 调试。将多开器中的实例编号填入 `index`（默认 `0`）。

```toml
version = 2

[device]
type = "LDPlayer"
index = 0
```

如果 maa-cli 找不到模拟器，将 `[device]` 中的 `path` 设为 `ldconsole.exe` 所在的安装目录。

雷电 9 和雷电 14 中编号相同的实例使用同一端口，不能同时启动。

建议保留默认触控模式 `MiniTouch`。改用 `MaaTouch` 可能导致滑动变慢。

## MuMu 模拟器 Pro 和腾讯应用宝

运行任务前，手动启动模拟器。多开时，每个实例使用不同的端口，请将 `address` 设为目标实例的地址。

macOS 上的 MuMu 模拟器 Pro 默认使用以下地址：

```toml
version = 2

[device]
type = "MuMuPro"
address = "127.0.0.1:16384"
```

Windows 上的腾讯应用宝使用 `type = "Androws"`。请删除示例中的 `address` 以使用默认地址 `127.0.0.1:5555`，或改为实际地址。

默认使用模拟器自带的 `adb`。对于腾讯应用宝，maa-cli 先在安装目录中查找 `adb.exe`，找不到时再使用 `PATH` 中的 `adb`。要使用其他版本，在 `[device]` 中用 `adb_path` 指定路径。

## Win32

用 `maa init Win32` 创建配置。默认连接已打开的 `Arknights.exe`，按需设置 `window_name` 精确匹配窗口标题。多个窗口匹配时会报错。

```toml
version = 2

[device]
type = "Win32"
# path = 'C:\Program Files\Hypergryph Launcher\games\Arknights\Arknights.exe'
# window_name = "明日方舟"

[device.controller]
type = "Win32"
screencap_method = "FramePool"
mouse_method = "PostMessageWithWindowPos"
keyboard_method = "SendMessage"
```

若要让 `maa startup` 或带登录的任务启动游戏，请把 `path` 设为游戏可执行文件的绝对路径。`maa screencap` 和 `maa click` 只连接已运行的游戏。用 `maa closedown` 请求正常退出，不支持 `maa device start/stop`。游戏与执行器的权限不同可能导致无法点击或关闭。

## PlayCover

按 [PlayCover 支持文档][playcover-doc]安装 iOS 客户端并启用 MaaTools。在游戏窗口标题栏查看端口。如果不是 `1717`，将示例中的端口改为实际值。

```toml
version = 2

[device]
type = "PlayCover"
address = "127.0.0.1:1717"
```

`maa startup` 和自定义任务可自动启动游戏，无需提前打开客户端。

<details>
<summary>截图方式</summary>

在 `[device.controller]` 中设置 `screencap_mode`，可选 `"Default"`、`"BGR"` 或 `"SCK"`。其中 `"SCK"` 使用 macOS 的 ScreenCaptureKit。

</details>

## Waydroid

按 [Waydroid 支持文档][waydroid-doc]安装 Waydroid 并设置分辨率。另行安装 `adb`；如果 `adb` 不在 `PATH` 中，在 `[device]` 中用 `adb_path` 指定路径。

```toml
version = 2

[device]
type = "Waydroid"
```

maa-cli 会自动启动 Waydroid 并获取连接地址。

设置定时任务或后台服务时，请在图形桌面的终端中操作，详见[运行环境](07-background.md#运行环境)。

## Android Emulator

运行 `emulator -list-avds` 查看虚拟设备名称。要让 maa-cli 自动启动模拟器，将示例中的 `demo` 换成实际名称。省略 `avd_name` 时，只能连接已启动的模拟器。

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
window = true
```

自动启动时默认不显示窗口。首次登录游戏时，可按示例设置 `window = true`，也可手动启动模拟器。

同时运行多个实例时，为每个实例设置不同的 `address`，格式为 `emulator-<端口>`，例如 `emulator-5556`。指定 `avd_name` 后，端口号必须为偶数。

maa-cli 依次在 `ANDROID_HOME`、Android Studio 默认目录和 `PATH` 中查找 `adb` 和 `emulator`。如果 SDK 安装在其他位置，用 `sdk_path` 指定 SDK 目录。使用 ModAVD 时，将其设为 ModAVD 根目录下的 `sdk` 目录。

### ModAVD 控制器

Android Emulator 默认使用 `ModAVD` 控制器，通过 [ModAVDExtras][modavd] 加速截图和触控。该控制器要求 MaaCore 6.23.0 或更高版本。maa-cli 会自动下载 ModAVDExtras，下载失败时改用 ADB。

启用 `GuestAngle` 后，使用 `ModAVD` 控制器可能导致模拟器崩溃或黑屏。遇到这种情况，请[切换到 ADB](#截图和触控)。

<details>
<summary>支持自动下载的平台</summary>

- macOS Apple Silicon
- Windows x86-64
- Linux x86-64（glibc 2.34 及以上）

其他平台可手动将库文件放入与 SDK 目录同级的 `extras` 目录。

</details>

<details>
<summary>显卡设置</summary>

`[device]` 中的 `gpu` 对应模拟器的 `-gpu` 参数，会覆盖虚拟设备的渲染设置。默认值为 `host`（使用显卡渲染）。显卡或驱动不支持时，可改为 `software`。

在未设置 `DISPLAY` 的 Linux 环境中，`gpu` 默认为 `auto`。模拟器可能改用软件渲染，导致 CPU 占用升高。安装 Xvfb 和 Mesa 驱动后，可尝试以下命令启用显卡渲染：

```bash
GALLIUM_DRIVER=zink xvfb-run -a maa startup
```

</details>

## 真机和其他安卓模拟器

安装 `adb`，开启设备的 ADB 调试，然后连接真机或启动模拟器。运行 `adb devices`，确认目标设备的状态为 `device`。

```toml
version = 2

[device]
type = "Generic"
```

只有一台设备在线时，无需指定地址。多台设备在线时，用 [`address`](#连接地址) 指定目标设备。

可以使用模拟器自带的 `adb`。如果 `adb` 不在 `PATH` 中，在 `[device]` 中用 `adb_path` 指定路径。

## 连接地址

`MuMu`、`LDPlayer` 和 `Waydroid` 的地址由 maa-cli 自动获取，不能设置 `address`。其他类型省略 `address` 时使用以下默认值：

| 类型 | 默认地址 |
| --- | --- |
| `Generic` | 唯一在线的 ADB 设备 |
| `AVD` | 指定 `avd_name` 时为 `emulator-5554`，否则连接唯一在线的 ADB 设备 |
| `MuMuPro` | `127.0.0.1:16384` |
| `Androws` | `127.0.0.1:5555` |
| `PlayCover` | `127.0.0.1:1717` |

多台设备在线或实际地址与默认值不同时，在 `[device]` 的 `address` 中填写 ADB 序列号或网络地址：

```toml
[device]
type = "Generic"
address = "127.0.0.1:5555"
```

运行 `adb devices` 查看已连接设备的序列号。常见模拟器的端口见 [MAA 连接文档][emulator-ports]。

maa-cli 按地址区分设备。同一台设备有多个地址时，请在所有 profile 中使用同一个地址，避免多个任务同时操作该设备。例如，真机同时连接 USB 和网络调试时，只选其中一种连接方式。

## 启动和停止模拟器

以下模拟器支持自动启动和停止：

- Windows 上的 MuMu 模拟器和雷电模拟器
- Linux 上的 Waydroid
- 指定了 `avd_name` 的 Android Emulator

默认情况下，`maa startup` 和[自定义任务](06-tasks.md#启动和关闭游戏)会在启动游戏前启动模拟器。在 `[device]` 中设置 `lifecycle` 可调整启停方式：

| `lifecycle` | 启动游戏时模拟器未运行 | 任务结束并关闭游戏后 |
| --- | --- | --- |
| `"auto"`（默认） | 启动模拟器 | 仅停止本次运行启动的模拟器 |
| `"keep"` | 启动模拟器 | 保持运行 |
| `"manual"` | 报错 | 保持运行 |

`maa closedown` 只关闭游戏，不会停止模拟器，即使模拟器由之前的 `maa startup` 启动。

手动启动或停止模拟器时，以下命令不受 `lifecycle` 限制：

```bash
maa device start
maa device stop
```

## 截图和触控

`maa init` 会根据设备类型选择截图和触控方式，通常无需修改 `[device.controller]`。

`MuMu`、`LDPlayer` 和 `AVD` 默认使用专用控制器，截图速度比 ADB 快。截图或触控异常时，可切换到 ADB：

```toml
[device.controller]
type = "ADB"
touch_mode = "MaaTouch"
```

`touch_mode` 可选 [`MaaTouch`、`MiniTouch` 或 `ADB`][touch-modes]。雷电模拟器默认为 `MiniTouch`，其他设备默认为 `MaaTouch`。

<details>
<summary>其他 ADB 设置</summary>

- `adb_lite`：默认为 `false`。设为 `true` 后，MaaCore 会优先使用内置 ADB 客户端。查找设备等操作仍需外部 `adb`。
- `config`：指定 MaaCore 连接配置，值对应 MaaCore 资源文件 `config.json` 中的 `configName`。默认根据设备和系统选择。仅 `Generic`、`MuMuPro`、`Androws` 和 `Waydroid` 支持此选项。

</details>

[emulator-ports]: https://maa.plus/docs/zh-cn/manual/connection.html#模拟器端口相关文档
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/zh-cn/manual/connection.html#触控模式
[playcover-doc]: https://maa.plus/docs/zh-cn/manual/device/macos.html#✅-playcover-原生运行最流畅-🚀
[waydroid-doc]: https://maa.plus/docs/zh-cn/manual/device/linux.html#✅-waydroid
