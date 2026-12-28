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

`device.type` is the type of the device:

| `type` | Device | Default of `address` |
| --- | --- | --- |
| `ADB` | Any emulator or phone that is available through ADB | The only online device |
| `AVD` | Android Emulator or ModAVD | `emulator-5554` with `avd_name`, otherwise the only online device |
| `MuMu` | MuMu (Windows) | From MuMuManager, cannot be set |
| `LDPlayer` | LDPlayer (Windows) | Derived from `index`, cannot be set |
| `MuMuPro` | MuMu Player Pro on macOS | `127.0.0.1:16384` |
| `Androws` | Tencent Androws on Windows | `127.0.0.1:5555` |
| `Waydroid` | Waydroid on Linux | Detected automatically, cannot be set |
| `PlayCover` | The iOS client in PlayCover on macOS | `127.0.0.1:1717` |

#### Emulators and Phones

```toml
version = 2

[device]
type = "ADB"
address = "127.0.0.1:5555"
adb_path = "/path/to/adb"
```

The port depends on the emulator, see [emulator ports][emulator-ports]. The serial numbers listed by `adb devices` work as well, such as `emulator-5554`. `address` can be omitted if only one device is online. Without `adb_path`, `adb` has to be in the environment variable `PATH`. Most emulators also contain an `adb`.

`MuMuPro` and `Androws` use the `adb` of the emulator, and usually do not need any other field:

```toml
version = 2

[device]
type = "MuMuPro"
```

`ADB`, `MuMuPro`, `Androws` and `Waydroid` accept the following fields.

| Field | Default | Description |
| --- | --- | --- |
| `address` | See the table above | The address or serial number of the device. Not for `Waydroid` |
| `adb_path` | `adb`, or the one of the emulator | The path of the `adb` executable |
| `touch_mode` | `MaaTouch` | The [touch mode][touch-modes]: `MaaTouch`, `MiniTouch`, `ADB` or `MaaFwAdb` |
| `adb_lite` | `false` | Use the ADB client of MaaCore instead of `adb` |
| `config` | Depends on the type and the system | The connection config of MaaCore, which you usually do not need to set. It is a `configName` in `config.json` of its resources |

#### MuMu / LDPlayer (Windows)

`maa init` checks the Windows registry for the installation directory. Press Enter to accept the detected path or enter another directory. Choose the instance index and whether to enable fast screenshots. The CLI determines the ADB address automatically.

```toml
version = 2

[device]
type = "MuMu"
path = 'C:\Program Files\Netease\MuMu'
index = 0
lifecycle = "auto"
extras = true
```

Set `path` to the installation directory and `index` to the instance number (default 0). For LDPlayer, set `type = "LDPlayer"` and point `path` at the directory containing `ldconsole.exe`. Enable local ADB debugging.

Both MuMu and LDPlayer reject `address`. MuMuManager reports the ADB address. LDPlayer uses `emulator-` followed by `5554 + 2 × index`, so instance 1 uses `emulator-5556`. Avoid running instances with the same index in LDPlayer 9 and 14 at the same time because they share a port.

Runs that start the game follow the same `lifecycle` rules as [Waydroid](#waydroid). By default, `extras = true` lets MaaCore benchmark the emulator screenshot API alongside ADB and use the fastest method. Set it to `false` to disable fast screenshots independently of startup. `adb_lite` defaults to `false`.

#### Android Emulator

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
```

`AVD` accepts these fields, but not the other ones of `ADB`:

| Field | Default | Description |
| --- | --- | --- |
| `avd_name` | | The virtual device to start, one of the names listed by `emulator -list-avds`. Without it, only connect to an emulator that is already running |
| `address` | See above | `emulator-` followed by the port of the console. With `avd_name`, the emulator is started on this port |
| `lifecycle` | `auto` | Whether to start and stop the emulator, with the same values as for [Waydroid](#waydroid). It requires `avd_name` |
| `window` | `false` | Whether the emulator shows a window if maa-cli starts it |
| `gpu` | `host` | How the emulator renders if maa-cli starts it, which is its option `-gpu`. `host` uses the graphics card. Use `software` if the graphics card or its driver does not support this. On Linux without `DISPLAY`, the default is `auto`. This overrides the setting of the virtual device |
| `sdk_path` | Detected automatically | The directory of the Android SDK. By default, use `ANDROID_HOME`, the default directory of Android Studio, or `adb` and `emulator` in `PATH`, in this order. For ModAVD, use `sdk` in its root directory |
| `extras` | `true` | Use ModAVDExtras for faster screenshots and touch input. Set this to `false` to skip both lookup and download |
| `adb_lite` | `false` | Use the ADB client of MaaCore instead of `adb` |

`maa device start` and `maa device stop` also start and stop an emulator with `avd_name`.

`window` and `gpu` require `avd_name` as well. If the emulator is already running, maa-cli uses it as it is. When you need a window, for example to log in to the game for the first time, you can start the emulator yourself before.

On Linux without a desktop, `auto` renders in software and uses a lot of CPU. To use the graphics card, run maa through `GALLIUM_DRIVER=zink xvfb-run -a`, which requires Xvfb and the Mesa driver of the card.

When `extras` is enabled, maa-cli first looks for the [ModAVDExtras][modavd] library bundled with ModAVD in `extras/` next to the Android SDK directory. MaaCore (v6.23.0 or later) uses the library to read the emulator screen directly and send touches through the console. If the emulator runs with the `GuestAngle` feature, the library crashes it or only gets black screenshots, so set `extras = false`.

On Apple Silicon Macs, x86-64 Windows and x86-64 Linux (glibc 2.34 or later), if the bundled library is missing, maa-cli uses `modavd/v1.0.2/extras/` under the data directory (`maa dir data`). It downloads the library on first use and verifies its SHA-256 digest. If either step fails, maa-cli logs a warning, takes slower screenshots through ADB and retries on the next run. Other platforms and `--dry-run` skip the download.

#### PlayCover

First install the game and enable MaaTools as described in the [documentation about PlayCover][playcover-doc]. The title bar of the game shows its port.

```toml
version = 2

[device]
type = "PlayCover"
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

`maa startup` and custom tasks that [start the game](tasks.md#start-and-close-the-game) can start Waydroid automatically. Other tasks require it to be running. `lifecycle` decides whether to start and stop it:

| `lifecycle` | If Waydroid is not running | If the task file closes the game |
| --- | --- | --- |
| `auto` (default) | Start it | Stop Waydroid if this run has started it, otherwise only close the game |
| `keep` | Start it | Only close the game |
| `manual` | Fail | Only close the game |

`maa device start` and `maa device stop` start and stop Waydroid manually, no matter what `lifecycle` is. Stopping Waydroid also ends the game.

### Client

`client_type` is the game client, the official Chinese one by default:

```toml
version = 2
client_type = "YoStarEN"

[device]
type = "ADB"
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
[example-config]: ../../crates/maa-cli/config_examples
[schema-dir]: ../../crates/maa-cli/schemas/
[profile-schema]: ../../crates/maa-cli/schemas/v2/profile.schema.json
[task-schema]: ../../crates/maa-cli/schemas/v2/task.schema.json
[cli-schema]: ../../crates/maa-cli/schemas/cli.schema.json
