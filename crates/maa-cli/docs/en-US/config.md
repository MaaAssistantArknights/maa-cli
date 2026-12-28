# Configuration

The configuration of maa-cli has three parts:

- **Profiles**: On which device to run, with the game client, the connection, the account and the reports.
- **Custom tasks**: Which tasks to execute, with their parameters and conditions.
- **`cli.toml`**: How to install and update MaaCore, its resources and maa-cli. You usually do not need to change it.

They are in the configuration directory. `maa dir config` prints its path, and the environment variable `MAA_CONFIG_DIR` changes it. Below, `$MAA_CONFIG_DIR` stands for this directory:

| Path | Content |
| --- | --- |
| `profiles/` | [Profiles](#profile), `default` is used by default |
| `tasks/` | [Custom tasks](tasks.md), one per file |
| `cli.toml` | [CLI configuration](cli-config.md) |
| `infrast/`, `copilot/`, `ssscopilot/` and others | Files for tasks, such as custom infrastructure plans and copilot jobs |
| `resource/` | [Custom resources](#custom-resources) |

## Minimal Configuration

A custom task needs just two files. `profiles/default.toml` sets the device:

```toml
version = 2

[device]
type = "MuMuPro"
```

`tasks/daily.yaml` lists the tasks:

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
  - type: Mall
    params: { shopping: true }
  - type: Award
```

Preview it, then execute it:

```bash
maa run daily --dry-run
maa run daily
```

## File Formats

All configuration files can be in TOML, YAML or JSON format, depending on the extension. Do not keep files that only differ in their extension, such as `daily.yaml` and `daily.toml`, because maa-cli only reads one of them. `maa convert` converts between the formats.

Profiles and task files must contain `version = 2`. Files without `version` use the old format v1 and have to be [migrated](migration.md#migrate-config-v1).

With the [JSON Schemas][schema-dir], your editor can check and complete configuration files. In TOML and JSON files, the field `$schema` contains the path or URL of the schema. In YAML files, use the comment `# yaml-language-server: $schema=<path or URL>` in the first line:

| File | JSON Schema |
| --- | --- |
| Profile | [`v2/profile.schema.json`][profile-schema] |
| Task file | [`v2/task.schema.json`][task-schema] |
| `cli.toml` | [`cli.schema.json`][cli-schema] |

See the [example configuration][example-config] for complete files with comments.

## Profile

Profiles are in the directory `$MAA_CONFIG_DIR/profiles`. `default` is used unless you choose another one with `-p <name>`, for example one for each emulator. `maa init` creates a profile by asking questions, and `maa init --name <name>` creates one with another name.

All fields except `version` and `device` are optional.

### Devices

`[device]` requires a `type` to identify the device. The controller captures the screen and sends input. You can omit `[device.controller]` to use the defaults. If you include the table, its `type` is required.

| `device.type` | Device | Default controller | Other controllers |
| --- | --- | --- | --- |
| `Generic` | Android emulator, physical device or dedicated Wayland display | `ADB` | [`MaaFw`](#maafw) |
| `MuMuPro` | MuMu Player Pro on macOS | `ADB` | — |
| `Androws` | Tencent Androws on Windows | `ADB` | — |
| `MuMu` | MuMu (Windows) | `MuMu` | `ADB` |
| `LDPlayer` | LDPlayer (Windows) | `LDPlayer` | `ADB` |
| `AVD` | Android Emulator or ModAVD | `ModAVD` | `ADB` |
| `PlayCover` | The iOS client in PlayCover on macOS | `PlayTools` | — |
| `Waydroid` | Waydroid on Linux | `ADB` | [`MaaFw`](#maafw) |

#### Emulators and Phones

Choose `Generic` to connect to an ADB device by address or serial number. If only one device is online, you can omit `[device.controller]` entirely.

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "ADB"
address = "127.0.0.1:5555"
```

`MuMuPro` and `Androws` look for the emulator's bundled `adb` and default to `127.0.0.1:16384` and `127.0.0.1:5555` respectively. Both presets and `Generic` take the following ADB settings in `[device.controller]`.

| Field | Default | Description |
| --- | --- | --- |
| `address` | See above | [Emulator address and port][emulator-ports] or a serial number listed by `adb devices`, such as `emulator-5554` |
| `adb_path` | `adb` in `PATH` or bundled with the emulator | Path to the `adb` executable |
| `touch_mode` | `MaaTouch` | [Touch mode][touch-modes]. Also accepts `MiniTouch` or `ADB` |
| `adb_lite` | `false` | Use MaaCore's built-in ADB client where possible |
| `config` | Selected by device and system | A `configName` from `config.json` in the MaaCore resources. Usually safe to omit |

#### MuMu / LDPlayer (Windows)

`maa init` checks the Windows registry for the installation directory. Press Enter to accept the detected path or enter another directory.

```toml
version = 2

[device]
type = "MuMu"
path = 'C:\Program Files\Netease\MuMu'
index = 0
lifecycle = "auto"
```

Set `path` to the installation directory and `index` to the instance number (default 0). For LDPlayer, set `type = "LDPlayer"` and point `path` at the directory containing `ldconsole.exe`. Enable local ADB debugging.

Both MuMu and LDPlayer reject `address`. MuMuManager reports the ADB address. LDPlayer uses `emulator-` followed by `5554 + 2 × index`, so instance 1 uses `emulator-5556`. Avoid running instances with the same index in LDPlayer 9 and 14 at the same time because they share a port.

By default, the controller has the same name as the emulator. MaaCore compares the emulator's screenshot API with ADB and uses the faster method. To disable enhanced screenshots, set `type = "ADB"` in `[device.controller]`. Both controllers follow the same `lifecycle` rules as [Waydroid](#waydroid).

The dedicated controller and plain ADB both accept only `touch_mode` and `adb_lite` as options. The default touch mode is `MiniTouch` for LDPlayer and `MaaTouch` for MuMu. With the `MuMu` controller, you can also set `touch_mode = "MuMu"` for native input. Its enhanced screenshots are available with any touch mode.

#### Android Emulator

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
```

Set these fields in `[device]`.

| Field | Default | Description |
| --- | --- | --- |
| `avd_name` | | The virtual device to start, one of the names listed by `emulator -list-avds`. Without it, only connect to an emulator that is already running |
| `address` | `emulator-5554` with `avd_name`, otherwise the only online device | `emulator-` followed by the port of the console. With `avd_name`, the emulator is started on this port |
| `lifecycle` | `auto` | Whether to start and stop the emulator, with the same values as for [Waydroid](#waydroid). It requires `avd_name` |
| `window` | `false` | Whether the emulator shows a window if maa-cli starts it |
| `gpu` | `host` | How the emulator renders if maa-cli starts it, which is its option `-gpu`. `host` uses the graphics card. Use `software` if the graphics card or its driver does not support this. On Linux without `DISPLAY`, the default is `auto`. This overrides the setting of the virtual device |
| `sdk_path` | Detected automatically | The directory of the Android SDK. By default, use `ANDROID_HOME`, the default directory of Android Studio, or `adb` and `emulator` in `PATH`, in this order. For ModAVD, use `sdk` in its root directory |

`maa device start` and `maa device stop` also start and stop an emulator with `avd_name`.

`window` and `gpu` require `avd_name` as well. If the emulator is already running, maa-cli uses it as it is. When you need a window, for example to log in to the game for the first time, you can start the emulator yourself before.

On Linux without a desktop, `auto` renders in software and uses a lot of CPU. To use the graphics card, run maa through `GALLIUM_DRIVER=zink xvfb-run -a`, which requires Xvfb and the Mesa driver of the card.

The default `ModAVD` controller accepts only `adb_lite` as an option. It handles touch input automatically. maa-cli first looks for the [ModAVDExtras][modavd] library bundled with ModAVD in `extras/` next to the Android SDK directory. MaaCore (v6.23.0 or later) uses the library to read the emulator screen directly and send touches through the console.

On Apple Silicon Macs, x86-64 Windows and x86-64 Linux (glibc 2.34 or later), if the bundled library is missing, maa-cli uses `modavd/v1.0.2/extras/` under the data directory (`maa dir data`). It downloads the library on first use and verifies its SHA-256 digest. If either step fails, maa-cli logs a warning, takes slower screenshots through ADB and retries on the next run. Other platforms and `--dry-run` skip the download.

With `GuestAngle` enabled, the library can crash the emulator or produce black screenshots. Add the following to your profile to skip both lookup and download and use plain ADB. Its only options on AVD are `touch_mode` and `adb_lite`.

```toml
[device.controller]
type = "ADB"
```

#### PlayCover

First install the game and enable MaaTools as described in the [documentation about PlayCover][playcover-doc]. The title bar of the game shows its port.

```toml
version = 2

[device]
type = "PlayCover"

[device.controller]
type = "PlayTools"
address = "127.0.0.1:1717" # the default
screencap_mode = "Default" # how to take screenshots: "Default", "BGR" or "SCK"
```

`SCK` uses ScreenCaptureKit of macOS. `maa startup` and custom tasks that [start the game](tasks.md#start-and-close-the-game) open it automatically. Other tasks require it to be open.

#### Waydroid

First install it and set its resolution as described in the [documentation about Waydroid][waydroid-doc].

```toml
version = 2

[device]
type = "Waydroid"
lifecycle = "auto"
```

Waydroid detects its address automatically and does not accept `address`. Set `adb_path` in `[device]` if needed. The default `ADB` controller accepts `config`, `touch_mode` and `adb_lite` in `[device.controller]`.

`maa startup` and custom tasks that [start the game](tasks.md#start-and-close-the-game) can start Waydroid automatically. Other tasks require it to be running. `lifecycle` decides whether to start and stop it:

| `lifecycle` | If Waydroid is not running | If the task file closes the game |
| --- | --- | --- |
| `auto` (default) | Start it | Stop Waydroid if this run has started it, otherwise only close the game |
| `keep` | Start it | Only close the game |
| `manual` | Fail | Only close the game |

`maa device start` and `maa device stop` start and stop Waydroid manually, no matter what `lifecycle` is. Stopping Waydroid also ends the game.

#### MaaFw

##### Linux

Screen capture and input default to `Wlr`, which acts on an entire output and can send input to your desktop. **Use `Wlr` only on a dedicated, isolated display.**

`Generic` uses `WAYLAND_DISPLAY` unless you specify a Wayland socket with `wayland_display`. `target_is_pc` defaults to `false`. Start and close the game manually and set both `start_game` and `close_game` to `false` in the [task file](tasks.md#start-and-close-the-game).

For `Waydroid`, the socket must match the Waydroid session and `target_is_pc` is fixed at `false`. Waydroid still uses `adb` to start and close the game.

This example uses `PipeWire` for capture and `UInput` for input. Replace the socket name, node ID and resolution with your own.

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

`PipeWire` requires a positive integer `node_id`. `UInput` requires positive integers for `width` and `height` and defaults to `/dev/uinput` for `device_path`. To use `Libei` instead, replace the contents of `[device.controller.input]` with `type = "Libei"` and a `socket_path` pointing to the input socket.

##### AndroidNative

`AndroidNative` is available only for `Generic` and requires an Android environment. Set both `library_path` and `screen_resolution`. The defaults for `display_id` and `force_stop` are `0` and `false`.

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

### Client

`client_type` is the game client, the official Chinese one by default:

```toml
version = 2
client_type = "YoStarEN"

[device]
type = "Generic"
```

| `client_type` | Client | Time zone | Switching accounts | Reports |
| --- | --- | --- | --- | --- |
| `Official` | China, official | UTC+8 | Yes | Yes |
| `Bilibili` | China, Bilibili | UTC+8 | Yes | Yes |
| `txwy` | Traditional Chinese | UTC+8 | Yes | No |
| `YoStarEN` | Global | UTC-7 | No | Yes |
| `YoStarJP` | Japan | UTC+9 | No | Yes |
| `YoStarKR` | Korea | UTC+9 | Yes | Yes |

### Account

`account` is the account to log in to when the game starts. Without it, the game stays with its current account:

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

You can only switch to accounts that have already logged in on the device. `account` is a part of the account name, such as the last four digits of a phone number, and must not match several accounts. Even digits need quotes.

To log in to several accounts one after another, use [`sessions`](tasks.md#several-accounts) in the task file.

### Reports

Report the drops of fights and the results of recruitments to [Penguin Statistics](https://penguin-stats.io) and [Yituliu](https://ark.yituliu.cn). Nothing is reported by default:

```toml
version = 2

[device]
type = "MuMuPro"

[report.penguin]
enable = true
id = "12345678" # your user ID, reports are anonymous without it

[report.yituliu]
enable = true
```

### Other Options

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

| Field | Default | Description |
| --- | --- | --- |
| `behavior.auto_reconnect` | `"once"` | Whether to log in again and continue after the game lost its connection: `"never"`, `"once"` for each account, or `"always"` |
| `behavior.deployment_with_pause` | `false` | Whether to pause the game while deploying operators in copilot jobs, Stationary Security Service and Integrated Strategies |
| `advanced.inference_engine` | `"cpu"` | The device for text recognition: `"cpu"`, or a GPU such as `"webgpu:0"`, where the number is the index of the GPU. On Windows, the index alone, such as `"0"`, uses DirectML |
| `advanced.user_resource` | `false` | Whether to load [custom resources](#custom-resources) |

A run can only log in again if it has logged in before. Predefined tasks except `maa startup`, and custom tasks with `start_game: false`, never do so.

### Custom Resources

Files in `$MAA_CONFIG_DIR/resource` replace the resources of MaaCore with the same name. Use them to change what it recognizes and clicks. Set `advanced.user_resource` to `true` or use the option `--user-resource` to load them.

[emulator-ports]: https://maa.plus/docs/en-us/manual/connection.html#emulator-documentation-and-reference-addresses
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/en-us/manual/connection.html#touch-mode
[playcover-doc]: https://maa.plus/docs/en-us/manual/device/macos.html#✅-playcover-runs-most-fluently-as-it-s-native-🚀
[waydroid-doc]: https://maa.plus/docs/en-us/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[schema-dir]: ../../schemas/
[profile-schema]: ../../schemas/v2/profile.schema.json
[task-schema]: ../../schemas/v2/task.schema.json
[cli-schema]: ../../schemas/cli.schema.json
