# 裝置

遊戲畫面的長寬比應為 16:9，解析度不低於 1280 × 720。

在下表中找到裝置類型，用 `maa init <裝置類型>` 建立 profile。例如，Windows 上的 MuMu 模擬器用 `maa init MuMu`。如果已有 profile，檢查 `[device]` 下的 `type` 是否與裝置類型一致。

| 類型 | 裝置 |
| --- | --- |
| [`MuMu`](#mumu-模擬器) | Windows 上的 MuMu 模擬器 |
| [`LDPlayer`](#雷電模擬器) | Windows 上的雷電模擬器 |
| [`Androws`](#mumu-模擬器-pro-和騰訊應用寶) | Windows 上的騰訊應用寶 |
| [`MuMuPro`](#mumu-模擬器-pro-和騰訊應用寶) | macOS 上的 MuMu 模擬器 Pro |
| [`Win32`](#win32) | Windows 原生客戶端 |
| [`PlayCover`](#playcover) | macOS 上透過 PlayCover 執行的 iOS 用戶端 |
| [`Waydroid`](#waydroid) | Linux 上的 Waydroid |
| [`AVD`](#android-emulator) | Android Emulator，包括 ModAVD |
| [`Generic`](#實機和其他-android-模擬器) | 透過 ADB 連線的實機和其他模擬器 |

優先選擇模擬器對應的專用類型。maa-cli 可自動尋找裝置，部分類型還支援自動啟動和截圖加速。只有實機和表中未列出的 Android 模擬器才需要使用 `Generic`。

各裝置的設定範例見下文。通用設定見[連線位址](#連線位址)、[啟動與停止模擬器](#啟動與停止模擬器)和[螢幕擷取與觸控](#螢幕擷取與觸控)。

## MuMu 模擬器

在模擬器設定中開啟本機 ADB 偵錯。多開時，在多開管理器中查看執行個體編號，填入 `index`（預設 `0`）。

```toml
version = 2

[device]
type = "MuMu"
index = 0
```

如果 maa-cli 找不到模擬器，在 `[device]` 中指定安裝目錄，例如 `path = 'C:\Program Files\Netease\MuMu'`。

使用預設的 `MuMu` 控制器時，可在 `[device.controller]` 中設定 `touch_mode = "MuMu"`，使用模擬器內附的觸控介面。

## 雷電模擬器

在模擬器設定中開啟本機 ADB 偵錯。將多開器中的執行個體編號填入 `index`（預設 `0`）。

```toml
version = 2

[device]
type = "LDPlayer"
index = 0
```

如果 maa-cli 找不到模擬器，將 `[device]` 中的 `path` 設為 `ldconsole.exe` 所在的安裝目錄。

雷電 9 和雷電 14 中編號相同的執行個體使用同一連接埠，不能同時啟動。

建議保留預設觸控模式 `MiniTouch`。改用 `MaaTouch` 可能導致滑動變慢。

## MuMu 模擬器 Pro 和騰訊應用寶

執行任務前，手動啟動模擬器。多開時，每個執行個體使用不同的連接埠，請將 `address` 設為目標執行個體的位址。

macOS 上的 MuMu 模擬器 Pro 預設使用以下位址：

```toml
version = 2

[device]
type = "MuMuPro"
address = "127.0.0.1:16384"
```

Windows 上的騰訊應用寶使用 `type = "Androws"`。請刪除範例中的 `address` 以使用預設位址 `127.0.0.1:5555`，或改為實際位址。

預設使用模擬器內附的 `adb`。對於騰訊應用寶，maa-cli 先在安裝目錄中尋找 `adb.exe`，找不到時再使用 `PATH` 中的 `adb`。要使用其他版本，在 `[device]` 中用 `adb_path` 指定路徑。

## Win32

用 `maa init Win32` 建立設定。預設連接已開啟的 `Arknights.exe`，可用 `window_name` 精確比對視窗標題。符合多個視窗時會報錯。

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

若要讓 `maa startup` 或含登入的任務啟動遊戲，請將 `path` 設為遊戲執行檔的絕對路徑。`maa screencap` 和 `maa click` 只連接執行中的遊戲。用 `maa closedown` 請求正常退出，不支援 `maa device start/stop`。權限不同可能導致無法點擊或關閉遊戲。

## PlayCover

按 [PlayCover 支援文件][playcover-doc]安裝 iOS 用戶端並啟用 MaaTools。在遊戲視窗標題列查看連接埠。如果不是 `1717`，將範例中的連接埠改為實際值。

```toml
version = 2

[device]
type = "PlayCover"
address = "127.0.0.1:1717"
```

`maa startup` 和自訂任務可自動啟動遊戲，無需事先開啟用戶端。

<details>
<summary>螢幕擷取方式</summary>

在 `[device.controller]` 中設定 `screencap_mode`，可選 `"Default"`、`"BGR"` 或 `"SCK"`。其中 `"SCK"` 使用 macOS 的 ScreenCaptureKit。

</details>

## Waydroid

按 [Waydroid 支援文件][waydroid-doc]安裝 Waydroid 並設定解析度。另行安裝 `adb`；如果 `adb` 不在 `PATH` 中，在 `[device]` 中用 `adb_path` 指定路徑。

```toml
version = 2

[device]
type = "Waydroid"
```

maa-cli 會自動啟動 Waydroid 並取得連線位址。

設定排程任務或背景服務時，請在圖形桌面的終端機中操作，詳見[執行環境](07-background.md#執行環境)。

## Android Emulator

執行 `emulator -list-avds` 查看虛擬裝置名稱。要讓 maa-cli 自動啟動模擬器，將範例中的 `demo` 換成實際名稱。省略 `avd_name` 時，只能連線已啟動的模擬器。

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
window = true
```

自動啟動時預設不顯示視窗。首次登入遊戲時，可按範例設定 `window = true`，也可手動啟動模擬器。

同時執行多個執行個體時，為每個執行個體設定不同的 `address`，格式為 `emulator-<連接埠>`，例如 `emulator-5556`。指定 `avd_name` 後，連接埠號碼必須為偶數。

maa-cli 依序在 `ANDROID_HOME`、Android Studio 預設目錄和 `PATH` 中尋找 `adb` 和 `emulator`。如果 SDK 安裝在其他位置，用 `sdk_path` 指定 SDK 目錄。使用 ModAVD 時，將其設為 ModAVD 根目錄下的 `sdk` 目錄。

### ModAVD 控制器

Android Emulator 預設使用 `ModAVD` 控制器，透過 [ModAVDExtras][modavd] 加速螢幕擷取與觸控。該控制器要求 MaaCore 6.23.0 或更高版本。maa-cli 會自動下載 ModAVDExtras，下載失敗時改用 ADB。

啟用 `GuestAngle` 後，使用 `ModAVD` 控制器可能導致模擬器當機或黑畫面。遇到這種情況，請[切換到 ADB](#螢幕擷取與觸控)。

<details>
<summary>支援自動下載的平台</summary>

- macOS Apple Silicon
- Windows x86-64
- Linux x86-64（glibc 2.34 及以上）

其他平台可手動將程式庫檔案放入與 SDK 目錄同級的 `extras` 目錄。

</details>

<details>
<summary>顯示卡設定</summary>

`[device]` 中的 `gpu` 對應模擬器的 `-gpu` 參數，會覆蓋虛擬裝置的算繪設定。預設值為 `host`（使用顯示卡算繪）。顯示卡或驅動程式不支援時，可改為 `software`。

在未設定 `DISPLAY` 的 Linux 環境中，`gpu` 預設為 `auto`。模擬器可能改用軟體算繪，導致 CPU 使用率上升。安裝 Xvfb 和 Mesa 驅動程式後，可嘗試以下指令啟用顯示卡算繪：

```bash
GALLIUM_DRIVER=zink xvfb-run -a maa startup
```

</details>

## 實機和其他 Android 模擬器

安裝 `adb`，開啟裝置的 ADB 偵錯，然後連接實機或啟動模擬器。執行 `adb devices`，確認目標裝置的狀態為 `device`。

```toml
version = 2

[device]
type = "Generic"
```

只有一台裝置已連線時，無需指定位址。多台裝置已連線時，用 [`address`](#連線位址) 指定目標裝置。

可以使用模擬器內附的 `adb`。如果 `adb` 不在 `PATH` 中，在 `[device]` 中用 `adb_path` 指定路徑。

## 連線位址

`MuMu`、`LDPlayer` 和 `Waydroid` 的位址由 maa-cli 自動取得，不能設定 `address`。其他類型省略 `address` 時使用以下預設值：

| 類型 | 預設位址 |
| --- | --- |
| `Generic` | 唯一已連線的 ADB 裝置 |
| `AVD` | 指定 `avd_name` 時為 `emulator-5554`，否則連線唯一已連線的 ADB 裝置 |
| `MuMuPro` | `127.0.0.1:16384` |
| `Androws` | `127.0.0.1:5555` |
| `PlayCover` | `127.0.0.1:1717` |

多台裝置已連線或實際位址與預設值不同時，在 `[device]` 的 `address` 中填寫 ADB 序號或網路位址：

```toml
[device]
type = "Generic"
address = "127.0.0.1:5555"
```

執行 `adb devices` 查看已連線的裝置序號。常見模擬器的連接埠見 [MAA 連線文件][emulator-ports]。

maa-cli 依位址區分裝置。同一台裝置有多個位址時，請在所有 profile 中使用同一個位址，避免多個任務同時操作該裝置。例如，實機同時使用 USB 和網路偵錯時，只選其中一種連線方式。

## 啟動與停止模擬器

以下模擬器支援自動啟動和停止：

- Windows 上的 MuMu 模擬器和雷電模擬器
- Linux 上的 Waydroid
- 指定了 `avd_name` 的 Android Emulator

預設情況下，`maa startup` 和[自訂任務](06-tasks.md#啟動與關閉遊戲)會在啟動遊戲前啟動模擬器。在 `[device]` 中設定 `lifecycle` 可調整啟動與停止方式：

| `lifecycle` | 啟動遊戲時模擬器未執行 | 任務結束並關閉遊戲後 |
| --- | --- | --- |
| `"auto"`（預設） | 啟動模擬器 | 僅停止本次執行啟動的模擬器 |
| `"keep"` | 啟動模擬器 | 保持執行 |
| `"manual"` | 顯示錯誤 | 保持執行 |

`maa closedown` 只關閉遊戲，不會停止模擬器，即使模擬器由之前的 `maa startup` 啟動。

手動啟動或停止模擬器時，以下指令不受 `lifecycle` 限制：

```bash
maa device start
maa device stop
```

## 螢幕擷取與觸控

`maa init` 會根據裝置類型選擇螢幕擷取與觸控方式，通常無需修改 `[device.controller]`。

`MuMu`、`LDPlayer` 和 `AVD` 預設使用專用控制器，截圖速度比 ADB 快。截圖或觸控異常時，可切換到 ADB：

```toml
[device.controller]
type = "ADB"
touch_mode = "MaaTouch"
```

`touch_mode` 可選 [`MaaTouch`、`MiniTouch` 或 `ADB`][touch-modes]。雷電模擬器預設為 `MiniTouch`，其他裝置預設為 `MaaTouch`。

<details>
<summary>其他 ADB 設定</summary>

- `adb_lite`：預設為 `false`。設為 `true` 後，MaaCore 會優先使用內建 ADB 用戶端。尋找裝置等操作仍需外部 `adb`。
- `config`：指定 MaaCore 連線設定，值對應 MaaCore 資源檔案 `config.json` 中的 `configName`。預設根據裝置和系統選擇。僅 `Generic`、`MuMuPro`、`Androws` 和 `Waydroid` 支援此選項。

</details>

[emulator-ports]: https://maa.plus/docs/zh-tw/manual/connection.html#模擬器連接埠相關文件
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/zh-tw/manual/connection.html#觸控模式
[playcover-doc]: https://maa.plus/docs/zh-tw/manual/device/macos.html#✅-playcover-原生執行最流暢-🚀
[waydroid-doc]: https://maa.plus/docs/zh-tw/manual/device/linux.html#✅-waydroid
