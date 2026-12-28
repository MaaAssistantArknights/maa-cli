# 更新

如果遊戲更新後 MAA 認不出新關卡或新幹員，先用 `maa hot-update` 更新資源。要使用新的自動化功能，請更新 MaaCore。指令列工具 maa-cli 則需另外更新。

```bash
maa hot-update  # 只更新資源和活動資訊
maa update      # 更新 MaaCore 和資源
maa self update # 更新 maa-cli 自身
```

透過套件管理員安裝的 MaaCore 或 maa-cli，請用原套件管理員更新。資源仍可用 `maa hot-update` 更新。

更新不會中斷正在執行的任務。下載失敗時，已安裝的版本仍可使用。如需修改資源，請使用[自訂資源](03-profile.md#自訂資源)，不要直接修改安裝目錄中的檔案。

如果你使用背景服務，更新 maa-cli 後請等所有任務結束，再[手動重新啟動服務](07-background.md#更新-maa-cli-之後)。

## 更新通道

MaaCore 和 maa-cli 預設使用穩定版。指令列指定的通道僅對本次更新生效：

```bash
maa update beta
maa self update nightly
```

| 元件 | 可選通道 |
| --- | --- |
| MaaCore | `Stable`、`Beta`、`Alpha`（僅 Windows） |
| maa-cli | `Stable`、`Beta`、`Nightly`（每日建置） |

要更改預設通道，在[更新設定](#更新設定)中指定 `channel`。

`maa self update` 預設只安裝更高版本。從預發行版切回較低版本的穩定版時，需加 `--force`：

```bash
maa self update stable --force
```

## 更新設定

在[設定目錄](03-profile.md#設定目錄)中建立 `cli.toml`，只填寫需要修改的選項。完整設定及註解見[範例設定][example-config]。

例如，預設使用 MaaCore 的 `Beta` 通道，並在執行任務前自動更新資源：

```toml
[core]
channel = "Beta"

[resource]
auto_update = true
```

`resource.auto_update` 預設關閉。即使關閉，maa-cli 仍會在執行任務前檢查[活動資訊](#活動資訊)和少量緊急修復資源。

## 下載較慢

maa-cli 和資源預設從 GitHub 下載。MaaCore 還提供多個鏡像，下載前會自動測速並選擇最快的鏡像。

下載 MaaCore 或 maa-cli 較慢時，可在 `cli.toml` 最外層（所有 `[表名]` 之前）設定 `github_proxy`。maa-cli 會在 GitHub 下載網址前加上該前綴。代理伺服器可能竄改下載檔案，請只使用可信任的代理伺服器。

```toml
github_proxy = "https://gh-proxy.org/"
```

- 資源下載較慢：將 [Git](#git) 的 `url` 改為鏡像儲存庫網址，或改用 [Mirror醬](#mirror醬)。
- 無法取得 maa-cli 最新版本號碼：修改 `[cli]` 中的 `api_url`，指定其他版本查詢網址。

## MaaCore

`[core]` 適用於 `maa install` 和 `maa update`。

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可選 `"Stable"`、`"Beta"` 和 `"Alpha"`（僅 Windows） |
| `test_time` | `3` | 各鏡像的測速時間（秒），`0` 表示不測速 |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 最新版本查詢網址 |
| `components.library` | `true` | 是否安裝 MaaCore 動態連結庫 |
| `components.resource` | `true` | 是否安裝 MaaCore 內附資源 |

僅在自行編譯或管理動態連結庫和資源時修改 `components`。動態連結庫和資源版本不相符可能導致任務無法執行。

## maa-cli

`[cli]` 適用於 `maa self update`。

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可選 `"Stable"`、`"Beta"` 和 `"Nightly"` |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 最新版本查詢網址 |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | 安裝套件下載網址 |
| `components.binary` | `true` | 是否安裝 maa-cli 執行檔 |

## 資源

MaaCore 內附的資源隨版本發佈。遊戲更新後，新資源會先發布到 [MaaResource][maa-resource] 儲存庫。maa-cli 優先使用單獨下載的新資源，無需等待 MaaCore 發佈新版本。

`[resource]` 控制任務前的自動更新。資源來源設定也適用於 `maa hot-update`、`maa install` 和 `maa update`。

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `auto_update` | `false` | 是否在執行任務前自動更新資源 |
| `warn_on_update_failure` | `false` | 更新失敗時是否僅發出警告並繼續使用舊資源 |
| `source` | Git | 資源來源，可選 [Git](#git) 或 [Mirror醬](#mirror醬) |

### Git

預設透過 Git 下載資源。要更換儲存庫或分支，在 `[resource.source]` 中設定 `url` 或 `branch`：

```toml
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
# ssh_key = "~/.ssh/id_ed25519"
```

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `backend` | `"git"` | `"git"` 呼叫系統 `git`，未安裝時改用內建的 `"gix"` |
| `url` | GitHub 上的 MaaResource | 儲存庫網址，支援 HTTPS 和 SSH |
| `branch` | 儲存庫預設分支 | 分支名 |
| `ssh_key` | `ssh` 預設金鑰 | 使用 SSH 位址時的私密金鑰路徑 |

使用 SSH 位址前須安裝 `ssh`。如果私密金鑰有密碼，`ssh` 會在終端機中提示輸入。排程任務無法互動輸入，須事先設定 `ssh-agent`。

### Mirror醬

使用第三方下載服務 [Mirror醬](https://mirrorchyan.com/zh/projects?rid=MAA) 代替 GitHub 下載資源時，需要有效的 CDK。建議透過環境變數或密碼管理員提供 CDK，避免明碼儲存：

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MAA_MIRRORCHYAN_CDK" }
check_interval = 600
```

| `cdk` 寫法 | 來源 |
| --- | --- |
| `{ env = "MAA_MIRRORCHYAN_CDK" }` | 環境變數；用於[排程執行](07-background.md#執行環境)時，變數名稱須以 `MAA_` 開頭 |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | 指令輸出，例如從密碼管理員讀取 |
| `"CDK"` | 設定檔中的明碼 |
| `true` | 每次在終端機中輸入，不適用於 `--batch` |

`check_interval` 指定自動檢查資源更新的最短間隔（秒），預設 `600`，設為 `0` 表示每次都檢查。手動執行 `maa hot-update` 時始終立即檢查 Mirror醬 資源。

## 活動資訊

活動資訊記錄目前開放的活動和關卡，供 [`on_side_story`](06-tasks.md#條件) 條件判斷。`--dry-run` 預覽和 `maa closedown` 不觸發更新。下載失敗時，maa-cli 會發出警告並繼續使用本機檔案。

`[hot_update]` 控制活動資訊和少量緊急修復資源的更新。與 Mirror醬 的設定不同，此處的檢查間隔也適用於手動執行的 `maa hot-update`。

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | 下載網址 |
| `check_interval` | `600` | 檢查更新的最短間隔（秒），`0` 表示每次都檢查 |

[example-config]: ../../examples/cli.toml
[maa-resource]: https://github.com/MaaAssistantArknights/MaaResource
