# 设备

Profile 的 `[device]` 指定你使用的设备，其中的 `type` 是设备类型，也就是 `maa init` 后面的名字。

| 类型 | 设备 |
| --- | --- |
| [`MuMu`](#mumu-模拟器) | Windows 上的 MuMu 模拟器 |
| [`LDPlayer`](#雷电模拟器) | Windows 上的雷电模拟器 |
| [`Androws`](#mumu-模拟器-pro-和腾讯应用宝) | Windows 上的腾讯应用宝 |
| [`MuMuPro`](#mumu-模拟器-pro-和腾讯应用宝) | macOS 上的 MuMu 模拟器 Pro |
| [`PlayCover`](#playcover) | macOS 上通过 PlayCover 运行的 iOS 客户端 |
| [`Waydroid`](#waydroid) | Linux 上的 Waydroid |
| [`AVD`](#android-emulator) | Android Emulator，包括 ModAVD |
| [`Generic`](#真机和其他安卓模拟器) | 通过 ADB 连接的真机和其他模拟器 |

如果表中有你的模拟器，就不要用 `Generic`。专门的类型知道怎么找到设备，有些还能启动模拟器，截图也更快。

所有设备的分辨率都要是 16:9，并且不低于 1280 × 720。

## 连接地址

`address` 是设备的地址，可以是 ADB 序列号，也可以是网络地址。如果不填，会使用以下默认值：

| 类型 | 默认的地址 |
| --- | --- |
| `Generic` | 唯一在线的 ADB 设备 |
| `AVD` | 设置了 `avd_name` 时为 `emulator-5554`，否则为唯一在线的 ADB 设备 |
| `MuMuPro` | `127.0.0.1:16384` |
| `Androws` | `127.0.0.1:5555` |
| `PlayCover` | `127.0.0.1:1717` |

如果有多台设备在线，或者地址和默认值不同，就在 `[device]` 中填写 `address`：

```toml
[device]
type = "Generic"
address = "127.0.0.1:5555"
```

用 `adb devices` 可以查看已连接设备的序列号。常见模拟器的端口见 [MAA 的文档][emulator-ports]。

`MuMu`、`LDPlayer` 和 `Waydroid` 的地址由 maa-cli 自动获取，不能填写 `address`。

maa-cli 靠地址区分设备。如果一台设备有多个地址，例如同时用 USB 和网络连接的真机，请只使用其中一个，否则两个任务可能会同时操作它。

## 启动和停止模拟器

maa-cli 可以启动和停止以下模拟器：

- Windows 上的 MuMu 模拟器和雷电模拟器
- Linux 上的 Waydroid
- 设置了 `avd_name` 的 Android Emulator

使用这些模拟器时，你不用提前打开它们。`maa startup` 和[自定义任务](06-tasks.md#启动和关闭游戏)会在启动游戏之前先启动模拟器。用 `lifecycle` 可以改变这个行为：

| `lifecycle` | 启动游戏时，模拟器没有运行 | 任务结束并关闭游戏后 |
| --- | --- | --- |
| `"auto"`（默认） | 启动模拟器 | 停止由这次运行启动的模拟器，保留原来就在运行的模拟器 |
| `"keep"` | 启动模拟器 | 保留模拟器 |
| `"manual"` | 报错 | 保留模拟器 |

`maa closedown` 只会关闭游戏，不会停止模拟器，即使模拟器是由之前的 `maa startup` 启动的。

你也可以直接启动和停止模拟器，不受 `lifecycle` 的影响：

```bash
maa device start
maa device stop
```

## 截图和触控

`[device.controller]` 指定截图和触控的方式。`maa init` 已经选好了合适的方式，一般不用修改。

`MuMu`、`LDPlayer` 和 `AVD` 默认使用模拟器专用的方式，截图比 ADB 快。如果截图或触控不正常，可以改用 ADB：

```toml
[device.controller]
type = "ADB"
touch_mode = "MaaTouch"
```

`touch_mode` 可以是 [`MaaTouch`、`MiniTouch` 或 `ADB`][touch-modes]。雷电模拟器默认使用 `MiniTouch`，其他设备默认使用 `MaaTouch`。

<details>
<summary>其他 ADB 设置</summary>

- `adb_lite` 设置为 `true` 时，MaaCore 会尽量使用内置的 ADB 客户端，默认为 `false`。查找设备等操作仍然需要外部的 `adb`。
- `config` 指定 MaaCore 的连接配置，对应 MaaCore 资源中 `config.json` 的 `configName`，默认根据设备和系统选择。只有 `Generic`、`MuMuPro`、`Androws` 和 `Waydroid` 支持这项设置。

</details>

## MuMu 模拟器

需要先在模拟器的设置中开启本地 ADB 调试。

```toml
version = 2

[device]
type = "MuMu"
index = 0
```

`index` 是实例的编号，可以在模拟器的多开管理器中看到，默认是 `0`。如果你使用多开，改成对应的编号。

如果提示找不到模拟器，用 `path` 指定它的安装目录，例如 `path = 'C:\Program Files\Netease\MuMu'`。

使用默认的 `MuMu` 控制器时，`touch_mode` 还可以设置为 `"MuMu"`，使用模拟器自己的触控接口。

## 雷电模拟器

需要先在模拟器的设置中开启本地 ADB 调试。

```toml
version = 2

[device]
type = "LDPlayer"
index = 0
```

`index` 是实例的编号，可以在多开器中看到，默认是 `0`。如果提示找不到模拟器，用 `path` 指定它的安装目录，也就是 `ldconsole.exe` 所在的目录。

雷电 9 和雷电 14 中编号相同的实例会占用同一个端口，不能同时运行。

不建议把 `touch_mode` 改为 `MaaTouch`，这可能会让滑动变慢。

## MuMu 模拟器 Pro 和腾讯应用宝

maa-cli 不能启动这两种模拟器，运行任务之前要先打开它们。

```toml
version = 2

[device]
type = "MuMuPro"
address = "127.0.0.1:16384"
```

如果你使用多开，每个实例的端口都不同，要把 `address` 改成对应的地址。

maa-cli 默认使用模拟器自带的 `adb`。想用其他的 `adb`，可以在 `adb_path` 中填写它的路径。

## PlayCover

先按照 [PlayCover 支持文档][playcover-doc]安装 iOS 客户端，并启用 MaaTools。

```toml
version = 2

[device]
type = "PlayCover"
address = "127.0.0.1:1717"
```

启用 MaaTools 后，游戏窗口的标题栏会显示端口。如果不是 `1717`，就修改 `address`。

`maa startup` 和自定义任务会自动打开游戏，你不用提前打开。

<details>
<summary>截图方式</summary>

`[device.controller]` 中的 `screencap_mode` 指定截图的方式，可以是 `"Default"`、`"BGR"` 或者 `"SCK"`。其中 `"SCK"` 使用 macOS 的 ScreenCaptureKit。

</details>

## Waydroid

先按照 [Waydroid 支持文档][waydroid-doc]安装 Waydroid，并设置分辨率。

```toml
version = 2

[device]
type = "Waydroid"
```

maa-cli 会自动启动 Waydroid 并获取它的地址，但是你要自己安装 `adb`。如果 `adb` 不在 `PATH` 中，在 `adb_path` 中填写它的路径。

如果要使用定时运行或后台服务，请在图形桌面中设置，见[运行环境](07-background.md#运行环境)。

## Android Emulator

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
window = true
```

`avd_name` 是虚拟设备的名字，用 `emulator -list-avds` 可以查看。填写它之后，maa-cli 才能自动启动模拟器，否则只能连接已经在运行的模拟器。

maa-cli 启动模拟器时默认不显示窗口。第一次使用时要手动登录游戏，可以把 `window` 设为 `true`，或者自己先打开模拟器。

如果要同时运行多个模拟器，用 `address` 为它们指定不同的端口，格式是 `emulator-` 加上端口，例如 `emulator-5556`。填写了 `avd_name` 时，端口必须是偶数。

maa-cli 会依次查找 `ANDROID_HOME`、Android Studio 的默认目录，以及 `PATH` 中的 `adb` 和 `emulator`。如果 SDK 装在其他位置，用 `sdk_path` 指定。如果你用的是 ModAVD，填写它根目录下的 `sdk` 目录。

### ModAVD 控制器

Android Emulator 默认使用 `ModAVD` 控制器，通过 [ModAVDExtras][modavd] 加快截图和触控。它需要 MaaCore 6.23.0 或更高版本。maa-cli 会自动下载 ModAVDExtras，如果下载失败，就改用 ADB。

如果模拟器启用了 `GuestAngle`，使用这个控制器可能会让模拟器崩溃，或者截图全黑。这时要[改用 ADB](#截图和触控)。

<details>
<summary>支持自动下载的平台</summary>

- macOS Apple Silicon
- Windows x86-64
- Linux x86-64，glibc 2.34 或更高版本

在其他平台上，可以自己把库放在 SDK 上一级目录的 `extras` 目录中。

</details>

<details>
<summary>显卡设置</summary>

`gpu` 对应模拟器的 `-gpu` 参数，优先于虚拟设备自己的设置。默认值是 `host`，即使用显卡渲染。显卡或者驱动不支持时，可以改为 `software`。

在没有显示器的 Linux 上，即没有设置 `DISPLAY` 时，默认值是 `auto`，此时可能使用软件渲染，占用较多的 CPU。安装 Xvfb 和 Mesa 驱动后，可以尝试以下命令使用显卡：

```bash
GALLIUM_DRIVER=zink xvfb-run -a maa startup
```

</details>

## 真机和其他安卓模拟器

先安装 `adb`，并开启设备的 ADB 调试。然后运行 `adb devices`，确认能看到你的设备，并且状态是 `device`。

```toml
version = 2

[device]
type = "Generic"
```

如果只有一台设备在线，这样就可以了。如果有多台，用 [`address`](#连接地址) 选择其中一台。

如果 `adb` 不在 `PATH` 中，在 `adb_path` 中填写它的路径。模拟器自带的 `adb` 也可以用。

[emulator-ports]: https://maa.plus/docs/zh-cn/manual/connection.html#模拟器端口相关文档
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/zh-cn/manual/connection.html#触控模式
[playcover-doc]: https://maa.plus/docs/zh-cn/manual/device/macos.html#✅-playcover-原生运行最流畅-🚀
[waydroid-doc]: https://maa.plus/docs/zh-cn/manual/device/linux.html#✅-waydroid
