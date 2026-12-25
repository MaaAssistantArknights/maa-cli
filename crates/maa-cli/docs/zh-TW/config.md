# 設定

::: important Translation Required
This page is outdated and maybe still in Simplified Chinese. Translation is needed.
:::

## 設定目錄

maa-cli 的設定檔案位於設定目錄中。設定目錄的路徑可以透過 `maa dir config` 取得，也可以透過環境變數 `MAA_CONFIG_DIR` 更改。下文用 `$MAA_CONFIG_DIR` 表示設定目錄，其中的主要內容如下：

| 路徑 | 內容 |
| --- | --- |
| `profiles/` | [Profile](#profile)，包括遊戲客戶端、連線方式和上報設定 |
| `tasks/` | [自訂任務](#自訂任務) |
| `cli.toml` | [CLI 相關設定](#cli-相关配置)，包括 MaaCore、資源和 maa-cli 的更新方式 |
| `infrast/`、`copilot/`、`ssscopilot/` 等 | 任務使用的檔案，例如自訂基建計劃和作業 |
| `resource/` | 使用者自訂的 MaaCore 資源 |

所有的設定檔案都可以使用 TOML，YAML 或者 JSON 格式，由副檔名決定。下面的例子中，profile 使用 TOML，任務檔案使用 YAML。你可以使用 `maa convert` 轉換檔案的格式。

Profile 和任務檔案需要寫明 `version = 2`。沒有寫 `version` 的檔案使用舊的 v1 格式，參見 [0.7.9 的文件][v1-doc]。v1 格式的檔案仍然可以用 `maa run` 執行，但 0.9 將不再支援，請參考[遷移 v1 設定](usage.md#遷移-v1-設定)轉換它們。

## Profile

Profile 描述一台裝置以及其中的遊戲客戶端，位於 `$MAA_CONFIG_DIR/profiles` 目錄中。你可以透過 `-p` 或者 `--profile` 選項指定 profile 的名字，不指定時使用 `default`。`maa init` 可以互動式地建立 profile。

一個 profile 至少需要包含版本和連線方式：

```toml
version = 2

[connection]
type = "MuMuPro"
```

以 `ADB` 連線方式為例，所有的欄位如下：

```toml
version = 2
client_type = "Official" # 遊戲客戶端，預設為 "Official"
account = "1234"         # 需要登入的帳號，可選

[connection]
type = "ADB"               # 連線方式
address = "127.0.0.1:5555" # 裝置的地址
adb_path = "adb"           # adb 執行檔的路徑
touch_mode = "MaaTouch"    # 觸控模式，預設為 "MaaTouch"
adb_lite = false           # 是否使用 ADB Lite，預設為 false
config = "General"         # MaaCore 的連線設定，通常不需要設定

[behavior]
auto_reconnect = "once"       # 遊戲斷線後是否重新登入，預設為 "once"
deployment_with_pause = false # 是否在部署幹員時暫停遊戲，預設為 false

[advanced]
inference_engine = "cpu" # 用於文字辨識的裝置，預設為 CPU
user_resource = false    # 是否載入使用者自訂的資源，預設為 false

[report.penguin] # 上報到企鵝物流
enable = true
id = "12345678"  # 使用者 ID，可選

[report.yituliu] # 上報到一圖流
enable = true
id = "12345678"  # 使用者 ID，可選
```

### 客戶端和帳號

`client_type` 決定 MaaCore 載入的資源、上報時使用的伺服器以及[條件](#任務條件)中的遊戲時間：

| `client_type` | 客戶端 | 伺服器的時區 | 切換帳號 | 上報 |
| --- | --- | --- | --- | --- |
| `Official` | 官服 | UTC+8 | 支援 | 支援 |
| `Bilibili` | B 服 | UTC+8 | 支援 | 支援 |
| `txwy` | 繁中服 | UTC+8 | 支援 | 不支援 |
| `YoStarEN` | 國際服 | UTC-7 | 不支援 | 支援 |
| `YoStarJP` | 日服 | UTC+9 | 不支援 | 支援 |
| `YoStarKR` | 韓服 | UTC+9 | 支援 | 支援 |

設定 `account` 後，啟動遊戲時會切換到對應的帳號，否則使用遊戲目前登入的帳號。`account` 是登入名的一部分，例如手機號的最後四位，需要能在裝置上所有已登入的帳號中唯一確定一個帳號。只能切換到裝置上已經登入過的帳號。帳號是字串，因此純數字也需要加上引號。

### 連線方式

`connection.type` 指定連線方式：

| `type` | 裝置 | `address` 的預設值 |
| --- | --- | --- |
| `ADB` | 可以透過 ADB 連線的任意裝置 | 唯一線上的裝置 |
| `MuMuPro` | macOS 上的 MuMu 模擬器 Pro | `127.0.0.1:16384` |
| `Androws` | Windows 上的騰訊應用寶 | `127.0.0.1:5555` |
| `Waydroid` | Linux 上的 Waydroid | 執行時自動取得，不能設定 |
| `PlayCover` | macOS 上透過 PlayCover 執行的 iOS 客戶端 | `127.0.0.1:1717` |

除 `PlayCover` 外，這些連線方式都透過 ADB 連線裝置，接受以下欄位：

- `address`：裝置的地址或者序列號，例如 `127.0.0.1:5555` 或者 `emulator-5554`。常用模擬器的連接埠參見[模擬器連接埠][emulator-ports]。連線方式為 `ADB` 時可以省略，此時必須恰好有一台裝置線上。命令列選項 `-a` 或者 `--addr` 會覆蓋這個欄位。
- `adb_path`：`adb` 執行檔的路徑。`MuMuPro` 和 `Androws` 預設使用模擬器內建的 `adb`，其他連線方式預設使用環境變數 `PATH` 中的 `adb`。
- `touch_mode`：觸控模式，可用的值為 `MaaTouch`，`MiniTouch`，`ADB` 和 `MaaFwAdb`，它們的區別參見[觸控模式][touch-modes]。`MaaFwAdb` 使用 MaaFramework 的 ADB 控制器。
- `adb_lite`：是否使用 MaaCore 內建的 ADB 客戶端代替 `adb` 執行檔。
- `config`：MaaCore 的連線設定，可用的值為 MaaCore 資源中 `config.json` 的 `configName`。`Waydroid` 和 `Androws` 有各自的預設值，其他連線方式在 Linux 上預設為 `CompatPOSIXShell`，在 macOS 上預設為 `CompatMac`，在 Windows 上預設為 `General`。

#### Waydroid

Waydroid 的會話可以由 maa-cli 啟動和停止，`lifecycle` 指定管理方式：

```toml
[connection]
type = "Waydroid"
lifecycle = "auto"
```

| `lifecycle` | Waydroid 沒有執行時 | 任務檔案設定 `close_game: true` 時 |
| --- | --- | --- |
| `auto`（預設） | 啟動 | 如果由本次執行啟動，則停止 Waydroid，否則只關閉遊戲 |
| `managed` | 啟動 | 停止 Waydroid |
| `keep` | 啟動 | 只關閉遊戲 |
| `manual` | 報錯 | 只關閉遊戲 |

`close_game` 為 `false` 時，遊戲和 Waydroid 都會保持執行。除 `maa startup` 外，[預先定義任務](usage.md#预定义任务)不會啟動 Waydroid。Waydroid 的安裝和設定參見 [Waydroid 支援文件][waydroid-doc]。

#### PlayCover

```toml
[connection]
type = "PlayCover"
address = "127.0.0.1:1717" # MaaTools 的地址，顯示在遊戲視窗的標題列中
screencap_mode = "Default" # 截圖方式，預設為 "Default"
```

執行自訂任務時，如果遊戲沒有執行，maa-cli 會自動開啟遊戲。`screencap_mode` 可以設定為 `Default`，`BGR` 或者 `SCK`，其中 `SCK` 使用 macOS 的 ScreenCaptureKit。PlayCover 的安裝和設定參見 [PlayCover 支援文件][playcover-doc]。

### 其他選項

- `behavior.auto_reconnect`：遊戲與伺服器斷開連線後是否重新登入並繼續執行任務，可用的值為 `never`（從不），`once`（每個帳號最多一次）和 `always`（總是）。只有本次執行登入過遊戲時才能重新登入，即 `start_game` 為 `true` 或者任務中包含 `StartUp`。命令列選項 `--no-auto-reconnect` 等同於 `never`。
- `behavior.deployment_with_pause`：是否在部署幹員時暫停遊戲，用於抄作業、保全派駐和集成戰略。
- `advanced.inference_engine`：`cpu` 或者 GPU，例如 `webgpu:0`，其中的數字是 GPU 的序號。在 Windows 上可以只寫序號，例如 `"0"`，此時使用 DirectML。
- `advanced.user_resource`：是否載入 `$MAA_CONFIG_DIR/resource` 中的資源。其中的同名資源會覆蓋 MaaCore 內建的資源。命令列選項 `--user-resource` 可以暫時啟用。

### 上報

`report.penguin` 和 `report.yituliu` 分別將戰鬥的掉落和公招的結果上報到企鵝物流和一圖流。預設不上報，需要將 `enable` 設定為 `true`。沒有設定 `id` 時匿名上報。

## 自訂任務

每一個自訂任務是 `$MAA_CONFIG_DIR/tasks` 目錄中的一個檔案，可以透過 `maa run <task>` 執行，其中 `<task>` 是不包括副檔名的檔名。

### 基本結構

```yaml
version: 2
start_game: true  # 是否在執行任務前啟動遊戲並登入，預設為 true
close_game: false # 是否在執行所有任務後關閉遊戲，預設為 false

tasks:
  - type: Fight      # 任務的型別
    name: 刷理智     # 任務的名字，可選，預設為任務型別
    params:          # 任務的參數
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [招聘許可, 龍門幣]
  - type: Award
```

`tasks` 中的任務依次執行。任務的型別和參數參見 [MAA 整合文件][task-types]，此外：

- 客戶端、帳號和上報由 profile 決定，因此任務的參數中不能包含 `client_type`，`account_name`，`server`，`report_to_penguin`，`penguin_id`，`report_to_yituliu` 和 `yituliu_id`。
- 參數值的型別錯誤時會報錯。參數名未知時只會警告，參數仍然會傳給 MaaCore。
- 參數 `enable` 為 `false` 的任務會被跳過。
- 參數 `filename` 為相對路徑時，相對於 `$MAA_CONFIG_DIR` 中以任務型別的小寫形式命名的子目錄。例如，自訂基建計劃檔案相對於 `$MAA_CONFIG_DIR/infrast`，保全派駐的作業檔案相對於 `$MAA_CONFIG_DIR/ssscopilot`。這些檔案由 MaaCore 讀取，必須是 JSON 格式。

### 啟動和關閉遊戲

`start_game` 為 `true` 時，第一個任務執行前會先啟動遊戲，並切換到 profile 中的帳號。`close_game` 為 `true` 時，所有任務執行後會關閉遊戲。所有任務都被跳過時，遊戲不會啟動。

如果需要自行決定啟動或者關閉遊戲的時機，可以關閉對應的選項，並在 `tasks` 中加入 `StartUp` 或者 `CloseDown` 任務。如果 `start_game` 為 `false` 且沒有 `StartUp` 任務，其他任務會直接操作目前的遊戲，不會切換帳號。

### 任務條件

任務的 `if` 欄位指定執行這個任務的條件。例如，下面的任務只在每天的 16:00 到 24:00 執行：

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

支援的條件如下：

| 條件 | 例子 |
| --- | --- |
| 一週中的某些天 | `weekdays: [Mon, Wed, Fri]` |
| 自訂週期中的某一天 | `{ divisor: 3, remainder: 1 }` |
| 一天中的某個時間段 | `{ time_from: "16:00", time_until: "23:00" }` |
| 某個日期範圍 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| 目前是否有開放的活動 | `on_side_story: true` |
| 所有條件都成立 | `all: [{ weekdays: [Mon] }, { on_side_story: false }]` |
| 任意一個條件成立 | `any: [{ weekdays: [Mon] }, { on_side_story: true }]` |
| 條件不成立 | `not: { weekdays: [Sat, Sun] }` |

- 每個條件只能是其中的一種，需要多種時使用 `all` 或者 `any` 組合。
- 時間段和日期範圍包括開始的時間，不包括結束的時間，兩者可以省略其中之一。時間段預設從 00:00 開始，到 24:00 結束。`time_from` 晚於 `time_until` 時，時間段跨越零點。
- `divisor` 是週期的天數，`remainder` 是這一天的序號除以 `divisor` 的餘數，預設為 0。0001-01-01 的序號為 1。當天的餘數可以透過 `maa remainder <divisor> --timezone=<timezone>` 取得，使用遊戲時間時，官服、B 服和繁中服的 `<timezone>` 為 4，日服和韓服為 5，國際服為 -11。
- `on_side_story` 使用資源熱更新下載的活動資訊，可以透過 `maa activity` 檢視目前開放的活動。沒有活動資訊時會報錯，此時需要執行 `maa hot-update`。

**時區**：預設使用遊戲時間，即客戶端對應的伺服器的時間，並且每天從 04:00 開始。例如，官服星期二的 03:00 仍然屬於星期一。日期和時間相關的條件可以用 `timezone` 指定其他時區，可用的值為表示本地時區的 `Local`，或者與 UTC 相差的小時數，例如 `{ weekdays: [Tue], timezone: 8 }`。指定時區後，每天從 00:00 開始。

所有條件都根據執行開始的時間判斷，執行任務的過程中不會重新判斷。

### 按條件修改參數

如果需要在不同條件下使用不同的參數，可以使用 `overrides`：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      # 有活動時，刷目前或者上次的關卡
      - if: { on_side_story: true }
        params: { stage: "" }
      # 沒有活動的週二、週四和週六，刷 CE-6
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
```

預設情況下，只有第一個滿足條件的覆蓋項會生效，其中的參數會合併到任務的參數中。物件會逐層合併，例如 `drops`，其他型別的值會被替換，包括陣列。沒有滿足條件的覆蓋項時，任務使用原來的參數執行。如果需要跳過任務，請使用任務的 `if`。

將 `override_strategy` 設定為 `merge`（預設為 `first`）後，所有滿足條件的覆蓋項依次生效，後面的參數覆蓋前面的參數。下面的例子在週末使用一天內過期的理智藥，週六刷 CE-6，週日刷 1-7：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
      # medicine 限制使用的數量，medicine_expire_days 限制理智藥的過期時間
      - if: { weekdays: [Sat, Sun] }
        params: { medicine: 1000, medicine_expire_days: 1 }
```

maa-cli 不會讀取自訂基建計劃中的時間段，因此需要透過條件選擇 `plan_index`。下面的例子每兩天換六次班：

```yaml
version: 2
tasks:
  - type: Infrast
    name: 基建換班（兩天六班）
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # 位於 `$MAA_CONFIG_DIR/infrast` 中
    overrides:
      # 第一天的 04:00 - 12:00，12:00 - 20:00 和 20:00 - 04:00
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 2 }
      # 第二天
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 5 }
```

使用遊戲時間時，每天從 04:00 開始，因此 20:00 到第二天 04:00 的班次屬於同一天。

### 使用者輸入

如果需要在執行時輸入一些參數，例如關卡，可以將它們寫在 `inputs` 中：

```yaml
version: 2
tasks:
  - type: Fight
    params: { series: 0 }
    inputs:
      # 選擇一個關卡
      stage:
        id: stage               # 用於提前回答，可選
        description: 要刷的關卡 # 描述，可選，預設為參數名
        options:                # 可選項，可以是一個值，也可以同時包含值和描述
          - "1-7"
          - { value: CE-6, description: 龍門幣 }
        default_index: 1        # 預設選項的序號，從 1 開始，可選
        allow_custom: true      # 是否允許輸入其他值，預設為 false
      # 輸入一個整數
      medicine:
        id: medicine
        type: int               # 值的型別，可用的值為 bool，int，float 和 string
        default: 0              # 預設值，可選
```

- 鍵是參數名，同一個參數不能同時出現在 `params` 和 `inputs` 中。
- `type` 可以根據 `default` 或者 `options` 推斷時，可以省略。不支援輸入陣列和物件。
- 直接按回車會使用預設值，沒有預設值時會重新提示輸入。使用 `--batch` 選項，或者不在終端機中執行時，不會提示輸入，而是使用預設值，沒有預設值時會報錯。
- 設定了 `id` 的輸入可以提前回答，例如 `maa run daily -S stage=1-7 -S medicine=3`。

覆蓋項也可以包含 `inputs`，其中只需要寫出需要修改的欄位。寫在覆蓋項的 `params` 中的參數不再需要輸入：

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # 有活動時不需要選擇關卡
      - if: { on_side_story: true }
        params: { stage: "" }
      # 週日預設使用 5 個理智藥
      - if: { weekdays: [Sun] }
        inputs: { medicine: { default: 5 } }
```

### 多個帳號

`sessions` 列出多個帳號，它們依次登入並執行任務：

```yaml
version: 2
close_game: true

tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }

sessions:
  - account: "1234"
  # 透過 id 提前回答輸入
  - account: "5678"
    set: { stage: CE-6, medicine: 3 }
  # 使用自己的任務
  - account: "9012"
    tasks:
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- 包含 `tasks` 的帳號執行自己的任務，其他帳號執行頂層的 `tasks`。如果所有帳號都包含 `tasks`，頂層的 `tasks` 可以省略。
- 命令列選項 `-S` 對所有帳號生效，優先於 `set`。沒有提前回答的輸入會對每個帳號分別提示。
- 所有帳號使用同一個 profile，但不使用其中的 `account`。不同的客戶端，例如官服和 B 服，需要使用不同的 profile 分別執行。
- 某個帳號的任務全部被跳過時，不會登入這個帳號。某個帳號登入失敗時，跳過它的任務並繼續下一個帳號。
- `start_game` 為 `false` 時，每個帳號執行的第一個任務必須是 `StartUp`。

## CLI 相关配置

CLI 相关的配置需要放在 `$MAA_CONFIG_DIR/cli.toml` 中。目前其包含的配置如下：

```toml
# MaaCore 安装和更新相关配置
[core]
channel = "Stable" # 更新通道，可选值为 "Alpha"，"Beta" "Stable"，默认为 "Stable"
test_time = 0    # 用于测试镜像速度的时间，0 表示不测试，默认为 3
# 查询 MaaCore 最新版本的 api 地址，留空表示使用默认地址
api_url = "https://github.com/MaaAssistantArknights/MaaRelease/raw/main/MaaAssistantArknights/api/version/"

# 配置是否安装 MaaCore 对应的组件，不推荐使用，分开安装可能会导致版本不一致，从而导致一些问题，该选项可能在未来的版本中移除
[core.components]
library = true  # 是否安装 MaaCore 的库，默认为 true
resource = true # 是否安装 MaaCore 的资源，默认为 true

# CLI 更新相关配置
[cli]
channel = "Stable" # 更新通道，可选值为 "Nightly"，"Beta" "Stable"，默认为 "Stable"
# 查询 maa-cli 最新版本的 api 地址，留空表示使用默认地址
api_url = "https://github.com/MaaAssistantArknights/maa-cli/raw/version/"
# 下载预编译二进制文件的地址，留空表示使用默认地址
download_url = "https://github.com/MaaAssistantArknights/maa-cli/releases/download/"

# 配置是否安装 maa-cli 对应的组件
[cli.components]
binary = true # 是否安装 maa-cli 的二进制文件，默认为 true

# 资源热更新相关配置
[resource]
auto_update = true  # 是否在每次运行任务时自动更新资源，默认为 false
warn_on_update_failure = true # 是否在更新失败时发出警告而不是直接报错
backend = "git" # 资源热更新后端，可选值为 "git"（系统中的 `git` 命令）或者 "gix"（内置实现），默认为 "git"

# 资源热更新远程仓库相关配置
[resource.remote]
# 远程资源仓库的 URL，留空以使用默认 URL
# GitHub 仓库支持 HTTPS 和 SSH 两种协议访问，建议使用 HTTPS 协议，因为通常情况下不需要额外配置
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
# url = "git@github.com:MaaAssistantArknights/MaaResource.git"
# 使用 SSH 协议时，`ssh` 会使用默认密钥和 ssh-agent 中的密钥，要使用其他密钥，需要指定密钥的路径
# ssh_key = "~/.ssh/id_ed25519"
# 如果密钥受密码保护，`ssh` 会在终端中询问密码；无人值守时，请使用 ssh-agent 来管理密钥
```

**注意事项**：

- MaaCore 的更新通道中 `Alpha` 只在 Windows 上可用；
- 由于 CLI 默认的 API 链接和下载链接都是 GitHub 的链接，因此在国内可能会有一些问题，你可以通过配置 `api_url` 和 `download_url` 来使用镜像。
- 即使启动了资源热更新，你依然需要安装 MaaCore 的资源，因为资源热更新并不包含所有的资源文件，只是包含部分可更新的资源文件，基础资源文件仍然需要安装。
- 资源热更新是通过 Git 来拉取远程仓库，如果后端设置为 `git`，但是没有安装 `git` 命令行工具，那么 maa-cli 会改用内置的 `gix` 后端。旧的后端 `libgit2` 已被 `gix` 取代，配置中的 `libgit2` 等同于 `gix`。
- 使用 SSH 协议时，两种后端都需要 `ssh` 命令。maa-cli 不能将配置文件中的密码 `passphrase` 传递给 `ssh`，如果你的 SSH 私钥受密码保护，请使用 ssh-agent 来管理你的密钥，或者在终端中输入密码。
- `cdk = true`（MirrorChyan）供手動輸入。maa-cli 會在控制終端機隱藏輸入，不再從管線或重新導向的標準輸入讀取憑證。使用 `--batch` 或沒有控制終端機時，互動式讀取會失敗。自動化腳本請使用 `env` 或 `cmd`。
- 修改远程仓库的 `url` 或 `branch` 后，新的设置会在下次更新时生效。
- 每次更新都会将资源写入新的目录，不会影响正在运行的任务，旧的目录会在之后的更新中自动删除。当前资源所在的目录可以通过 `maa dir hot-update` 获取。
- 0.7 及之前的版本安装的资源会继续使用，直到下次更新。更新后，你可以手动删除数据目录（`maa dir data`）中的 `MaaResource` 和 `MirrorChyan`。

## 參考設定

- [範例設定][example-config]
- [自用設定][wangl-cc-dotfiles]

## JSON Schema

你可以在 [`schemas` 目錄][schema-dir] 中找到 maa-cli 的 JSON Schema 檔案，你可以使用這些檔案來驗證你的設定檔案，或者在編輯器中取得自動補全：

- Profile 的 JSON Schema 檔案為 [`v2/profile.schema.json`][profile-v2-schema]；
- 任務檔案的 JSON Schema 檔案為 [`v2/task.schema.json`][task-v2-schema]；
- CLI 設定的 JSON Schema 檔案為 [`cli.schema.json`][cli-schema]；
- v1 格式的 profile 和任務檔案使用 [`asst.schema.json`][asst-schema] 和 [`task.schema.json`][task-schema]。

編輯器透過檔案中的 `$schema` 找到對應的 JSON Schema，它的值可以是路徑或者 URL。在 TOML 和 JSON 檔案中，`$schema` 是一個欄位；在 YAML 檔案中，使用註解 `# yaml-language-server: $schema=<路徑或 URL>`。

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/zh-TW/config.md
[task-types]: https://maa.plus/docs/zh-tw/protocol/integration.html#任務類型一覽
[emulator-ports]: https://maa.plus/docs/zh-tw/manual/connection.html#模擬器連接埠相關文件
[touch-modes]: https://maa.plus/docs/zh-tw/manual/connection.html#觸控模式
[playcover-doc]: https://maa.plus/docs/zh-tw/manual/device/macos.html#✅-playcover-原生執行最流暢-🚀
[waydroid-doc]: https://maa.plus/docs/zh-tw/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[wangl-cc-dotfiles]: https://github.com/wangl-cc/dotfiles/tree/main/home/dot_config/maa
[schema-dir]: ../../schemas/
[task-schema]: ../../schemas/task.schema.json
[asst-schema]: ../../schemas/asst.schema.json
[cli-schema]: ../../schemas/cli.schema.json
[profile-v2-schema]: ../../schemas/v2/profile.schema.json
[task-v2-schema]: ../../schemas/v2/task.schema.json
