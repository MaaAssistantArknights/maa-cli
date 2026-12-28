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

以下把 `profiles/default.toml` 和 `tasks/daily.toml` 分別轉換為 `profiles/main.toml` 和 `tasks/daily-v2.toml`。先用新名稱測試，原來的 `maa run daily` 仍可使用舊設定。不要只改副檔名，否則 maa-cli [只會讀取其中一份](03-profile.md#檔案格式)。

### 轉換檔案

進入 `maa dir config` 顯示的設定目錄，執行：

```bash
maa migrate v1 profile profiles/default.toml profiles/main.toml
maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
```

移轉指令不會修改原檔案，新檔案不保留原有註解。如果遇到無法自動轉換的設定，例如執行時選擇用戶端，指令會指出具體位置，不產生對應的檔案。按提示調整後再轉換。

### 核對用戶端和回報設定

v1 允許在任務檔案中指定用戶端和回報選項，v2 把它們集中在 profile 中。按移轉指令的提示檢查 `profiles/main.toml`，補上缺少的設定。

繁中服請確認 `client_type = "txwy"`。繁中服不支援回報，可略過以下回報設定。

例如，使用陸服官方版並向企鵝物流回報時，確認第一個表頭之前有 `client_type = "Official"`，再檢查回報設定：

```toml
[report.penguin]
enable = true
id = "12345678"
```

將範例中的 `id` 換成自己的使用者 ID，或省略這一行以匿名回報。

### 試執行並切換設定

先預覽新任務，確認關卡、次數和執行順序：

```bash
maa run daily-v2 -p main --dry-run
```

確認無誤後，實際執行一次：

```bash
maa run daily-v2 -p main
```

同一份 profile 如果還供其他 v1 任務使用，先移轉這些任務。全部驗證通過後，把舊檔案移出設定目錄，再把 `main.toml` 改名為 `default.toml`，把 `daily-v2.toml` 改名為 `daily.toml`。這樣原來的 `maa run daily` 就會使用新設定。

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

v2 不再支援 `MaaFwAdb` 觸控模式。移轉時會自動改為 `MaaTouch`。如果原來使用 `MaaFwAdb` 加速模擬器截圖，請在 profile 中選擇[對應的模擬器類型](04-devices.md)。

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
