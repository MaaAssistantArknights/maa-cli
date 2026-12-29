# 設定

Profile 決定連線到哪台裝置、登入哪個帳號，任務檔案決定執行哪些任務。換一台裝置執行同一份日常任務時，只需切換 profile。

## 設定目錄

在終端機執行 `maa dir config`，就能看到設定目錄的完整路徑。下文用 `$MAA_CONFIG_DIR` 表示這個目錄。要讓 maa-cli 從其他目錄讀取設定，請設定環境變數 `MAA_CONFIG_DIR`。

| 路徑 | 內容 |
| --- | --- |
| `profiles/` | [Profile](#profile)：連線到哪台裝置、啟動哪個用戶端、登入哪個帳號 |
| `tasks/` | [任務檔案](06-tasks.md)：執行哪些任務、按什麼順序執行，每個檔案對應一個自訂任務 |
| `cli.toml` | [更新設定](08-update.md#更新設定) |
| `infrast/`、`copilot/`、`ssscopilot/` 等 | 任務用到的檔案，例如自訂基建排班表和作業 |
| `resource/` | [自訂資源](#自訂資源) |

## Profile

執行 `maa init <裝置類型>` 時，maa-cli 會在 `profiles/` 下建立一份名為 `default` 的設定檔。裝置類型和對應的指令見[建立 profile](02-quickstart.md#建立-profile)。如果同名檔案已經存在，`maa init` 會顯示錯誤，原檔案不會被覆蓋。

### 在不同裝置上執行同一份任務

假設平時用模擬器執行 `daily`，今天想改用 Android 手機。保留原來的 `default`，用 `--name` 給手機另建一份 profile：

```bash
maa init Generic --name phone
```

[連接手機](04-devices.md#實機和其他-android-模擬器)後，用 `-p` 指定 profile 名稱，也就是不帶副檔名的檔名：

```bash
maa run daily -p phone
```

下次執行 `maa run daily` 時，不加 `-p` 就仍然使用 `default`。同一台裝置上裝了多個伺服器的用戶端，也可以為每個伺服器各建一份 profile。

### 用戶端

一份 profile 只需要 `version` 和 `[device]` 兩項。預設啟動陸服官方版（`Official`）；要啟動其他用戶端，用 `client_type` 指定伺服器。例如，以下這份設定在 Android 裝置上啟動日服：

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "Generic"
```

在 TOML 中，`client_type` 和 `account` 都要寫在第一個表頭（如 `[device]`）之前。寫在 `[device]` 以下就會變成裝置設定的一部分。

伺服器還決定了能否切換帳號、回報資料，以及 `timezone: Game` 時[遊戲時間](06-tasks.md#時區)使用哪個時區。任務檔案中的時間條件預設使用本機時間，與用戶端無關。

| `client_type` | 用戶端 | 時區 | 切換帳號 | 回報 |
| --- | --- | --- | --- | --- |
| `Official` | 陸服官方版 | UTC+8 | 支援 | 支援 |
| `Bilibili` | B 服 | UTC+8 | 支援 | 支援 |
| `txwy` | 繁中服 | UTC+8 | 支援 | 不支援 |
| `YoStarEN` | 國際服 | UTC-7 | 不支援 | 支援 |
| `YoStarJP` | 日服 | UTC+9 | 不支援 | 支援 |
| `YoStarKR` | 韓服 | UTC+9 | 支援 | 支援 |

### 帳號

預設沿用遊戲目前登入的帳號。要在啟動時切換帳號，先在這台裝置上手動登入一次目標帳號。maa-cli 只能從登入畫面已有的帳號中選擇，不會代你輸入密碼。

`account` 不必寫全，只要能唯一確定一個帳號即可。例如，登入畫面上只有一個手機號以 `1234` 結尾，就可以這樣寫：

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

即使帳號名稱全是數字，也要加引號。如果多個帳號名都包含 `1234`，請改用能區分它們的部分。

要在一次執行中依序登入幾個帳號，見[多個帳號](06-tasks.md#多個帳號)。

### 回報

**繁中服（`txwy`）不支援回報。** 以下設定僅適用於支援回報的伺服器。

預設不向第三方網站回報作戰掉落和公開招募結果。[企鵝物流](https://penguin-stats.cn)和[一圖流](https://ark.yituliu.cn)的回報開關相互獨立。

以下的設定會向兩個網站回報資料，其中企鵝物流使用指定的使用者 ID，一圖流採用匿名回報：

```toml
version = 2

[device]
type = "MuMuPro"

[report.penguin]
enable = true
id = "12345678"

[report.yituliu]
enable = true
```

`id` 填寫對應網站的使用者 ID。要匿名回報，省略該網站的 `id` 即可。

### 其他設定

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
| `behavior.auto_reconnect` | `"once"` | 遊戲斷線後是否[重新登入](#斷線後重新登入)並繼續執行任務 |
| `behavior.deployment_with_pause` | `false` | 自動戰鬥、保全派駐和集成戰略裡，部署幹員時是否暫停遊戲 |
| `advanced.inference_engine` | 由 MaaCore 選擇 | 文字辨識使用的裝置。`"cpu"` 表示使用 CPU，`"webgpu:0"` 表示透過 WebGPU 使用 0 號 GPU |
| `advanced.user_resource` | `false` | 是否載入[自訂資源](#自訂資源) |

在 Windows 上，也可以把 `inference_engine` 設為 `"0"`，透過 DirectML 使用 0 號 GPU。要選擇其他 GPU，替換編號即可。

### 斷線後重新登入

只有當 maa-cli 在本次執行中啟動了遊戲，斷線後才會自動重新登入。單獨執行 `maa fight` 等內建任務時，這項設定不生效。自訂任務如果設定了 `start_game: false`，也不會自動重新登入。

用 `[behavior]` 下的 `auto_reconnect` 限制嘗試次數：

| 可用值 | 斷線後的處理方式 |
| --- | --- |
| `"once"`（預設） | 每個帳號最多重新登入一次 |
| `"always"` | 每次斷線都重新登入 |
| `"never"` | 不重新登入 |

重新登入後，maa-cli 會繼續執行中斷的任務。刷理智、公開招募和集成戰略只執行剩餘次數。計算剩餘次數時，斷線時進行中的那場戰鬥也算一次。基建換班、復刻活動連戰等無法繼續的任務則記為失敗。

**理智藥用量或投資次數可能超過設定的上限。** 如果恰好在確認使用理智藥或確認投資時斷線，maa-cli 無法判斷這次操作是否成功。

## 自訂資源

> [!WARNING]
> 除非你清楚這些檔案會改變 MaaCore 的哪些行為，否則不要啟用自訂資源。
>
> MaaCore 的資源不只是用來辨識畫面的圖片。許多任務的執行流程也寫在資源檔案裡，用的是 MaaCore 自己的領域專用語言（DSL）。替換這些檔案可能改變 MaaCore 辨識哪些畫面、點選什麼位置，以及接下來執行哪些操作。

自訂資源預設關閉。要替換某個資源檔案，請將修改後的版本放在 `$MAA_CONFIG_DIR/resource` 下，不必改動 MaaCore 內附的檔案。啟用後，MaaCore 會優先使用你提供的同名檔案。

- 只在本次執行中啟用：在指令末尾加上 `--user-resource`。
- 每次使用某份 profile 時都啟用：在這份 profile 的 `[advanced]` 下設定 `user_resource = true`。

使用[背景服務](07-background.md#背景服務)時，修改資源後要重新啟動服務，改動才會立即生效：系統服務執行 `maa daemon restart`，手動啟動的服務按 `Ctrl+C` 結束後重新執行 `maa daemon serve`。

## 檔案格式

本指南用 TOML 寫 profile，用 YAML 寫任務檔案。兩者都可以改用 TOML、YAML 或 JSON，maa-cli 根據副檔名辨識格式。完整寫法見[帶註解的設定範例][example-config]。

新增 profile 或任務檔案時，請註明格式版本。TOML 寫作 `version = 2`，YAML 寫作 `version: 2`。沒有版本號碼的檔案會按 0.7 使用的 v1 格式處理，見[移轉 v1 設定](09-migration.md#移轉-v1-設定)。

同一目錄下，檔名相同、副檔名不同的設定只會讀取一份。尋找順序為 `.json`、`.yaml`、`.yml`、`.toml`。例如，同時存在 `daily.json` 和 `daily.yaml` 時，`maa run daily` 只讀取 `daily.json`。用 `maa convert` 轉換格式後，請將原檔案移出該目錄。

任務名稱和 profile 名稱可以包含點，例如 `daily.alt.yaml` 的任務名稱是 `daily.alt`。若要指定檔案，可以寫完整檔名，例如 `maa run daily.yaml`。

### 編輯器自動完成

支援 [JSON Schema](https://json-schema.org/) 的編輯器可以自動補齊設定項，檢查名稱和可用值。`maa init` 建立的 profile 已經包含 Schema 網址，可以直接自動完成。

其他 profile 在檔案開頭新增 `"$schema"` 欄位：

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/profile.schema.json"
```

任務檔案在 YAML 第一行用註解指定 Schema：

```yaml
# yaml-language-server: $schema=https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/task.schema.json
```

`cli.toml` 在最外層（第一個表頭之前）新增 `"$schema"` 欄位：

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/cli.schema.json"
```

[example-config]: ../../examples
