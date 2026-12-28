# 從 0.7 升級

升級到 0.8 後，原來安裝的 MaaCore 和資源仍然可用。是否需要立即移轉設定，取決於你平時用哪些指令：

- **用 `maa run` 執行任務**：0.8 仍能讀取 0.7 的 v1 設定。舊 profile 和舊任務檔案可以繼續搭配使用，但不能和 v2 檔案混用。
- **直接執行 `maa fight` 等內建任務**：需要 v2 profile。可以[移轉舊設定](#移轉-v1-設定)，也可以用 `maa init <裝置類型>` [新增一份](02-quickstart.md#建立-profile)。

v2 支援依序登入多個帳號，並在執行任務前檢查設定。0.9 將不再支援 v1，請在升級到 0.9 前完成移轉。舊版用法見 [0.7.9 文件][v1-doc]。

## 不相容的變化

### 指令和指令稿

| 0.7 中的用法 | 0.8 中的變化 |
| --- | --- |
| `maa startup`、`maa closedown` 或 `maa fight` 的用戶端、帳號或回報參數 | 改在 [profile](03-profile.md#profile) 中設定 |
| `-a` 或 `--addr` | v1 和 v2 都已移除這兩個選項。v1 用 `connection.address`，v2 按[裝置類型](04-devices.md#連線位址)設定位址。指令稿和排程任務用 `-p <名稱>` 選擇 profile |
| `overlays/` 中的參數檔案 | 把仍需使用的參數寫進指令列或[自訂任務](06-tasks.md)，再移走原檔案。執行對應的內建任務時，如果舊檔案仍在，指令會顯示錯誤 |
| `maa init` | 現在用 `maa init <裝置類型>` 產生 TOML 格式的 v2 profile。要保留原來的 v1 設定，用 `--name` 指定新名稱 |
| `maa migrate wpf` | 產生的任務檔案是 v2 格式，需搭配 v2 profile |

### 安裝和更新

- **Linux 預先編譯版**需要 glibc 2.39 或更高版本。舊系統可以用 [Homebrew](01-install.md#套件管理員) 安裝或[從原始碼編譯](01-install.md#從原始碼編譯)。
- **從原始碼編譯**時，移除 `--features` 中的 `git2`、`vendored-openssl` 和 `vendored-libgit2`。內建 Git 現在始終啟用。
- **透過 SSH 更新資源**時，系統需要安裝 `ssh`。刪除舊設定中的 `passphrase`，改用 ssh-agent 或在終端機輸入密碼。
- **指令稿中引用安裝路徑**時，用 `maa dir library`、`maa dir resource` 和 `maa dir hot-update` 取得目前路徑。更新後，MaaCore 和資源所在的目錄可能會變。

首次更新時，0.8 會把 MaaCore 和資源裝到新目錄，保留舊檔案以便降版到 0.7。確認不再需要降版後，再執行 `maa cleanup` 清理舊檔案。

## 移轉 v1 設定

從 0.8.0-beta.2 起，已移除逐一轉換檔案的 `maa migrate v1` 指令。先用 `maa dir config` 找到設定目錄，再檢查指令稿、排程和常用指令，確認每個任務搭配哪一份 profile。保留原始檔案，另取新檔名存放 v2 設定。若只改副檔名，maa-cli [只會讀取其中一份](03-profile.md#檔案格式)。

### 兩個任務共用一份 v1 profile

以下範例中，`maa run daily` 和 `maa run jp` 使用同一台 ADB 裝置。前者使用陸服官方版，匿名向企鵝物流回報。後者使用日服，不回報。兩個任務都在已開啟的遊戲中執行，結束後保持遊戲開啟。

`profiles/default.yaml`

```yaml
connection:
  preset: ADB
  address: "127.0.0.1:5555"
```

`tasks/daily.yaml`

```yaml
client_type: Official
tasks:
  - type: Fight
    params:
      times: { default: 2 }
      report_to_penguin: true
    variants:
      - condition: { type: Weekday, weekdays: [Mon, Wed], timezone: Official }
        params: { stage: "1-7" }
      - condition: { type: Weekday, weekdays: [Tue, Thu], timezone: Official }
        params: { stage: CE-6 }
```

`tasks/jp.yaml`

```yaml
client_type: YoStarJP
tasks:
  - type: Fight
    params:
      stage: { alternatives: ["1-7", "1-8"], default_index: 1 }
      times: 1
```

### 依用戶端和回報設定拆分 profile

v2 把用戶端和回報設定移到 profile 中。為這兩組設定各建立一份 profile，執行時用 `-p` 選擇。即使用戶端相同，只要回報開關或 ID 不同，也要分開設定。若原本指定了帳號，請核對 [`account`](03-profile.md#帳號) 或 [`sessions`](06-tasks.md#多個帳號)，並設定 `start_game: true` 以啟用登入。

繁中服請設定 `client_type: txwy`。繁中服不支援回報，請略過 `report` 設定。

`profiles/cn.yaml`

```yaml
version: 2
client_type: Official
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
report:
  penguin: { enable: true }
```

`profiles/jp.yaml`

```yaml
version: 2
client_type: YoStarJP
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
```

### 改寫條件和提問

`daily` 只在遊戲日期的週一到週四執行。v1 沒有符合條件的 `variants` 時會跳過任務，v2 沒有符合條件的 `overrides` 時仍會按基本參數執行。因此先用 `if` 限定執行日期，再用 `overrides` 把週二、週四的關卡改成 CE-6。把次數從 `params` 移到 `inputs`，直接按 Enter 鍵仍為 2 次。

`tasks/daily-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    if: { weekdays: [Mon, Tue, Wed, Thu], timezone: Game }
    params: { stage: "1-7" }
    inputs:
      times: { default: 2 }
    overrides:
      - if: { weekdays: [Tue, Thu], timezone: Game }
        params: { stage: CE-6 }
```

如果原本用 `strategy: merge` 合併多個符合條件的項目，改用 `override_strategy: merge`，並保持原有順序。若不同條件下要問不同的問題，請拆成多個 `if` 條件互斥的任務。

`jp` 的關卡選項從 `alternatives` 改寫到 `options`。`default_index` 仍從 1 開始，固定次數留在 `params`。

`tasks/jp-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    params: { times: 1 }
    inputs:
      stage: { options: ["1-7", "1-8"], default_index: 1 }
```

### 比對試執行結果

在 0.8 中分別預覽新舊組合。以下指令用 `--batch` 選擇預設答案。沒有預設值或需要核對其他選項時，請移除 `--batch`，在終端機中輸入相同的答案。透過管線傳入答案時，v2 會自動進入批次模式，忽略管線輸入。

```bash
maa run daily --dry-run --batch -vv
maa run daily-v2 -p cn --dry-run --batch
maa run jp --dry-run --batch -vv
maa run jp-v2 -p jp --dry-run --batch
```

v1 需要先安裝 MaaCore 和資源。摘要中的 `Unstarted` 表示任務並未實際執行，參數請查看 `-vv` 輸出到標準錯誤的 `Adding task` 記錄。v2 會直接印出計畫。請依序核對任務、關卡、次數、用戶端和回報設定，無需逐行比對文字。預覽只反映當下的條件，記得分別檢查按基本參數執行、套用覆寫和跳過任務的情況。

`--dry-run` 不會連線到裝置，請另外核對觸控模式和斷線後重新登入的設定。上面的兩份新 profile 都明確指定了 `MiniTouch` 和 `auto_reconnect: always`。只有在 maa-cli 啟動遊戲時，斷線後才會自動重新登入，因此範例中設定了 `start_game: false` 的任務不會自動重新登入。確認無誤後，再更新指令稿和排程中的任務名稱與 `-p` 參數。

### 請 AI Agent 協助移轉

```text
請閱讀 https://github.com/MaaAssistantArknights/maa-cli/blob/v0.8.0-beta.2/docs/zh-TW/09-migration.md 協助我把 maa-cli 的 v1 設定移轉到 v2。先用 maa dir config 找到並閱讀整個設定目錄，檢查相關的指令稿和排程，列出實際使用的任務和 profile 組合。
保留所有原始檔案，另取新檔名儲存 v2 設定。遇到帳號、登入、回報或消耗理智藥、源石等資源的設定，先問我再決定。請勿在回覆中貼出完整帳號或回報 ID。
分別用 --dry-run -vv 預覽舊設定、用 --dry-run 預覽新設定，給出相同的答案，逐項比對任務和參數。列出差異、未檢查的條件和無法從預覽驗證的行為。不要實際執行任務，也不要修改指令稿或排程。
```

### v1 和 v2 的區別

| v1 | v2 |
| --- | --- |
| `variants` 決定任務參數，沒有符合的項目時跳過任務 | 用 [`if`](06-tasks.md#條件) 決定是否執行，用 [`overrides`](06-tasks.md#依條件修改參數) 修改參數 |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"], timezone = "Game" }`，不接受用戶端名稱 |
| `StartUp` 和 `CloseDown` 任務，或 `startup` 和 `closedown` | [`start_game` 和 `close_game`](06-tasks.md#啟動與關閉遊戲)，預設在任務開始前啟動遊戲、結束後關閉遊戲 |
| 需要互動輸入的參數寫在 `params` 中 | 改寫在 [`inputs`](06-tasks.md#執行時輸入參數) 中 |
| `StartUp` 的 `account_name` | profile 的 [`account`](03-profile.md#帳號) 或任務檔案的 [`sessions`](06-tasks.md#多個帳號) |
| `[connection]` 和 `preset` | [`[device]`](04-devices.md) 和 `type`。觸控模式在 `[device.controller]` 中設定，預設值取決於裝置類型 |
| `[resource]` 中的 `global_resource` 和 `platform_diff_resource` | 由 [`client_type`](03-profile.md#用戶端) 和裝置類型決定 |
| 每次斷線都重新登入 | [`behavior.auto_reconnect`](03-profile.md#斷線後重新登入) 預設為 `"once"`，每個帳號最多重新登入一次 |

v2 不再支援 `MaaFwAdb` 觸控模式。請改用 `MaaTouch`。如果原來使用 `MaaFwAdb` 加速模擬器截圖，請在 profile 中選擇[對應的模擬器類型](04-devices.md)。

## 移轉 `cli.toml` 中的資源設定

0.8 仍支援 `resource.backend` 和 `[resource.remote]`。如果改用新的 [`[resource.source]`](08-update.md#資源)，請同時刪除這兩項舊設定。兩種寫法不能混用。

例如，使用系統的 Git 下載資源：

```toml
[resource]
auto_update = true

[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

`libgit2` 後端已移除。舊設定如果指定了 `libgit2`，maa-cli 會自動改用內建的 `gix`。

## 移轉 WPF GUI 的任務

從 MAA 的 Windows 圖形介面匯出 `gui.json`，再將它轉換為 v2 任務檔案並匯入：

```bash
maa migrate wpf gui.json daily.yaml
maa import daily.yaml
```

如果 `gui.json` 包含多份設定，轉換時會提示你選擇。也可以在 `maa migrate wpf` 指令中加上 `--profile-name Default`，直接選擇名為 `Default` 的設定。

這項功能仍在試驗階段。首次執行前，請檢查以下幾項：

- **用戶端**：依指令提示，在 v2 profile 中設定與 GUI 一致的 [`client_type`](03-profile.md#用戶端)。
- **已停用的任務**：除已停用的「開始喚醒」外，其餘任務都會保留，停用狀態在 YAML 中寫作 `enable: false`。
- **活動關卡**：檔案中記錄的是轉換時查到的活動時間，之後不會自動更新。
- **自訂基建排班表**：檢查 `filename`。相對路徑以 `$MAA_CONFIG_DIR/infrast` 為基準，也可以在轉換時用 `--custom-schedule <檔案>` 指定排班檔。
- **黑流樹海刷開局**需要 `blackflow_start_animals` 和 `blackflow_start_rewards`。沒有指定動物或獎勵時，轉換結果會保留 `[]` 和 `0`。

最後，預覽匯入的任務：

```bash
maa run daily --dry-run
```

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/zh-TW/config.md
