# 配置

maa-cli 的配置分为三部分：

- **Profile**：在哪台设备上运行，包括游戏客户端、连接方式、账号和上报设置。
- **自定义任务**：执行哪些任务，包括任务的参数和条件。
- **`cli.toml`**：如何安装和更新 MaaCore、资源和 maa-cli。通常不需要修改。

它们都位于配置目录中，可以通过 `maa dir config` 获取配置目录的路径，通过环境变量 `MAA_CONFIG_DIR` 更改。下文用 `$MAA_CONFIG_DIR` 表示配置目录：

| 路径 | 内容 |
| --- | --- |
| `profiles/` | [Profile](#profile)，默认使用其中的 `default` |
| `tasks/` | [自定义任务](tasks.md)，每个文件是一个任务 |
| `cli.toml` | [CLI 配置](cli-config.md) |
| `infrast/`、`copilot/`、`ssscopilot/` 等 | 任务使用的文件，例如自定义基建计划和作业 |
| `resource/` | [自定义资源](#自定义资源) |

## 最小配置

运行自定义任务只需要两个文件。`profiles/default.toml` 指定设备：

```toml
version = 2

[device]
type = "MuMuPro"
```

`tasks/daily.yaml` 列出要执行的任务：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
  - type: Mall
    params: { shopping: true }
  - type: Award
```

然后先预览，再运行：

```bash
maa run daily --dry-run
maa run daily
```

## 文件格式

所有配置文件都可以使用 TOML、YAML 或者 JSON 格式，由扩展名决定。不要同时保留 `daily.yaml` 和 `daily.toml` 这样只有扩展名不同的文件，maa-cli 只会读取其中一个。使用 `maa convert` 可以转换格式。

Profile 和任务文件必须包含 `version = 2`。没有 `version` 的文件使用旧的 v1 格式，需要[迁移](migration.md#迁移-v1-配置)。

编辑器可以通过 [JSON Schema][schema-dir] 检查配置文件并提供补全。在 TOML 和 JSON 文件中，用 `$schema` 字段指定 JSON Schema 的路径或者 URL。在 YAML 文件的第一行，使用注释 `# yaml-language-server: $schema=<路径或 URL>`：

| 文件 | JSON Schema |
| --- | --- |
| Profile | [`v2/profile.schema.json`][profile-schema] |
| 任务文件 | [`v2/task.schema.json`][task-schema] |
| `cli.toml` | [`cli.schema.json`][cli-schema] |

带有注释的完整例子可以参考[示例配置][example-config]。

## Profile

Profile 位于 `$MAA_CONFIG_DIR/profiles` 目录中。默认使用 `default`，可以通过 `-p <名字>` 选择其他 profile，例如为每个模拟器创建一个。`maa init` 通过提问创建 profile，`maa init --name <名字>` 创建其他名字的 profile。

除了 `version` 和 `device`，其他字段都可以省略。

### 设备

`[device]` 中的 `type` 必填，指定要操作的设备。`[device.controller]` 决定如何截图和操作设备。使用默认设置时可以省略整个表，否则必须填写控制器的 `type`。

| `device.type` | 设备 | 默认控制器 | 其他控制器 |
| --- | --- | --- | --- |
| `Generic` | 安卓模拟器、真机或独立的 Wayland 显示环境 | `ADB` | [`MaaFw`](#maafw) |
| `MuMuPro` | macOS 上的 MuMu 模拟器 Pro | `ADB` | — |
| `Androws` | Windows 上的腾讯应用宝 | `ADB` | — |
| `MuMu` | MuMu (Windows) | `MuMu` | `ADB` |
| `LDPlayer` | 雷电模拟器 (Windows) | `LDPlayer` | `ADB` |
| `AVD` | Android Emulator 或 ModAVD | `ModAVD` | `ADB` |
| `PlayCover` | macOS 上通过 PlayCover 运行的 iOS 客户端 | `PlayTools` | — |
| `Waydroid` | Linux 上的 Waydroid | `ADB` | [`MaaFw`](#maafw) |

#### 模拟器和真机

要通过地址或序列号连接 ADB 设备，选择 `Generic`。只有一台设备在线时，可以省略整个 `[device.controller]`。

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "ADB"
address = "127.0.0.1:5555"
```

`MuMuPro` 和 `Androws` 会查找模拟器自带的 `adb`，默认地址分别为 `127.0.0.1:16384` 和 `127.0.0.1:5555`。这两种预设和 `Generic` 的 ADB 设置都写在 `[device.controller]` 中。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `address` | 见上文 | [模拟器地址和端口][emulator-ports]，或 `adb devices` 列出的序列号，例如 `emulator-5554` |
| `adb_path` | `PATH` 中或模拟器自带的 `adb` | `adb` 可执行文件的路径 |
| `touch_mode` | `MaaTouch` | [触控模式][touch-modes]，也可以选 `MiniTouch` 或 `ADB` |
| `adb_lite` | `false` | 尽可能使用 MaaCore 内置的 ADB 客户端 |
| `config` | 根据设备和系统自动选择 | MaaCore 资源中 `config.json` 的 `configName`，通常不需要设置 |

#### MuMu / 雷电模拟器 (Windows)

`maa init` 会尝试从 Windows 注册表检测安装目录。按回车接受检测结果，或输入其他目录。

```toml
version = 2

[device]
type = "MuMu"
path = 'C:\Program Files\Netease\MuMu'
index = 0
lifecycle = "auto"
```

将 `path` 设为模拟器安装目录，`index` 设为实例编号（默认为 0）。使用雷电时，改为 `type = "LDPlayer"`，并将 `path` 指向包含 `ldconsole.exe` 的目录。请开启本地 ADB 调试。

MuMu 和雷电都不接受 `address`。MuMu 由管理器提供 ADB 地址。雷电使用 `emulator-` 加上 `5554 + 2 × index`，例如 1 号实例使用 `emulator-5556`。雷电 9 和 14 的同号实例会使用同一端口，请勿同时启动。

默认使用与模拟器同名的控制器，MaaCore 会比较增强截图和 ADB 截图的速度，选择最快的方式。要禁用增强截图，在 `[device.controller]` 中设置 `type = "ADB"`。两种方式都按 [Waydroid](#waydroid) 的 `lifecycle` 规则启停模拟器。

专用控制器和普通 ADB 都只能设置 `touch_mode` 和 `adb_lite`。雷电默认使用 `MiniTouch`，MuMu 默认使用 `MaaTouch`。使用 `MuMu` 专用控制器时，还可以设置 `touch_mode = "MuMu"` 启用原生触控，选择其他触控模式仍可使用增强截图。

#### Android Emulator

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
```

以下字段写在 `[device]` 中。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `avd_name` | | 要启动的虚拟设备，`emulator -list-avds` 可以列出名称。不设置时，只连接已经运行的模拟器 |
| `address` | 指定 `avd_name` 时为 `emulator-5554`，否则为唯一在线的设备 | `emulator-` 加控制台的端口。设置 `avd_name` 时，使用该端口启动 |
| `lifecycle` | `auto` | 是否启动和停止模拟器，可选值与 [Waydroid](#waydroid) 相同。只能与 `avd_name` 一起使用 |
| `window` | `false` | 由 maa-cli 启动时是否显示模拟器的窗口 |
| `gpu` | `host` | 由 maa-cli 启动时的渲染方式，即模拟器的 `-gpu` 参数。`host` 使用显卡，显卡或驱动不支持时可以改为 `software`。Linux 上没有 `DISPLAY` 时默认为 `auto`。该设置优先于虚拟设备自己的设置 |
| `sdk_path` | 自动查找 | Android SDK 的目录。默认依次使用 `ANDROID_HOME`、Android Studio 的默认目录和 `PATH` 中的 `adb`、`emulator`。ModAVD 填写其根目录下的 `sdk` |

`maa device start` 和 `maa device stop` 也可以启动和停止设置了 `avd_name` 的模拟器。

`window` 和 `gpu` 也需要设置 `avd_name`。如果模拟器已经运行，maa-cli 直接使用它，因此首次登录游戏等需要窗口时，可以先自行启动模拟器。

在没有桌面的 Linux 上，`auto` 使用软件渲染，CPU 占用较高。要使用显卡，可以通过 `GALLIUM_DRIVER=zink xvfb-run -a` 运行 maa，需要安装 Xvfb 和显卡的 Mesa 驱动。

默认的 `ModAVD` 控制器只能设置 `adb_lite`，触控由控制器自动处理。maa-cli 先在 Android SDK 上一级目录的 `extras/` 中查找 ModAVD 自带的 [ModAVDExtras][modavd]。MaaCore（v6.23.0 起）通过该库直接读取模拟器画面，并通过控制台触控。

在 Apple Silicon Mac、Windows x86-64 和 Linux x86-64（glibc 2.34 起）上，找不到自带的库时，maa-cli 使用数据目录（`maa dir data`）下的 `modavd/v1.0.2/extras/`。首次需要时自动下载并校验 SHA-256，`--dry-run` 不下载。下载或校验失败时，maa-cli 会发出警告，改用较慢的 ADB 截图，下次运行时重试。其他平台不自动下载。

启用了 `GuestAngle` 时，使用该库可能导致模拟器崩溃或截图全黑。在 profile 中加入以下设置可跳过库的查找和下载，改用普通 ADB。此时控制器只接受 `touch_mode` 和 `adb_lite`。

```toml
[device.controller]
type = "ADB"
```

#### PlayCover

需要先按照 [PlayCover 支持文档][playcover-doc]安装游戏并启用 MaaTools。游戏窗口的标题栏会显示它的端口。

```toml
version = 2

[device]
type = "PlayCover"

[device.controller]
type = "PlayTools"
address = "127.0.0.1:1717" # 默认值
screencap_mode = "Default" # 截图方式，可选值为 "Default"、"BGR" 和 "SCK"
```

`SCK` 使用 macOS 的 ScreenCaptureKit 截图。`maa startup` 和[启动游戏](tasks.md#启动和关闭游戏)的自定义任务会自动打开游戏，其他任务要求游戏已经打开。

#### Waydroid

需要先按照 [Waydroid 支持文档][waydroid-doc]安装并设置分辨率。

```toml
version = 2

[device]
type = "Waydroid"
lifecycle = "auto"
```

Waydroid 自动获取地址，不能设置 `address`。如需指定 `adb_path`，请写在 `[device]` 中。默认的 `ADB` 控制器可在 `[device.controller]` 中设置 `config`、`touch_mode` 和 `adb_lite`。

`maa startup` 和[启动游戏](tasks.md#启动和关闭游戏)的自定义任务可以自动启动 Waydroid，其他任务要求它已经运行。`lifecycle` 指定是否启动和停止它：

| `lifecycle` | Waydroid 没有运行时 | 任务文件关闭游戏时 |
| --- | --- | --- |
| `auto`（默认） | 启动 | 如果由本次运行启动，则停止 Waydroid，否则只关闭游戏 |
| `keep` | 启动 | 只关闭游戏 |
| `manual` | 报错 | 只关闭游戏 |

`maa device start` 和 `maa device stop` 可以手动启动和停止 Waydroid，不受 `lifecycle` 影响。停止 Waydroid 时，游戏随之关闭。

#### MaaFw

##### Linux

截图和输入默认使用 `Wlr`，作用于整个显示输出，可能误操作宿主桌面。**请只在专用的隔离显示环境中使用 `Wlr`。**

`Generic` 使用 `WAYLAND_DISPLAY`，也可以用 `wayland_display` 指定 Wayland 套接字。`target_is_pc` 默认为 `false`。请手动启动和关闭游戏，并在[任务文件](tasks.md#启动和关闭游戏)中将 `start_game` 和 `close_game` 都设为 `false`。

`Waydroid` 的套接字必须与 Waydroid 会话一致，`target_is_pc` 固定为 `false`。游戏仍由 `adb` 启停。

以下示例改用 `PipeWire` 截图和 `UInput` 输入，请将套接字、节点编号和分辨率换成实际值。

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "MaaFw"
control_unit = "Linux"
wayland_display = "wayland-maa"

[device.controller.screencap]
type = "PipeWire"
node_id = 42

[device.controller.input]
type = "UInput"
width = 1280
height = 720
```

`PipeWire` 的 `node_id` 和 `UInput` 的 `width`、`height` 都必须为正整数。`UInput` 的 `device_path` 默认为 `/dev/uinput`。也可以将 `[device.controller.input]` 的内容换为 `type = "Libei"` 和 `socket_path`，指定输入套接字的路径。

##### AndroidNative

只有 `Generic` 可以选择 `AndroidNative`，需要 Android 运行环境。`library_path` 和 `screen_resolution` 必填，`display_id` 默认为 `0`，`force_stop` 默认为 `false`。

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "MaaFw"
control_unit = "AndroidNative"
library_path = "/path/to/library"
screen_resolution = { width = 1280, height = 720 }
```

### 客户端

`client_type` 指定游戏客户端，默认为官服：

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "Generic"
```

| `client_type` | 客户端 | 时区 | 切换账号 | 上报 |
| --- | --- | --- | --- | --- |
| `Official` | 官服 | UTC+8 | 支持 | 支持 |
| `Bilibili` | B 服 | UTC+8 | 支持 | 支持 |
| `txwy` | 繁中服 | UTC+8 | 支持 | 不支持 |
| `YoStarEN` | 国际服 | UTC-7 | 不支持 | 支持 |
| `YoStarJP` | 日服 | UTC+9 | 不支持 | 支持 |
| `YoStarKR` | 韩服 | UTC+9 | 支持 | 支持 |

### 账号

`account` 指定启动游戏时登录的账号。没有设置时，使用游戏当前登录的账号：

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

只能切换到设备上已经登录过的账号。`account` 是账号名的一部分，例如手机号的最后四位，不能同时匹配多个账号。纯数字也需要加上引号。

需要依次登录多个账号时，请在任务文件中使用 [`sessions`](tasks.md#多个账号)。

### 上报

将刷理智的掉落和公招的结果上报到[企鹅物流](https://penguin-stats.cn)和[一图流](https://ark.yituliu.cn)，默认不上报：

```toml
version = 2

[device]
type = "MuMuPro"

[report.penguin]
enable = true
id = "12345678" # 用户 ID，省略时匿名上报

[report.yituliu]
enable = true
```

### 其他选项

```toml
version = 2

[device]
type = "MuMuPro"

[behavior]
auto_reconnect = "once"
deployment_with_pause = false

[advanced]
inference_engine = "cpu"
user_resource = false
```

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `behavior.auto_reconnect` | `"once"` | 游戏掉线后是否重新登录并继续执行任务：`"never"`（从不）、`"once"`（每个账号最多一次）或者 `"always"`（总是） |
| `behavior.deployment_with_pause` | `false` | 抄作业、保全派驻和集成战略中，部署干员时是否暂停游戏 |
| `advanced.inference_engine` | `"cpu"` | 用于文字识别的设备：`"cpu"` 或者 GPU，例如 `"webgpu:0"`，数字是 GPU 的序号。在 Windows 上可以只写序号，例如 `"0"`，此时使用 DirectML |
| `advanced.user_resource` | `false` | 是否加载[自定义资源](#自定义资源) |

只有本次运行登录过游戏时，掉线后才能重新登录。因此，除 `maa startup` 外的预定义任务以及 `start_game: false` 的自定义任务不会重新登录。

### 自定义资源

`$MAA_CONFIG_DIR/resource` 中的文件会覆盖 MaaCore 自带的同名资源，可以用来修改识别和点击的行为。需要将 `advanced.user_resource` 设置为 `true`，或者使用命令行选项 `--user-resource` 启用。

[emulator-ports]: https://maa.plus/docs/zh-cn/manual/connection.html#模拟器端口相关文档
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/zh-cn/manual/connection.html#触控模式
[playcover-doc]: https://maa.plus/docs/zh-cn/manual/device/macos.html#✅-playcover-原生运行最流畅-🚀
[waydroid-doc]: https://maa.plus/docs/zh-cn/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[schema-dir]: ../../schemas/
[profile-schema]: ../../schemas/v2/profile.schema.json
[task-schema]: ../../schemas/v2/task.schema.json
[cli-schema]: ../../schemas/cli.schema.json
