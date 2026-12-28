# 設定

maa-cli 的設定分為三部分：

- **Profile**：在哪台裝置上執行，包括遊戲客戶端、連線方式、帳號和上報設定。
- **自訂任務**：執行哪些任務，包括任務的參數和條件。
- **`cli.toml`**：如何安裝和更新 MaaCore、資源和 maa-cli。通常不需要修改。

它們都位於設定目錄中，可以透過 `maa dir config` 取得設定目錄的路徑，透過環境變數 `MAA_CONFIG_DIR` 更改。下文用 `$MAA_CONFIG_DIR` 表示設定目錄：

| 路徑 | 內容 |
| --- | --- |
| `profiles/` | [Profile](#profile)，預設使用其中的 `default` |
| `tasks/` | [自訂任務](tasks.md)，每個檔案是一個任務 |
| `cli.toml` | [CLI 設定](cli-config.md) |
| `infrast/`、`copilot/`、`ssscopilot/` 等 | 任務使用的檔案，例如自訂基建計劃和作業 |
| `resource/` | [自訂資源](#自訂資源) |

## 最小設定

執行自訂任務只需要兩個檔案。`profiles/default.toml` 指定裝置：

```toml
version = 2

[device]
type = "MuMuPro"
```

`tasks/daily.yaml` 列出要執行的任務：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
  - type: Mall
    params: { shopping: true }
  - type: Award
```

然後先預覽，再執行：

```bash
maa run daily --dry-run
maa run daily
```

## 檔案格式

所有設定檔案都可以使用 TOML、YAML 或者 JSON 格式，由副檔名決定。不要同時保留 `daily.yaml` 和 `daily.toml` 這樣只有副檔名不同的檔案，maa-cli 只會讀取其中一個。使用 `maa convert` 可以轉換格式。

Profile 和任務檔案必須包含 `version = 2`。沒有 `version` 的檔案使用舊的 v1 格式，需要[遷移](migration.md#遷移-v1-設定)。

編輯器可以透過 [JSON Schema][schema-dir] 檢查設定檔案並提供補全。在 TOML 和 JSON 檔案中，用 `$schema` 欄位指定 JSON Schema 的路徑或者 URL。在 YAML 檔案的第一行，使用註解 `# yaml-language-server: $schema=<路徑或 URL>`：

| 檔案 | JSON Schema |
| --- | --- |
| Profile | [`v2/profile.schema.json`][profile-schema] |
| 任務檔案 | [`v2/task.schema.json`][task-schema] |
| `cli.toml` | [`cli.schema.json`][cli-schema] |

帶有註解的完整範例可以參考[範例設定][example-config]。

## Profile

Profile 位於 `$MAA_CONFIG_DIR/profiles` 目錄中。預設使用 `default`，可以透過 `-p <名字>` 選擇其他 profile，例如為每個模擬器建立一個。`maa init` 透過提問建立 profile，`maa init --name <名字>` 建立其他名字的 profile。

除了 `version` 和 `device`，其他欄位都可以省略。

### 裝置

`device.type` 指定裝置的類型：

| `type` | 裝置 | `address` 的預設值 |
| --- | --- | --- |
| `ADB` | 可以透過 ADB 連線的任意模擬器或者實機 | 唯一線上的裝置 |
| `AVD` | Android Emulator 或 ModAVD | 指定 `avd_name` 時為 `emulator-5554`，否則為唯一線上的裝置 |
| `MuMu` | MuMu (Windows) | 由 MuMuManager 取得，不能設定 |
| `LDPlayer` | 雷電模擬器 (Windows) | 根據 `index` 決定，不能設定 |
| `MuMuPro` | macOS 上的 MuMu 模擬器 Pro | `127.0.0.1:16384` |
| `Androws` | Windows 上的騰訊應用寶 | `127.0.0.1:5555` |
| `Waydroid` | Linux 上的 Waydroid | 自動取得，不能設定 |
| `PlayCover` | macOS 上透過 PlayCover 執行的 iOS 客戶端 | `127.0.0.1:1717` |

#### 模擬器和實機

```toml
version = 2

[device]
type = "ADB"
address = "127.0.0.1:5555"
adb_path = "/path/to/adb"
```

不同的模擬器使用不同的連接埠，參見[模擬器連接埠][emulator-ports]。也可以使用 `adb devices` 列出的序列號，例如 `emulator-5554`。只有一台裝置線上時可以省略 `address`。沒有設定 `adb_path` 時使用環境變數 `PATH` 中的 `adb`，大多數模擬器也內建 `adb`。

`MuMuPro` 和 `Androws` 使用模擬器內建的 `adb`，通常不需要設定其他欄位：

```toml
version = 2

[device]
type = "MuMuPro"
```

`ADB`、`MuMuPro`、`Androws` 和 `Waydroid` 接受以下欄位。

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `address` | 見上表 | 裝置的地址或者序列號。`Waydroid` 不支援 |
| `adb_path` | `adb` 或者模擬器內建的 `adb` | `adb` 可執行檔案的路徑 |
| `touch_mode` | `MaaTouch` | [觸控模式][touch-modes]，可用的值為 `MaaTouch`、`MiniTouch`、`ADB` 和 `MaaFwAdb` |
| `adb_lite` | `false` | 使用 MaaCore 內建的 ADB 客戶端代替 `adb` |
| `config` | 由裝置類型和系統決定 | MaaCore 的連線設定，通常不需要設定。可用的值為 MaaCore 資源中 `config.json` 的 `configName` |

#### MuMu / 雷電模擬器 (Windows)

`maa init` 會嘗試從 Windows 登錄檔偵測安裝目錄。按 Enter 接受偵測結果，或輸入其他目錄。選擇執行個體編號和是否啟用快速截圖即可，無需填寫 ADB 位址。

```toml
version = 2

[device]
type = "MuMu"
path = 'C:\Program Files\Netease\MuMu'
index = 0
lifecycle = "auto"
extras = true
```

將 `path` 設為模擬器安裝目錄，`index` 設為執行個體編號（預設為 0）。使用雷電時，改用 `type = "LDPlayer"`，並將 `path` 指向包含 `ldconsole.exe` 的目錄。請開啟本機 ADB 偵錯。

MuMu 和雷電都不接受 `address`。MuMu 由管理員程式提供 ADB 位址。雷電使用 `emulator-` 加上 `5554 + 2 × index`，例如 1 號執行個體使用 `emulator-5556`。雷電 9 和 14 的同號執行個體會使用相同的連接埠，請勿同時啟動。

啟動遊戲的任務依照 [Waydroid](#waydroid) 的 `lifecycle` 規則啟動和停止模擬器。`extras` 預設為 `true`，允許 MaaCore 測試模擬器的快速截圖介面並選擇最快的方式。設為 `false` 可停用截圖增強，不影響自動啟動。`adb_lite` 預設為 `false`。

#### Android Emulator

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
```

`AVD` 接受以下欄位，不支援 `ADB` 的其他欄位。

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `avd_name` | | 要啟動的虛擬裝置，`emulator -list-avds` 可以列出名稱。未設定時，只連線已經執行的模擬器 |
| `address` | 見上表 | `emulator-` 加主控台的連接埠。設定 `avd_name` 時，使用該連接埠啟動 |
| `lifecycle` | `auto` | 是否啟動和停止模擬器，可選值與 [Waydroid](#waydroid) 相同。只能與 `avd_name` 一起使用 |
| `window` | `false` | 由 maa-cli 啟動時是否顯示模擬器的視窗 |
| `gpu` | `host` | 由 maa-cli 啟動時的算繪方式，即模擬器的 `-gpu` 參數。`host` 使用顯示卡，顯示卡或驅動程式不支援時可以改為 `software`。Linux 上沒有 `DISPLAY` 時預設為 `auto`。該設定優先於虛擬裝置自己的設定 |
| `sdk_path` | 自動尋找 | Android SDK 的目錄。預設依序使用 `ANDROID_HOME`、Android Studio 的預設目錄和 `PATH` 中的 `adb`、`emulator`。ModAVD 填寫其根目錄下的 `sdk` |
| `extras` | `true` | 使用 ModAVDExtras 加速螢幕擷取和觸控。設為 `false` 時不尋找也不下載該函式庫 |
| `adb_lite` | `false` | 使用 MaaCore 內建的 ADB 客戶端代替 `adb` |

`maa device start` 和 `maa device stop` 也可以啟動和停止設定了 `avd_name` 的模擬器。

`window` 和 `gpu` 也需要設定 `avd_name`。如果模擬器已經執行，maa-cli 直接使用它，因此首次登入遊戲等需要視窗時，可以先自行啟動模擬器。

在沒有桌面的 Linux 上，`auto` 使用軟體算繪，CPU 使用率較高。要使用顯示卡，可以透過 `GALLIUM_DRIVER=zink xvfb-run -a` 執行 maa，需要安裝 Xvfb 和顯示卡的 Mesa 驅動程式。

啟用 `extras` 時，maa-cli 會先在 Android SDK 上一層目錄的 `extras/` 中尋找 ModAVD 內建的 [ModAVDExtras][modavd]。MaaCore（v6.23.0 起）透過此函式庫直接讀取模擬器畫面，並透過主控台觸控。模擬器啟用了 `GuestAngle` 功能時，使用此函式庫會使模擬器當機或截圖全黑，需要設定 `extras = false`。

在 Apple Silicon Mac、Windows x86-64 和 Linux x86-64（glibc 2.34 起）上，找不到內建的函式庫時，maa-cli 會使用資料目錄（`maa dir data`）下的 `modavd/v1.0.2/extras/`。首次需要時自動下載並驗證 SHA-256，`--dry-run` 不會下載。下載或驗證失敗時，maa-cli 會發出警告，改用較慢的 ADB 截圖，下次執行時重試。其他平台不會自動下載。

#### PlayCover

需要先按照 [PlayCover 支援文件][playcover-doc]安裝遊戲並啟用 MaaTools。遊戲視窗的標題列會顯示它的連接埠。

```toml
version = 2

[device]
type = "PlayCover"
address = "127.0.0.1:1717" # 預設值
screencap_mode = "Default" # 截圖方式，可用的值為 "Default"、"BGR" 和 "SCK"
```

`SCK` 使用 macOS 的 ScreenCaptureKit 截圖。`maa startup` 和[啟動遊戲](tasks.md#啟動和關閉遊戲)的自訂任務會自動開啟遊戲，其他任務要求遊戲已經開啟。

#### Waydroid

需要先按照 [Waydroid 支援文件][waydroid-doc]安裝並設定解析度。

```toml
version = 2

[device]
type = "Waydroid"
lifecycle = "auto"
```

`maa startup` 和[啟動遊戲](tasks.md#啟動和關閉遊戲)的自訂任務可以自動啟動 Waydroid，其他任務要求它已經執行。`lifecycle` 指定是否啟動和停止它：

| `lifecycle` | Waydroid 沒有執行時 | 任務檔案關閉遊戲時 |
| --- | --- | --- |
| `auto`（預設） | 啟動 | 如果由本次執行啟動，則停止 Waydroid，否則只關閉遊戲 |
| `keep` | 啟動 | 只關閉遊戲 |
| `manual` | 回報錯誤 | 只關閉遊戲 |

`maa device start` 和 `maa device stop` 可以手動啟動和停止 Waydroid，不受 `lifecycle` 影響。停止 Waydroid 時，遊戲隨之關閉。

### 客戶端

`client_type` 指定遊戲客戶端，預設為官服：

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "ADB"
```

| `client_type` | 客戶端 | 時區 | 切換帳號 | 上報 |
| --- | --- | --- | --- | --- |
| `Official` | 官服 | UTC+8 | 支援 | 支援 |
| `Bilibili` | B 服 | UTC+8 | 支援 | 支援 |
| `txwy` | 繁中服 | UTC+8 | 支援 | 不支援 |
| `YoStarEN` | 國際服 | UTC-7 | 不支援 | 支援 |
| `YoStarJP` | 日服 | UTC+9 | 不支援 | 支援 |
| `YoStarKR` | 韓服 | UTC+9 | 支援 | 支援 |

### 帳號

`account` 指定啟動遊戲時登入的帳號。沒有設定時，使用遊戲目前登入的帳號：

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

只能切換到裝置上已經登入過的帳號。`account` 是帳號名稱的一部分，例如手機號碼的最後四位，不能同時匹配多個帳號。純數字也需要加上引號。

需要依次登入多個帳號時，請在任務檔案中使用 [`sessions`](tasks.md#多個帳號)。

### 上報

將刷理智的掉落和公招的結果上報到[企鵝物流](https://penguin-stats.cn)和[一圖流](https://ark.yituliu.cn)，預設不上報：

```toml
version = 2

[device]
type = "MuMuPro"

[report.penguin]
enable = true
id = "12345678" # 使用者 ID，省略時匿名上報

[report.yituliu]
enable = true
```

### 其他選項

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

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `behavior.auto_reconnect` | `"once"` | 遊戲斷線後是否重新登入並繼續執行任務：`"never"`（從不）、`"once"`（每個帳號最多一次）或者 `"always"`（總是） |
| `behavior.deployment_with_pause` | `false` | 抄作業、保全派駐和集成戰略中，部署幹員時是否暫停遊戲 |
| `advanced.inference_engine` | `"cpu"` | 用於文字辨識的裝置：`"cpu"` 或者 GPU，例如 `"webgpu:0"`，數字是 GPU 的序號。在 Windows 上可以只寫序號，例如 `"0"`，此時使用 DirectML |
| `advanced.user_resource` | `false` | 是否載入[自訂資源](#自訂資源) |

只有本次執行登入過遊戲時，斷線後才能重新登入。因此，除 `maa startup` 外的預先定義任務以及 `start_game: false` 的自訂任務不會重新登入。

### 自訂資源

`$MAA_CONFIG_DIR/resource` 中的檔案會覆蓋 MaaCore 內建的同名資源，可以用來修改辨識和點選的行為。需要將 `advanced.user_resource` 設定為 `true`，或者使用命令列選項 `--user-resource` 啟用。

[emulator-ports]: https://maa.plus/docs/zh-tw/manual/connection.html#模擬器連接埠相關文件
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/zh-tw/manual/connection.html#觸控模式
[playcover-doc]: https://maa.plus/docs/zh-tw/manual/device/macos.html#✅-playcover-原生執行最流暢-🚀
[waydroid-doc]: https://maa.plus/docs/zh-tw/manual/device/linux.html#✅-waydroid
[example-config]: ../../crates/maa-cli/config_examples
[schema-dir]: ../../crates/maa-cli/schemas/
[profile-schema]: ../../crates/maa-cli/schemas/v2/profile.schema.json
[task-schema]: ../../crates/maa-cli/schemas/v2/task.schema.json
[cli-schema]: ../../crates/maa-cli/schemas/cli.schema.json
