# 從 0.7 升級

0.8 使用新的 v2 設定格式，支援多個帳號，並在執行前檢查設定中的錯誤。舊的 v1 格式在 0.8 中仍然可以透過 `maa run` 執行，0.9 將不再支援，請參考 [0.7.9 的文件][v1-doc]瞭解它的寫法。

## 不相容的變化

| 變化 | 需要做什麼 |
| --- | --- |
| Linux 的預編譯版本需要 glibc 2.39 或更高版本 | 在更舊的系統上[從原始碼編譯](install.md#從原始碼編譯) |
| `maa fight` 等[預先定義任務](usage.md#預先定義任務)需要 v2 的 profile | 使用 `maa init` 建立，或者[遷移](#遷移-v1-設定)已有的 profile |
| `maa startup`、`maa closedown` 和 `maa fight` 不再接受客戶端、帳號和上報的參數 | 寫在 [profile](config.md#profile) 中 |
| v1 和 v2 均不再接受 `-a` 和 `--addr` | 將位址寫入 profile，v1 用 `connection.address`，v2 用 `device.controller.address`（AVD 用 `device.address`）。指令碼和排程改用 `-p <名字>` 選擇 profile |
| 不再讀取 `overlays/` 中的檔案，預先定義任務有對應的檔案時會回報錯誤 | 將需要的參數寫在命令列或者[自訂任務](tasks.md)中，然後刪除檔案 |
| `maa init` 建立 v2 的 profile，預設使用 TOML 格式 | 已有 v1 的任務檔案時，使用 `--name` 換一個名字，或者先遷移任務檔案 |
| `maa migrate wpf` 生成 v2 的任務檔案 | 配合 v2 的 profile 使用 |
| 透過 SSH 更新資源時，需要安裝 `ssh`，並且不再讀取 `passphrase` | 使用 ssh-agent，或者在終端中輸入密碼 |
| MaaCore 和資源的安裝目錄在每次更新後都會變化 | 腳本中透過 `maa dir library`、`maa dir resource` 和 `maa dir hot-update` 取得 |
| `maa remainder` 預設使用 v2 profile 的遊戲時間，而不是本地時間 | 需要本地時間時加上 `--timezone=Local` |
| 刪除了編譯特性 `git2`、`vendored-openssl` 和 `vendored-libgit2`，內建的 Git 實現始終啟用 | 從原始碼編譯時修改 `--features` |

0.7 安裝的 MaaCore 和資源可以繼續使用，直到下次更新。更新會安裝到新的目錄，不修改 0.7 的檔案，因此仍然可以換回 0.7。不再需要時，執行 `maa cleanup` 刪除這些檔案。

## 遷移 v1 設定

一次執行中，profile 和任務檔案必須使用相同的版本，因此需要一起遷移。以 `profiles/default.toml` 和 `tasks/daily.toml` 為例：

1. 轉換為新的檔案。原檔案保持不變，其中的註解不會保留：

   ```bash
   cd "$(maa dir config)"
   maa migrate v1 profile profiles/default.toml profiles/main.toml
   maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
   ```

2. 根據命令的提示檢查 profile。舊的任務檔案中包含了客戶端和上報的設定，這些設定需要寫在新的 profile 中：

   ```toml
   client_type = "Official"

   [report.penguin]
   enable = true
   id = "12345678"
   ```

3. 預覽轉換後的任務，確認後執行：

   ```bash
   maa run daily-v2 -p main --dry-run
   maa run daily-v2 -p main
   ```

全部遷移後，可以刪除舊檔案，並將新檔案改為原來的名字。新舊檔案不能只有副檔名不同，因為 maa-cli 只會讀取其中一個。

任務檔案中有 v2 無法表達的內容時，例如執行時選擇客戶端，命令會指出對應的位置，不生成檔案。

### v1 和 v2 的區別

| v1 | v2 |
| --- | --- |
| 任務的 `variants` 決定參數，都不匹配時跳過任務 | [`overrides`](tasks.md#根據條件修改參數) 修改參數，[`if`](tasks.md#條件) 決定是否執行 |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"] }`，預設使用遊戲時間 |
| `StartUp` 和 `CloseDown` 任務，或者 `startup` 和 `closedown` | [`start_game` 和 `close_game`](tasks.md#啟動和關閉遊戲)，預設在所有任務之前啟動遊戲，之後關閉遊戲 |
| 需要輸入的參數寫在 `params` 中 | 寫在 [`inputs`](tasks.md#執行時輸入參數) 中 |
| `StartUp` 的 `account_name` | profile 中的 [`account`](config.md#帳號) 或者任務檔案中的 [`sessions`](tasks.md#多個帳號) |
| `[connection]` 和其中的 `preset` | [`[device]`](config.md#裝置) 中的 `type` 指定裝置。一般 ADB 連線選擇 `Generic`，連線參數寫在 `[device.controller]` 中 |
| `[instance_options]` 中的 `touch_mode` | `device.controller.touch_mode` 的預設值從 `MiniTouch` 改為 `MaaTouch`。遷移時遇到 `MaaFwAdb` 會提示並改用 `MaaTouch` |
| `[resource]` 中的 `global_resource` 和 `platform_diff_resource` | 由 [`client_type`](config.md#客戶端) 和裝置類型決定 |
| 斷線後總是重新登入 | [`behavior.auto_reconnect`](config.md#其他選項) 預設為 `"once"`，每個帳號最多一次 |

## 遷移 `cli.toml` 中的資源設定

`cli.toml` 不需要遷移。`resource.backend` 和 `[resource.remote]` 仍然可以使用，後端 `libgit2` 等同於 `gix`。改用 [`[resource.source]`](cli-config.md#資源) 時，需要刪除這兩項，新舊寫法不能同時使用：

```toml
[resource]
auto_update = true

# 原來是 resource.backend 和 [resource.remote]
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

## 遷移 WPF GUI 的任務

`maa migrate wpf` 將 MAA 的 Windows 圖形介面匯出的設定轉換為任務檔案。這是實驗功能，執行前請仔細檢查生成的檔案：

```bash
maa migrate wpf gui.json daily.yaml
maa migrate wpf gui.json daily.yaml --profile-name Default # 選擇其中的某個設定
```

- 預設使用 GUI 目前的設定。省略輸出檔案時，在 `gui.json` 旁邊生成 `gui.toml`。已有同名檔案時會回報錯誤。
- 命令會提示 GUI 使用的客戶端，需要在 profile 中設定相同的 `client_type`。
- 關閉的任務會保留，並設定 `enable = false`。
- 活動關卡的開放時間來自遷移時的活動資訊，之後不會自動更新。
- 基建計劃檔案的路徑保持不變，需要確認在目前裝置上能夠存取。

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/zh-TW/config.md
