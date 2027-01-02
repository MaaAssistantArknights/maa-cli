# 指令

用 `maa --help` 查看所有指令，用 `maa <指令> --help` 查看完整參數，例如 `maa fight --help`。

## 內建任務

只有 `maa startup` 會啟動遊戲並切換帳號。執行其他內建任務前，先執行 `maa startup` 或手動開啟遊戲。用戶端、帳號和回報參數只能在 [profile](03-profile.md#profile) 中設定，不能透過指令列指定。

例如，啟動遊戲，在 1-7 作戰一次，最後關閉遊戲：

```bash
maa startup && maa fight 1-7 --times 1 && maa closedown
```

`&&` 表示前一個指令成功後才執行下一個。不支援 `&&` 的終端機可以逐條執行。

`maa fight` 省略關卡名稱時使用目前或上次選中的關卡。`--times` 限制作戰次數，`-m` 限制理智藥用量。例如 `-m 3` 表示最多使用 3 劑理智藥，不是作戰 3 次。

| 指令 | 用途 |
| --- | --- |
| `maa startup` | 啟動遊戲並登入到主畫面 |
| `maa closedown` | 關閉遊戲 |
| `maa fight [關卡]` | 刷理智，例如 `maa fight 1-7` |
| `maa copilot <作業>...` | 按[作業](#作業)自動戰鬥，可一次執行多份 |
| `maa ssscopilot <作業>` | 按作業執行保全派駐 |
| `maa paradoxcopilot <作業>...` | 按作業執行悖論模擬 |
| `maa roguelike <主題>` | 集成戰略，主題可選 `Phantom`、`Mizuki`、`Sami`、`Sarkaz`、`JieGarden` 或 `BlackFlow`。黑流樹海（`BlackFlow`）僅支援刷分（預設）和刷源石錠（`--mode 1`） |
| `maa reclamation <主題>` | 生息演算，主題可選 `Tales` |

## 自訂任務

用 `maa list` 查看所有[自訂任務](06-tasks.md)。執行時只需指定檔名，不含副檔名。例如，執行 `tasks/daily.yaml`：

```bash
maa run daily
```

用 `maa run daily --dry-run` 預覽每個帳號的任務和參數，不會連線到裝置。[快速入門](02-quickstart.md#自訂任務)中的 `daily` 只有作戰和領獎兩項任務。如果還設定了條件和參數覆蓋，預覽會說明哪些設定生效、哪些任務被跳過。例如：

```text
Account 1234
- StartUp
- Fight: {"stage":"CE-6","client_type":"Official","server":"CN"}
  overrides[0] applies
- Mall: skipped, condition not met: time_from: "16:00:00"
Close the game
```

分享預覽結果前，請刪除其中的帳號和回報 ID。

## 常用選項

以下選項適用於內建任務和 `maa run`：

| 選項 | 用途 |
| --- | --- |
| `-p <名稱>` | 指定 profile，預設 `default` |
| `--dry-run` | 只預覽將要執行的任務 |
| `--batch` | 不互動詢問。未[預先作答](06-tasks.md#預先作答)的輸入使用預設值，沒有預設值時顯示錯誤 |
| `--no-auto-reconnect` | 遊戲斷線後不重新登入 |
| `--user-resource` | 載入[自訂資源](03-profile.md#自訂資源) |
| `--no-summary` | 不輸出任務摘要 |
| `-d`、`--detach` | 在背景執行，需先啟動[背景服務](07-background.md#背景服務) |

## 作業

作業指定了關卡所需的幹員和作戰步驟。可以使用[作業站](https://prts.plus)上的作業、作業集或本機檔案：

| 寫法 | 含義 |
| --- | --- |
| `prts://12345` | 編號為 12345 的作業 |
| `prts://s12345` | 編號為 12345 的作業集（`maa ssscopilot` 不支援） |
| `./12345.json` | 本機作業檔案 |

### 自動戰鬥

執行 `maa copilot` 前，先根據場次開啟對應的遊戲畫面。一次執行多場作戰時，所有關卡都必須位於同一區域。

| 作業 | 起始畫面 | 編隊方式 |
| --- | --- | --- |
| 單份作業或只含一個關卡的作業集（預設） | 有「開始行動」按鈕的編隊畫面 | 預設手動，可加 `--formation` |
| 多份作業或展開為多場的作業集 | 關卡所在區域的地圖 | 強制自動編隊 |
| 作業集加 `--raid auto`，即使只有一個關卡 | 關卡所在區域的地圖 | 強制自動編隊 |
| 單份作業加 `--raid both` | 關卡所在區域的地圖 | 預設手動，可加 `--formation` |

手動編隊時，maa-cli 會列出所需幹員，等待你完成編隊。**自動編隊會清空目前編隊**，再按作業選擇幹員。

單場作戰，使用自動編隊：

```bash
maa copilot prts://12345 --formation
```

連續執行兩份作業：

```bash
maa copilot prts://12345 prts://12346
```

### 突襲難度

用 `--raid` 指定難度。單場突襲開始前，先在遊戲中切換到突襲難度。

| 選項 | 用途 |
| --- | --- |
| `--raid normal`（預設） | 只打普通難度 |
| `--raid raid` | 只打突襲難度 |
| `--raid both` | 普通和突襲各打一次 |
| `--raid auto` | 使用作業聲明的難度，未聲明時使用普通難度 |

### 保全派駐

執行 `maa ssscopilot` 前，先在遊戲中完成戰前準備，停在有「開始部署」按鈕的關卡詳細資訊畫面。

## 停止任務

按 `Ctrl+C` 停止任務並結束，遊戲保留在目前畫面。如果等待後仍未結束，再按一次 `Ctrl+C` 可強制結束。

任務失敗或中途停止時，指令傳回非零結束代碼。指令稿可據此判斷任務是否成功。

## 任務摘要

任務結束後，maa-cli 會列出各項任務的起止時間和結果。多個帳號的結果按帳號分組。

```text
Summary
----------------------------------------
[Fight] 22:55:25 - 23:00:23 (4m 58s) Completed
Fight AP-5 2 times, drops:
1. 採購憑證 × 41, 龍門幣 × 720
2. 採購憑證 × 42, 龍門幣 × 720
total drops: 採購憑證 × 83, 龍門幣 × 1440
```

以下任務還會列出詳細統計：

- 刷理智：關卡、次數、理智藥消耗和掉落
- 基建換班：製造站和貿易站的產物，以及各個設施裡的幹員
- 公開招募：每次的標籤、星級和是否招募
- 集成戰略：探索和投資次數

幹員辨識預設只顯示已辨識的幹員數量。加上 `-v` 後，執行結束時會在日誌中輸出完整圖鑑及已辨識幹員的養成資訊。背景任務結束後，也可以用 `maa watch 3 -v` 查看編號為 `3` 的執行結果。辨識尚未完成時，無法據此判斷哪些幹員尚未取得。

## 日誌

預設情況下，終端機顯示任務進度、掉落等資訊。日誌寫入標準錯誤，任務摘要寫入標準輸出，可分別重新導向。

| 選項 | 日誌等級 | 輸出內容 |
| --- | --- | --- |
| `-vv` | `Trace` | 全部日誌，包括子任務和未辨識的訊息 |
| `-v` | `Debug` | 偵錯資訊，例如解析度和截圖耗時 |
| 不加選項 | `Info` | 任務進度、警告和錯誤 |
| `-q` | `Warn` | 警告和錯誤 |
| `-qq` | `Error` | 錯誤 |
| `-qqq` | 關閉 | 不輸出日誌 |

環境變數 `MAA_LOG` 可更改預設日誌等級，例如 `MAA_LOG=Warn`。`-v` 和 `-q` 在此基礎上增減日誌等級。

使用 `--log-file` 時，日誌只寫入檔案，不在終端機顯示。預設檔案以執行時間命名，儲存在 `maa dir log` 顯示的日誌目錄中。也可以指定檔案，例如 `--log-file=run.log`。

<details>
<summary>日誌前綴</summary>

每行日誌預設以時間和等級開頭。將環境變數 `MAA_LOG_PREFIX` 設為 `Never` 可移除前綴，設為 `Auto` 則只在寫入檔案時保留前綴。

</details>

### MaaCore 的日誌

排除辨識或點選問題時，查看對應裝置的 MaaCore 日誌。每台裝置單獨記錄，路徑為日誌目錄同級的 `devices/<裝置>/debug/asst.log`。

例如，在 Linux 上，位址為 `127.0.0.1:5555` 的裝置日誌位於：

```text
~/.local/state/maa/devices/127.0.0.1_5555/debug/asst.log
```

## 螢幕擷取與點選

測試連線或編寫指令稿時，可以直接操作裝置。這兩個指令不會啟動模擬器或遊戲，裝置正在執行任務時會顯示錯誤。

| 指令 | 用途 |
| --- | --- |
| `maa screencap <檔案>` | 把 1280 × 720 截圖存為 PNG，檔名填 `-` 時輸出到標準輸出 |
| `maa click <x> <y>` | 點選截圖上的像素（`0 ≤ x < 1280`，`0 ≤ y < 720`），例如 `maa click 640 360` |

如果連線已中斷，`maa click` 會重新連線並重試，裝置可能收到兩次點選。

## 指令自動補齊

透過套件管理員安裝的 maa-cli 通常已提供指令自動補齊功能。其他安裝方式可在 shell 設定檔中啟用動態補齊，支援補齊自訂任務名稱。以 Bash 為例：

```bash
source <(MAA_COMPLETE=bash maa)
```

`maa complete <shell>` 可為 `bash`、`zsh`、`fish`、`powershell` 和 `elvish` 產生靜態補齊指令稿。靜態指令稿不支援補齊自訂任務名稱。

## 其他指令

| 指令 | 用途 |
| --- | --- |
| `maa init <裝置類型>` | [建立 profile](02-quickstart.md#建立-profile) |
| `maa device start`、`maa device stop` | [啟動與停止模擬器](04-devices.md#啟動與停止模擬器) |
| `maa schedule` | 管理[排程執行](07-background.md#排程執行) |
| `maa daemon`、`maa ps`、`maa watch`、`maa cancel` | 管理[背景服務](07-background.md#背景服務)和任務 |
| `maa install` | [安裝 MaaCore 和資源](01-install.md#安裝-maacore) |
| `maa update` | [更新 MaaCore 和資源](08-update.md) |
| `maa hot-update` | 更新資源和活動資訊，保留目前的 MaaCore 版本 |
| `maa self update` | 更新指令列工具 maa-cli |
| `maa activity [用戶端]` | 查看目前開放的活動和關卡，預設為陸服官方版；繁中服請用 `maa activity txwy` |
| `maa remainder <週期>` | 計算當天在[自訂週期](06-tasks.md#自訂週期)裡的餘數，可用 `--timezone` 指定時區或用戶端 |
| `maa dir <目錄>` | 印出目錄路徑，例如 `maa dir config` 看設定目錄 |
| `maa version` | 查看 maa-cli 和 MaaCore 版本 |
| `maa convert <輸入> [輸出]` | 在 TOML、YAML 和 JSON 之間轉換格式 |
| `maa import <檔案或 URL>` | 匯入檔案到設定目錄，預設為任務檔案，其他類型用 `-t` 指定 |
| `maa migrate` | [移轉舊設定](09-migration.md) |
| `maa cleanup` | 列出要清理的快取、日誌、偵錯檔案和 0.7 遺留檔案，按 Enter 確認。略過使用中的下載檔案，保留 MaaResource 儲存庫。若已安裝 Git，則嘗試執行 `git gc --auto` |
| `maa mangen --path <目錄>` | 產生 man 手冊 |
