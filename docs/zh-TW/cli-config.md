# CLI 設定

`$MAA_CONFIG_DIR/cli.toml` 指定如何安裝和更新 MaaCore、資源和 maa-cli，其中 `$MAA_CONFIG_DIR` 是[設定目錄](config.md)。所有欄位都可以省略，沒有這個檔案時全部使用預設值。例如，使用測試版的 MaaCore，並在每次執行任務時更新資源：

```toml
[core]
channel = "Beta"

[resource]
auto_update = true
```

帶有註解的完整範例可以參考[範例設定][example-config]。

## 下載較慢

存取 GitHub 較慢時，可以使用以下方法：

- **MaaCore 和 maa-cli 的安裝檔**：透過 `github_proxy` 設定 GitHub 代理，所有 GitHub Release 的下載地址都會加上這個前綴。

  ```toml
  github_proxy = "https://gh-proxy.org/"
  ```

- **資源**：使用 [Mirror醬](#mirror醬)，或者將 `url` 設定為鏡像儲存庫。

  ```toml
  [resource.source]
  type = "git"
  url = "https://example.com/MaaResource.git"
  ```

- **maa-cli 的版本資訊**：透過 `cli.api_url` 設定其他地址。

## MaaCore

`[core]` 用於 `maa install` 和 `maa update`：

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可用的值為 `"Stable"`、`"Beta"` 和 `"Alpha"`，其中 `"Alpha"` 只支援 Windows |
| `test_time` | `3` | 下載前測試各個鏡像速度的時間，單位為秒。`0` 表示不測試 |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 查詢最新版本的地址 |
| `components.library` | `true` | 是否安裝 MaaCore 的動態程式庫 |
| `components.resource` | `true` | 是否安裝 MaaCore 內建的資源 |

`components` 用於自行管理其中一部分的情況。兩者的版本不一致時可能無法正常工作，通常不需要修改。

## maa-cli

`[cli]` 用於 `maa self update`：

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可用的值為 `"Stable"`、`"Beta"` 和 `"Nightly"` |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 查詢最新版本的地址 |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | 下載安裝檔的地址 |
| `components.binary` | `true` | 是否安裝 maa-cli 的可執行檔案 |

## 資源

MaaCore 內建基礎資源。`[resource]` 指定如何從 MaaResource 取得遊戲更新後的資源，用於 `maa hot-update`、`maa install` 和 `maa update`：

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `auto_update` | `false` | 是否在每次執行任務時更新資源 |
| `warn_on_update_failure` | `false` | 更新失敗時只顯示警告，繼續使用已安裝的資源 |
| `source` | 透過 Git 更新 | 資源的來源，可以是 Git 或者 Mirror醬 |

### Git

```toml
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
ssh_key = "~/.ssh/id_ed25519"
```

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `backend` | `"git"` | `"git"` 使用系統中的 `git` 命令，沒有安裝時使用內建的 `"gix"` |
| `url` | GitHub 上的 MaaResource | 儲存庫的地址，支援 HTTPS 和 SSH |
| `branch` | 儲存庫的預設分支 | 使用的分支 |
| `ssh_key` | `ssh` 的預設金鑰 | 使用 SSH 地址時的私鑰 |

使用 SSH 地址時需要安裝 `ssh`。私鑰有密碼時，`ssh` 會在終端中詢問密碼，無人值守時請使用 ssh-agent。

### Mirror醬

[Mirror醬](https://mirrorchyan.com/zh/projects?rid=MAA) 是第三方的下載服務，需要有效的 CDK：

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MIRRORCHYAN_CDK" }
check_interval = 600
```

`cdk` 有以下寫法：

| 寫法 | 含義 |
| --- | --- |
| `{ env = "MIRRORCHYAN_CDK" }` | 讀取環境變數。定時執行時，需要在對應的環境中設定這個變數 |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | 使用命令的輸出，例如從密碼管理器中讀取 |
| `"CDK"` | 直接寫在設定檔案中 |
| `true` | 每次在終端中輸入，不能用於 `--batch` |

`check_interval` 是執行任務時檢查更新的最短間隔，單位為秒，預設為 `600`，`0` 表示每次都檢查。`maa hot-update` 總是立即檢查。

更改來源、`url` 或者 `branch` 後，下次更新時生效。

## 活動資訊

活動資訊和少量緊急更新的資源會在每次執行任務時自動更新，與 `resource.auto_update` 無關。更新失敗時只顯示警告，繼續使用已有的檔案。`[hot_update]` 指定下載的方式：

| 欄位 | 預設值 | 說明 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | 下載的地址 |
| `check_interval` | `600` | 檢查更新的最短間隔，單位為秒。`0` 表示每次都檢查 |

[example-config]: ../../crates/maa-cli/config_examples
