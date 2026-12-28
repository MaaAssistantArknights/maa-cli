# Devices

Use a 16:9 game window at 1280 × 720 or higher.

Find your device below and run `maa init <device-type>` to create a profile. For MuMu on Windows, for example, run `maa init MuMu`. Already have a profile? Check `type` under `[device]` against the table.

| Type | Device |
| --- | --- |
| [`MuMu`](#mumu) | MuMu on Windows |
| [`LDPlayer`](#ldplayer) | LDPlayer on Windows |
| [`Androws`](#mumuplayer-pro-and-tencent-app-store) | Tencent App Store on Windows |
| [`MuMuPro`](#mumuplayer-pro-and-tencent-app-store) | MuMuPlayer Pro on macOS |
| [`Win32`](#win32) | Native Windows client |
| [`PlayCover`](#playcover) | iOS client via PlayCover on macOS |
| [`Waydroid`](#waydroid) | Waydroid on Linux |
| [`AVD`](#android-emulator) | Android Emulator, including ModAVD |
| [`Generic`](#android-devices-and-other-emulators) | Physical devices and other emulators over ADB |

Choose the dedicated type for your emulator. maa-cli can find it automatically and, for some types, start it and speed up screen capture. Use `Generic` only for physical Android devices and emulators not listed here.

See the examples below for each device. For shared settings, see [Connection addresses](#connection-addresses), [Starting and stopping emulators](#starting-and-stopping-emulators), and [Screen capture and touch controls](#screen-capture-and-touch-controls).

## MuMu

Enable local ADB debugging in emulator settings. For multiple instances, set `index` to the instance number in the multi-instance manager (default `0`).

```toml
version = 2

[device]
type = "MuMu"
index = 0
```

If maa-cli can't find MuMu, specify the installation directory under `[device]`, for example `path = 'C:\Program Files\Netease\MuMu'`.

With the default `MuMu` controller, set `touch_mode = "MuMu"` under `[device.controller]` to use MuMu's native touch interface.

## LDPlayer

Enable local ADB debugging in emulator settings. Set `index` to the instance number in the multi-instance manager (default `0`).

```toml
version = 2

[device]
type = "LDPlayer"
index = 0
```

If maa-cli can't find LDPlayer, set `path` under `[device]` to the installation directory containing `ldconsole.exe`.

Instances with the same number in LDPlayer 9 and LDPlayer 14 share a port and can't run together.

Keep the default `MiniTouch` mode if possible. `MaaTouch` may slow down swipes.

## MuMuPlayer Pro and Tencent App Store

Start the emulator manually before running tasks. Each instance uses a different port. Set `address` to the address of the instance you want.

MuMuPlayer Pro on macOS uses this address by default:

```toml
version = 2

[device]
type = "MuMuPro"
address = "127.0.0.1:16384"
```

For Tencent App Store on Windows, use `type = "Androws"`. Remove `address` to use the default `127.0.0.1:5555`, or enter the actual address.

By default, maa-cli uses the bundled `adb`. For Tencent App Store, it looks for `adb.exe` in the installation directory first, then tries `adb` on your `PATH`. To use another version, set `adb_path` under `[device]`.

## Win32

Run `maa init Win32` to create a profile. By default the CLI attaches to a running `Arknights.exe`. Use `window_name` to match an exact window title. Multiple matches cause an error.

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

Set `path` to the absolute path of the game executable to allow `maa startup` and tasks with login to launch it. `maa screencap` and `maa click` require a running game. Use `maa closedown` to request a normal exit. `maa device start/stop` is unavailable. Windows may block input and close requests if the game runs at a higher privilege level than the executor.

## PlayCover

Follow the [PlayCover guide][playcover-doc] to install the iOS client and enable MaaTools. Check the port in the game's title bar. If it isn't `1717`, replace the port below.

```toml
version = 2

[device]
type = "PlayCover"
address = "127.0.0.1:1717"
```

`maa startup` and custom tasks can launch the game for you. You don't need to open it first.

<details>
<summary>Screen capture options</summary>

Set `screencap_mode` under `[device.controller]` to `"Default"`, `"BGR"`, or `"SCK"`. The `"SCK"` option uses ScreenCaptureKit on macOS.

</details>

## Waydroid

Follow the [Waydroid guide][waydroid-doc] to install Waydroid and set the resolution. Install `adb` separately. If it isn't on your `PATH`, set `adb_path` under `[device]`.

```toml
version = 2

[device]
type = "Waydroid"
```

maa-cli starts Waydroid and finds its address automatically.

Set up schedules and the background service from a terminal in your graphical desktop session. See [Runtime environment](07-background.md#runtime-environment).

## Android Emulator

Run `emulator -list-avds` to list virtual devices. Replace `demo` with your device name to start it automatically. Without `avd_name`, maa-cli can only connect to a running emulator.

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
window = true
```

Automatic startup hides the window by default. For your first login, set `window = true` as shown above or start the emulator manually.

Give each concurrent instance a unique `address` in the form `emulator-<port>`, such as `emulator-5556`. With `avd_name` set, the port must be even.

maa-cli looks for `adb` and `emulator` in `ANDROID_HOME`, the default Android Studio directory, then `PATH`. If your SDK is elsewhere, set `sdk_path` to its directory. For ModAVD, use the `sdk` directory under the ModAVD root.

### ModAVD controller

Android Emulator defaults to the `ModAVD` controller, which uses [ModAVDExtras][modavd] for faster screen capture and touch input. It requires MaaCore 6.23.0 or later. maa-cli downloads ModAVDExtras automatically and falls back to ADB if the download fails.

With `GuestAngle` enabled, the `ModAVD` controller may crash the emulator or cause a black screen. If that happens, [switch to ADB](#screen-capture-and-touch-controls).

<details>
<summary>Platforms with automatic downloads</summary>

- macOS Apple Silicon
- Windows x86-64
- Linux x86-64 (glibc 2.34 or later)

On other platforms, put the library files in an `extras` directory alongside the SDK directory.

</details>

<details>
<summary>Graphics settings</summary>

The `gpu` setting under `[device]` maps to the emulator's `-gpu` option and overrides the virtual device's rendering settings. The default, `host`, uses hardware rendering. If your GPU or driver doesn't support it, try `software`.

On Linux without `DISPLAY`, `gpu` defaults to `auto`. The emulator may fall back to software rendering and increase CPU usage. After installing Xvfb and Mesa drivers, try this command to enable hardware rendering:

```bash
GALLIUM_DRIVER=zink xvfb-run -a maa startup
```

</details>

## Android devices and other emulators

Install `adb`, enable ADB debugging, then connect your device or start the emulator. Run `adb devices` and check that your device has the status `device`.

```toml
version = 2

[device]
type = "Generic"
```

With only one device online, omit the address. If several are online, use [`address`](#connection-addresses) to choose one.

You can use the emulator's bundled `adb`. If it isn't on your `PATH`, set `adb_path` under `[device]`.

## Connection addresses

maa-cli finds the address automatically for `MuMu`, `LDPlayer`, and `Waydroid`. You can't set `address` for these types. Other types use these defaults:

| Type | Default address |
| --- | --- |
| `Generic` | The only online ADB device |
| `AVD` | `emulator-5554` with `avd_name` set; otherwise, the only online ADB device |
| `MuMuPro` | `127.0.0.1:16384` |
| `Androws` | `127.0.0.1:5555` |
| `PlayCover` | `127.0.0.1:1717` |

If multiple devices are online or the default doesn't match, set `address` under `[device]` to the ADB serial number or network address:

```toml
[device]
type = "Generic"
address = "127.0.0.1:5555"
```

Run `adb devices` to list connected devices and serial numbers. For common emulator ports, see the [MAA connection guide][emulator-ports].

maa-cli identifies devices by address. Use the same address for a device in every profile so two tasks can't control it at once. For example, if your phone connects over both USB and wireless debugging, stick to one method.

## Starting and stopping emulators

maa-cli can start and stop these emulators automatically:

- MuMu and LDPlayer on Windows
- Waydroid on Linux
- Android Emulator with `avd_name` set

By default, `maa startup` and [custom tasks](06-tasks.md#starting-and-closing-the-game) start the emulator before launching the game. Set `lifecycle` under `[device]` to change this:

| `lifecycle` | Emulator stopped at game launch | After tasks finish and the game closes |
| --- | --- | --- |
| `"auto"` (default) | Start it | Stop it only if this run started it |
| `"keep"` | Start it | Leave it running |
| `"manual"` | Report an error | Leave it running |

`maa closedown` closes only the game, even if a previous `maa startup` started the emulator.

These manual commands work regardless of `lifecycle`:

```bash
maa device start
maa device stop
```

## Screen capture and touch controls

`maa init` chooses capture and touch settings for your device. You rarely need to change `[device.controller]`.

`MuMu`, `LDPlayer`, and `AVD` default to dedicated controllers that capture the screen faster than ADB. If capture or touch input doesn't work properly, switch to ADB:

```toml
[device.controller]
type = "ADB"
touch_mode = "MaaTouch"
```

For `touch_mode`, choose [`MaaTouch`, `MiniTouch`, or `ADB`][touch-modes]. LDPlayer defaults to `MiniTouch`; other devices default to `MaaTouch`.

<details>
<summary>Other ADB settings</summary>

- `adb_lite`: Defaults to `false`. Set it to `true` to prefer MaaCore's built-in ADB client. Device discovery and some other operations still require an external `adb`.
- `config`: Selects a MaaCore connection preset by `configName` in MaaCore's `config.json` resource file. The default depends on your device and OS. Only `Generic`, `MuMuPro`, `Androws`, and `Waydroid` support this setting.

</details>

[emulator-ports]: https://maa.plus/docs/en-us/manual/connection.html#emulator-documentation-and-reference-addresses
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/en-us/manual/connection.html#touch-mode
[playcover-doc]: https://maa.plus/docs/en-us/manual/device/macos.html#✅-playcover-runs-most-fluently-as-it-s-native-🚀
[waydroid-doc]: https://maa.plus/docs/en-us/manual/device/linux.html#✅-waydroid
