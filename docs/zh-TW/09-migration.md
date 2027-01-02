# 從 0.7 升級

如果之前用 `maa install` 安裝 MaaCore，升級到 0.8 後請重新執行 `maa install`，安裝 MaaCore 和資源。如果 MaaCore 由套件管理員安裝，只需執行 `maa hot-update` 下載資源。

是否需要立即移轉設定，取決於你平時用哪些指令。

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

macOS 和 Windows 的預設目錄已變更，Linux 和自訂路徑不受影響。如果 maa-cli 提示在舊目錄中找到設定，請依照提示將設定複製到新目錄。複製完成前，排程任務會執行失敗。

- **Linux 預先編譯版**需要 glibc 2.39 或更高版本。舊系統可以用 [Homebrew](01-install.md#套件管理員) 安裝或[從原始碼編譯](01-install.md#從原始碼編譯)。
- **從原始碼編譯**時，移除 `--features` 中的 `git2`。內建 Git 現在始終啟用。
- **透過 SSH 更新資源**時，系統需要安裝 `ssh`。刪除舊設定中的 `passphrase`，改用 ssh-agent 或在終端機輸入密碼。
- **指令稿中引用安裝路徑**時，用 `maa dir library`、`maa dir resource` 和 `maa dir hot-update` 取得目前路徑。更新後，MaaCore 和資源所在的目錄可能會變。

0.8 使用新的安裝目錄。確認不再需要降版到 0.7 後，可執行 `maa cleanup` 清理舊檔案。

## 移轉 v1 設定

用 `maa dir config` 找到設定目錄。保留原始檔案，為新檔案取不同的名稱。新的 profile 和任務檔案都要在最上層寫 `version: 2`（TOML 用 `version = 2`）。

### 寫入 [profile](03-profile.md)（`profiles/`）

| v1 中的位置 | v2 profile |
| --- | --- |
| `connection.preset` | `device.type`。一般 ADB 連線用 `Generic`，其他預設見[裝置](04-devices.md) |
| `connection.address`、`connection.adb_path` | `device.address`、`device.adb_path`。自動取得位址時省略 `address` |
| `connection.config` | `device.controller.config` |
| `instance_options.touch_mode` | `device.controller.touch_mode`。`MacPlayTools` 改用 `device.type = "PlayCover"`，省略 `touch_mode` |
| `instance_options.adb_lite_enabled` | `device.controller.adb_lite` |
| `instance_options.kill_adb_on_exit` | 刪除，v2 沒有對應設定 |
| `instance_options.deployment_with_pause` | `behavior.deployment_with_pause` |
| `resource.global_resource`、`resource.platform_diff_resource` | 刪除，由 `client_type` 和 `device.type` 決定 |
| `resource.user_resource` | `advanced.user_resource` |
| `static_options.cpu_ocr`、`static_options.gpu_ocr` | `advanced.inference_engine`。CPU 用 `"cpu"`，GPU 選擇器寫成字串，如 `"webgpu:0"` |
| `behavior.auto_reconnect` | `true` 改為 `"always"`，`false` 改為 `"never"`。省略時從每次重新登入改為[每個帳號最多一次](03-profile.md#斷線後重新登入) |
| 任務檔案中的 `client_type` 或 `params.client_type` | `client_type`。刪除任務中的 `params.server`，回報伺服器由用戶端決定 |
| `StartUp` 的 `params.account_name` | [`account`](03-profile.md#帳號)。多個帳號改在任務檔案的 [`sessions`](06-tasks.md#多個帳號) 中分別寫 `account`，並啟用 `start_game` |
| `params.report_to_penguin`、`params.penguin_id` | `report.penguin.enable`、`report.penguin.id` |
| `params.report_to_yituliu`、`params.yituliu_id` | `report.yituliu.enable`、`report.yituliu.id` |

使用 ADB 控制器時，設定 `device.controller.type` 為 `ADB`。用戶端、[回報](03-profile.md#回報)開關或 ID 不同時，請分別建立 profile，用 `-p` 選擇。

繁中服請設定 `client_type: txwy`。繁中服不支援回報，請略過 `report` 設定。

v2 不再支援 `MaaFwAdb` 觸控模式。請改用 `MaaTouch`。如果原來使用 `MaaFwAdb` 加速模擬器截圖，請在 profile 中選擇[對應的模擬器類型](04-devices.md)。

### 寫入[任務檔案](06-tasks.md)（`tasks/`）

| v1 中的位置 | v2 任務檔案 |
| --- | --- |
| `StartUp` 和 `CloseDown` 任務，或 `startup` 和 `closedown` | 刪除這兩類任務，改在檔案最上層設定 `start_game` 和 `close_game`。兩者預設都是 `true`，原本不啟動或不關閉遊戲的要明確設為 `false` |
| 任務的 `type` | 請依照任務類型的標準寫法調整大小寫。例如，將 `fight` 或 `FIGHT` 改為 `Fight`，將 `ssscopilot` 改為 `SSSCopilot` |
| `params` | 檢查參數名稱及大小寫，刪除該任務不支援的參數。固定值留在 `params`。需要提問的參數移到同一層的 [`inputs`](06-tasks.md#執行時輸入參數)，同一參數只寫一處 |
| `alternatives` | 改為 `options`。`default_index` 仍從 1 開始，原本省略且想預設選第一項的要寫 `default_index: 1` |
| `deps` | 刪除 `deps`。v2 無法依其他參數的回答決定是否提問，請將不同選項分開設定。 |
| `variants` | 只有一個分支時，把條件寫在任務的 [`if`](06-tasks.md#條件)，參數併入 `params`。多個分支用 [`overrides`](06-tasks.md#依條件修改參數)，每項寫 `if` 和 `params` |
| `strategy` | `override_strategy` (`first` / `merge`) |

如果你已在使用 v2，請刪除 `inputs` 各項中的 `type`，保留任務本身的 `type`。例如，將 `times: { type: int }` 改為 `times: {}`。

**請注意略過任務的條件。** v1 沒有符合的分支時會略過任務。v2 沒有符合的 `overrides` 時仍會使用基本參數執行。若要保留略過行為，在任務的 `if` 中用 `any` 列出所有分支的條件。若有無條件分支，省略任務的 `if`。

各分支要問的問題不同時，拆成 `if` 條件互斥的任務。

| 條件中的 `type` | `if` 中的寫法（刪除 `type`） |
| --- | --- |
| `Always` | 任務本身省略 `if`。若是 `first` 的最後一個備用分支，用 `not` 反轉前面條件的 `any` |
| `Weekday` | `weekdays` |
| `DayMod` | `divisor`、`remainder` |
| `Time` + `start`、`end` | `time_from`、`time_until` |
| `DateTime` + `start`、`end` | `date_from`、`date_until` |
| `OnSideStory` | `on_side_story: true`。刪除 `client`，活動依 profile 的 `client_type` 判斷 |
| `And` / `Combined` + `conditions` | `all` |
| `Or` + `conditions` | `any` |
| `Not` + `condition` | `not` |

`timezone` 原本填用戶端名稱的改為 `Game`，依 profile 中的用戶端計算。原本省略或填整數的維持不變。

### 比對試執行結果

在 0.8 中分別預覽新舊組合。以下指令用 `--batch` 選擇預設答案。沒有預設值或需要核對其他選項時，請移除 `--batch`，在終端機中輸入相同的答案。透過管線傳入答案時，v2 會自動進入批次模式，忽略管線輸入。

```bash
maa run daily -p default --dry-run --batch -vv
maa run daily-v2 -p default-v2 --dry-run --batch
```

v1 需要先安裝 MaaCore 和資源。摘要中的 `Unstarted` 表示任務並未實際執行，參數請查看 `-vv` 輸出到標準錯誤的 `Adding task` 記錄。v2 會直接印出計畫。請依序核對任務、關卡、次數、用戶端和回報設定，無需逐行比對文字。預覽只反映當下的條件，記得分別檢查按基本參數執行、套用覆寫和跳過任務的情況。

`--dry-run` 不會連線到裝置。請另外核對觸控模式。v2 只有在本次執行中啟動遊戲才會自動重新登入，`start_game: false` 時即使設為 `"always"` 也不會重新登入。確認後再更新指令稿和排程中的任務名稱及 `-p` 參數。

### 請 AI Agent 協助移轉

```text
先執行 maa --version，用對應的版本標籤（Nightly 用 nightly）取代 <ref>，再閱讀 https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/<ref>/docs/zh-TW/09-migration.md 協助我把 maa-cli 的 v1 設定移轉到 v2。先用 maa dir config 找到並閱讀整個設定目錄，檢查相關的指令稿和排程，列出實際使用的任務和 profile 組合。
保留所有原始檔案，另取新檔名儲存 v2 設定。遇到帳號、登入、回報或消耗理智藥、源石等資源的設定，先問我再決定。請勿在回覆中貼出完整帳號或回報 ID。
分別用 --dry-run -vv 預覽舊設定、用 --dry-run 預覽新設定，給出相同的答案，逐項比對任務和參數。列出差異、未檢查的條件和無法從預覽驗證的行為。不要實際執行任務，也不要修改指令稿或排程。
```

## 移轉 `cli.toml` 中的資源設定

請從 `cli.toml` 中刪除 `[core.components]` 和 `[cli.components]`，並從安裝或更新指令碼中移除 `--no-resource`。這兩節設定已不再生效。MaaCore 的動態連結庫和基本資源會一併更新，`binary = false` 也不再阻止 `maa self update` 更新執行檔。

maa-cli 不再對 MaaCore 下載鏡像測速。請從安裝與更新指令碼中移除 `--test-time`（`-t`），否則指令會失敗。`cli.toml` 中的 `core.test_time` 仍可保留，但不再生效。

使用 Mirror醬 時，每次自動檢查都會查詢最新資源版本。舊的 `resource.source.check_interval` 會被忽略。`hot_update.check_interval` 仍控制活動資訊和緊急修復檔案的檢查間隔。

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

省略 `backend` 或沿用 `"libgit2"` 時，maa-cli 會使用內建的 `gix`。若要繼續使用系統 Git，請設定 `backend = "git"` 並安裝 Git 2.41 或更新版本。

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
