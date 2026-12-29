# 设备

设备决定游戏的运行环境，控制器决定 MaaCore 如何获取游戏画面、模拟点击和滑动。两者在 [profile](03-profile.md#profile) 中分别配置。`[device]` 指定目标设备、连接地址及模拟器的启停方式，`[device.controller]` 指定控制器及其参数。

每种设备都有默认控制器。以 Windows 版 MuMu 模拟器为例，默认使用模拟器自带的截图接口。如果截图异常，可保留设备类型 `MuMu`，将控制器改为 `ADB`。这样仍可按实例编号选择模拟器，并由 maa-cli 自动启停。

```toml
version = 2

[device]
type = "MuMu"

[device.controller]
type = "ADB"
```

## 设备类型

`maa init <设备类型>` 生成对应的配置模板。已有 profile 可直接修改 `[device]` 下的 `type`，同时核对该类型支持的字段和控制器。各类设备的游戏画面均应为 16:9，分辨率不低于 1280 × 720。

| 设备 | 设备类型 | 默认控制器 | 自动启停 |
| --- | --- | --- | --- |
| Windows 版 [MuMu 模拟器](#mumu-模拟器) | `MuMu` | `MuMu` | 支持 |
| Windows 版[雷电模拟器](#雷电模拟器) | `LDPlayer` | `LDPlayer` | 支持 |
| Windows 上的[腾讯应用宝](#mumu-模拟器-pro-和腾讯应用宝) | `Androws` | `ADB` | 不支持 |
| macOS 上的 [MuMu 模拟器 Pro](#mumu-模拟器-pro-和腾讯应用宝) | `MuMuPro` | `ADB` | 不支持 |
| macOS 上通过 [PlayCover](#playcover) 运行的 iOS 客户端 | `PlayCover` | `PlayTools` | 仅启动游戏 |
| Linux 上的 [Waydroid](#waydroid) | `Waydroid` | `ADB` | 支持 |
| [Android Emulator](#android-emulator)，包括 ModAVD | `AVD` | `ModAVD` | 需指定 `avd_name` |
| 通过 ADB 连接的[真机和其他安卓模拟器](#真机和其他安卓模拟器) | `Generic` | `ADB` | 不支持 |

## 连接地址

`MuMu` 和 `LDPlayer` 按实例编号 `index` 选择模拟器，Waydroid 在启动后提供连接地址。这三种设备均不接受 `address`。其他设备可在 `[device]` 中指定 `address`，省略时按下表确定地址。

| 设备类型 | 默认地址 |
| --- | --- |
| `Generic` | 唯一在线的 ADB 设备 |
| `AVD` | 指定了 `avd_name` 时为 `emulator-5554`，否则为唯一在线的 ADB 设备 |
| `MuMuPro` | `127.0.0.1:16384` |
| `Androws` | `127.0.0.1:5555` |
| `PlayCover` | `127.0.0.1:1717` |

`adb devices` 列出已连接的 Android 设备。多台设备同时在线时，可将目标设备的序列号或网络地址填入 `address`。常见模拟器的端口见 [MAA 连接文档][emulator-ports]。

maa-cli 按地址区分设备。同一台手机同时开启 USB 和无线调试时，应在各份 profile 中统一使用同一个地址，否则两次运行可能同时操作这台手机。Windows 版 MuMu 的端口可能随重启改变，maa-cli 按实例编号区分设备。同一实例应统一使用 `MuMu` 类型，避免另用 `Generic` 连接。

## 启动和停止模拟器

`maa startup` 和需要[启动游戏](06-tasks.md#启动和关闭游戏)的自定义任务会先检查模拟器是否运行。对于支持自动启停的设备，`[device]` 中的 `lifecycle` 决定如何处理模拟器。

| `lifecycle` | 启动游戏时模拟器未运行 | 自定义任务结束且 `close_game: true` |
| --- | --- | --- |
| `"auto"`（默认） | 启动模拟器 | 仅停止本次运行启动的模拟器 |
| `"keep"` | 启动模拟器 | 关闭游戏，保留模拟器 |
| `"manual"` | 报错 | 关闭游戏，保留模拟器 |

例如，默认设置下，定时任务开始前已打开的模拟器会在任务结束后继续运行。如果模拟器由这次定时任务启动，则随任务结束一并关闭。

设置了 `start_game: false` 的任务会直接连接已打开的游戏，不会启动模拟器、等待 Android 就绪或解冻 Waydroid。取不到连接所需的地址或进程 ID 时立即报错。`close_game: false` 则让游戏和模拟器在任务结束后保持运行。

单独执行 `maa closedown` 只关闭游戏。即使模拟器由之前的 `maa startup` 启动，也会继续运行。

`maa device start` 和 `maa device stop` 可直接启动和停止模拟器，不受 `lifecycle` 限制。

## 截图和触控

省略 `[device.controller]` 时使用[设备类型](#设备类型)对应的默认控制器。显式配置时，须用 `type` 指定控制器。除各自的默认控制器外，`MuMu`、`LDPlayer` 和 `AVD` 也支持 `ADB`。其他设备只支持默认控制器。

| 控制器 | 截图方式 | 触控方式 |
| --- | --- | --- |
| `ADB` | ADB | `MaaTouch`、`MiniTouch` 或 `ADB` |
| `MuMu` | MuMu 原生接口 | 除 ADB 控制器支持的方式外，还可选 `MuMu` |
| `LDPlayer` | 雷电原生接口 | `MiniTouch`、`MaaTouch` 或 `ADB` |
| `ModAVD` | ModAVDExtras | ModAVDExtras |
| `PlayTools` | 由 `screencap_mode` 指定 | PlayTools |

`ADB`、`MuMu` 和 `LDPlayer` 控制器通过 `touch_mode` 选择[触控方式][touch-modes]。该字段的默认值取决于设备类型，雷电模拟器为 `MiniTouch`，其他设备为 `MaaTouch`。切换到 ADB 控制器不会改变这一默认值。

例如，以下设置同时使用 MuMu 的原生截图和触控接口。

```toml
version = 2

[device]
type = "MuMu"

[device.controller]
type = "MuMu"
touch_mode = "MuMu"
```

除 PlayTools 外，各控制器都支持 `adb_lite`，默认为 `false`。设为 `true` 后，MaaCore 会优先使用内置 ADB 客户端。查找设备等操作仍需外部 `adb`。

`Generic`、`MuMuPro`、`Androws` 和 `Waydroid` 还支持 `[device.controller]` 下的 `config`。其值对应 MaaCore 资源文件 `config.json` 中的 `configName`，默认根据设备和系统选择。

## 各类设备的配置

### MuMu 模拟器

Windows 版 MuMu 模拟器需要开启本地 ADB 调试。`index` 对应多开管理器中的实例编号，默认为 `0`。例如，以下配置连接编号为 1 的实例。

```toml
version = 2

[device]
type = "MuMu"
index = 1
```

maa-cli 默认从注册表读取安装目录。若未找到，可在 `[device]` 中指定 `path`，例如 `path = 'C:\Program Files\Netease\MuMu'`。

### 雷电模拟器

Windows 版雷电模拟器需要开启本地 ADB 调试。`index` 对应多开器中的实例编号，默认为 `0`。雷电 9 和雷电 14 中编号相同的实例使用同一端口，不能同时启动。

```toml
version = 2

[device]
type = "LDPlayer"
index = 0
```

若无法从注册表读取安装目录，可在 `[device]` 中将 `path` 设为 `ldconsole.exe` 所在的目录。建议保留默认触控方式 `MiniTouch`，改用 `MaaTouch` 可能导致滑动变慢。

### MuMu 模拟器 Pro 和腾讯应用宝

macOS 上的 MuMu 模拟器 Pro（`MuMuPro`）和 Windows 上的腾讯应用宝（`Androws`）均需在运行任务前手动启动。多开时，各实例使用不同的端口，需按目标实例设置 `address`。

```toml
version = 2

[device]
type = "MuMuPro"
address = "127.0.0.1:16384"
```

两者默认使用模拟器自带的 `adb`。腾讯应用宝的安装目录中没有 `adb.exe` 时，maa-cli 会在 `PATH` 中查找。也可以在 `[device]` 中通过 `adb_path` 指定其他版本。

### PlayCover

通过 [PlayCover][playcover-doc] 安装 iOS 客户端后，需启用 MaaTools。连接端口以游戏窗口标题栏显示的端口为准，默认为 `1717`。`maa startup` 和需要登录的自定义任务可以直接启动游戏。

```toml
version = 2

[device]
type = "PlayCover"
address = "127.0.0.1:1717"
```

`PlayTools` 控制器的 `screencap_mode` 可选 `"Default"`（默认）、`"BGR"` 或 `"SCK"`，其中 `"SCK"` 使用 macOS 的 ScreenCaptureKit。

### Waydroid

[Waydroid][waydroid-doc] 需要单独安装 `adb`。若 `adb` 不在 `PATH` 中，可在 `[device]` 中用 `adb_path` 指定路径。maa-cli 默认自动启动 Waydroid 并获取连接地址。

```toml
version = 2

[device]
type = "Waydroid"
```

需要启动游戏时，maa-cli 先用 `waydroid app launch` 打开客户端，再由 MaaCore 登录和切换账号。单独关闭游戏时使用 ADB。

即使设置了 `start_game: false`，maa-cli 也会在新建 ADB 连接前检查 Waydroid 的地址。若该地址在 `adb devices` 中显示为 `offline`，maa-cli 会断开该地址的旧连接并复查。其他设备的连接不受影响。

启动 Waydroid 需要图形桌面会话。请在图形桌面的终端中添加定时计划或安装后台服务，详见[运行环境](07-background.md#运行环境)。

### Android Emulator

Android Emulator 使用 `AVD` 设备类型。`avd_name` 指定要启动和停止的虚拟设备，名称可通过 `emulator -list-avds` 查询。省略时只能连接已运行的模拟器，不能设置 `lifecycle`、`window` 或 `gpu`。

以下示例中的虚拟设备名为 `Arknights`。自动启动时默认不显示窗口。首次登录游戏时可设置 `window = true`，或手动启动模拟器。

```toml
version = 2

[device]
type = "AVD"
avd_name = "Arknights"
window = true
```

多开时，每个实例须使用不同的 `address`。指定了 `avd_name` 时，地址格式为 `emulator-<端口>`，端口号必须为偶数，例如 `emulator-5556`。

`sdk_path` 指定 Android SDK 目录。省略时，maa-cli 依次查找 `ANDROID_HOME` 和 Android Studio 的默认 SDK 目录，找不到 SDK 时从 `PATH` 查找 `adb` 和 `emulator`。使用 ModAVD 时，`sdk_path` 应指向 ModAVD 根目录下的 `sdk` 目录。

#### ModAVD 控制器

默认的 `ModAVD` 控制器需要 MaaCore 6.23.0 或更高版本，通过 [ModAVDExtras][modavd] 加速截图和触控。maa-cli 优先从与 SDK 目录同级的 `extras` 目录加载库文件。若未安装该库，以下平台支持自动下载。

- macOS Apple Silicon
- Windows x86-64
- Linux x86-64（glibc 2.34 及以上）

下载失败时改用 ADB。其他平台可将库文件手动放入上述 `extras` 目录。

> [!WARNING]
> 启用 `GuestAngle` 后，`ModAVD` 控制器可能导致模拟器崩溃或黑屏。请[切换到 ADB 控制器](#截图和触控)。

#### 显卡设置

`gpu` 对应模拟器的 `-gpu` 参数，会覆盖虚拟设备的渲染设置。默认使用 `host`（显卡渲染）。显卡或驱动不支持时可改用 `software`。

在未设置 `DISPLAY` 的 Linux 环境中，`gpu` 默认为 `auto`。无窗口模式下，`auto` 会使用软件渲染，可能导致 CPU 占用升高。安装 Xvfb 和 Mesa 驱动后，可尝试以下命令启用显卡渲染。

```bash
GALLIUM_DRIVER=zink xvfb-run -a maa startup
```

### 真机和其他安卓模拟器

通过 ADB 连接安卓手机或没有专用设备类型的模拟器时，选择 `Generic`。设备须已开启 ADB 调试，且在 `adb devices` 的输出中状态为 `device`。以下配置连接唯一在线的设备。

```toml
version = 2

[device]
type = "Generic"
```

有多台设备在线时，通过 [`address`](#连接地址) 选择目标设备。例如，通过网络调试连接模拟器时，可在 `[device]` 中填写 `address = "127.0.0.1:5555"`。默认从 `PATH` 查找 `adb`，也可用 `adb_path` 指定模拟器自带的 `adb`。

[emulator-ports]: https://maa.plus/docs/zh-cn/manual/connection.html#模拟器端口相关文档
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/zh-cn/manual/connection.html#触控模式
[playcover-doc]: https://maa.plus/docs/zh-cn/manual/device/macos.html#✅-playcover-原生运行最流畅-🚀
[waydroid-doc]: https://maa.plus/docs/zh-cn/manual/device/linux.html#✅-waydroid
