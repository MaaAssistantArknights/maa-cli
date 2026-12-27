# 使用

執行任務前，需要先[安裝 MaaCore](install.md#安裝-maacore)，並透過 `maa init` 建立 [profile](config.md#profile)。

## 預先定義任務

| 命令 | 作用 |
| --- | --- |
| `maa startup` | 啟動遊戲並登入，直到進入主介面 |
| `maa closedown` | 關閉遊戲 |
| `maa fight [關卡]` | 刷理智，例如 `maa fight 1-7`。省略關卡時刷目前或者上次的關卡 |
| `maa copilot <作業>...` | 抄作業，可以依次執行多份[作業](#作業) |
| `maa ssscopilot <作業>` | 按照作業執行保全派駐 |
| `maa paradoxcopilot <作業>...` | 按照作業執行悖論模擬 |
| `maa roguelike <主題>` | 集成戰略，主題為 `Phantom`、`Mizuki`、`Sami`、`Sarkaz` 或者 `JieGarden` |
| `maa reclamation <主題>` | 生息演算，主題為 `Tales` |

每個任務的參數可以透過 `maa <任務> --help` 查看。例如，啟動遊戲，使用最多 3 個理智藥刷 BB-7，然後關閉遊戲：

```bash
maa startup && maa fight BB-7 -m 3 && maa closedown
```

客戶端、帳號和上報設定從 profile 中讀取。只有 `maa startup` 會啟動遊戲和切換帳號，其他命令直接操作目前的遊戲。

### 作業

作業可以是[作業站](https://prts.plus)上的作業，也可以是本地檔案：

| 寫法 | 含義 |
| --- | --- |
| `prts://12345` | 編號為 12345 的作業 |
| `prts://s12345` | 編號為 12345 的作業集，不能用於 `maa ssscopilot` |
| `./12345.json` | 本地的作業檔案 |

使用 `maa copilot` 時，開始的介面和編隊方式由作業的數量決定：

- **一份作業**：從有「開始行動」按鈕的編隊介面開始。預設需要手動編隊，執行前會列出作業使用的幹員。加上 `--formation` 會清空目前的編隊並自動編隊。
- **多份作業或者作業集**：從這些關卡所在區域的地圖介面開始，依次尋找關卡並自動編隊，因此所有關卡需要在同一個區域。

`--raid` 指定是否執行突襲：

- `normal`：只打普通難度，這是預設值
- `raid`：只打突襲難度
- `both`：普通和突襲各打一次
- `auto`：使用每份作業宣告的難度，沒有宣告時打普通難度

`maa ssscopilot` 需要先手動完成初始的準備，從有「開始部署」按鈕的關卡詳情介面開始。

## 自訂任務

自訂任務將多個任務寫在一個檔案中依次執行，編寫方法參見[自訂任務](tasks.md)。使用 `maa run` 執行，任務名是不包括副檔名的檔名：

```bash
maa run daily              # 執行 tasks 目錄中的 daily.yaml
maa run daily --dry-run    # 只預覽，不執行
maa run daily -p mumu      # 使用名為 mumu 的 profile
maa run daily -S stage=1-7 # 提前回答 id 為 stage 的輸入
```

### 預覽

`--dry-run` 列出每個帳號將要執行的任務和最終的參數，以及跳過某個任務的原因，不會連線裝置。修改任務檔案後，可以先用它檢查結果：

```text
Account 1**4
- StartUp
- Fight: {"stage":"CE-6","client_type":"Official","server":"CN"}
  overrides[0] applies
- Mall: skipped, condition not met: time_from: "16:00:00"
Close the game
```

帳號和上報使用的 ID 只顯示首尾的字元。

### 定時執行

`maa schedule` 讓系統每天依本機時間執行 `maa run <任務> --batch`。新增排程時不會立即執行任務。

| 指令 | 作用 |
| --- | --- |
| `maa schedule add daily --at 04:30 --at 16:30` | 每天 04:30 和 16:30 執行 `daily` |
| `maa schedule add daily --at 12:00 --name noon -- -p other` | 另加名為 `noon` 的排程，每天 12:00 用 `other` profile 執行 `daily` |
| `maa schedule list` | 列出排程名稱、時間和指令 |
| `maa schedule remove noon` | 移除 `noon` |

排程預設與任務同名，同名時會取代原排程。名稱只能包含英文字母、數字、`-` 和 `_`，中文任務名稱請用 `--name` 指定排程名稱。`--` 後的參數傳給 `maa run`。星期等條件寫在任務檔案中。

- 睡眠期間錯過的任務會在喚醒後補執行一次。關機期間錯過的任務，Linux 和 Windows 會在下次登入後補執行，macOS 不會。
- 在 macOS 上，取代或移除排程會停止該排程正在執行的指令。
- 在 Linux 上，使用 Waydroid 時請在圖形工作階段中新增排程。在圖形工作階段外新增的排程預設會在登出後停止，執行 `loginctl enable-linger` 可使其繼續執行。
- 日誌位於 `maa dir log` 目錄中的 `schedule-<排程名稱>.log`，在 Linux 上用 `journalctl --user -u maa-schedule-<排程名稱>` 查看。

## 常用選項

以下選項可以用於預先定義任務和 `maa run`：

| 選項 | 作用 |
| --- | --- |
| `-p <名字>` | 使用 `profiles` 目錄中的其他 profile，預設為 `default` |
| `-a <地址>` | 使用其他裝置地址，覆蓋 profile 中的 `address` |
| `--dry-run` | 只預覽將要執行的任務 |
| `--batch` | 不提示輸入，全部使用預設值 |
| `--no-auto-reconnect` | 遊戲斷線後不重新登入 |
| `--no-summary` | 不輸出任務總結 |
| `-d`、`--detach` | 在背景執行，需要先啟動[背景服務](#背景服務) |

## 停止任務

按下 `Ctrl+C` 會停止目前的任務並退出，遊戲保持目前的狀態。再按一次會立即退出，不等待任務停止。

任務失敗、連線失敗或者中途停止時，命令以非零狀態退出，因此可以用 `&&` 連線多個命令。

## 截圖和點擊

| 命令 | 作用 |
| --- | --- |
| `maa screencap <file>` | 將 1280 × 720 的截圖儲存為 PNG 檔案，`-` 表示標準輸出 |
| `maa click <x> <y>` | 點擊截圖上的座標 `(x, y)`，例如 `maa click 640 360` |

這兩個命令需要 v2 的 profile（`-p <名稱>`，預設為 `default`），不會啟動或關閉裝置和遊戲。裝置有未結束的任務或被其他程式占用時會報錯。重新連線時可能重複點擊一次。

## 背景服務

預設情況下，每個命令單獨載入 MaaCore 並連線裝置，結束後斷開。啟動背景服務後，其他命令的任務都由它執行：

- **共用連線**：任務成功後，如果沒有關閉遊戲，裝置會保持連線 5 分鐘，因此下一個命令不需要重新載入 MaaCore。在此期間，其他程式不能使用這台裝置。`--idle-timeout <秒>` 可以修改這個時間，`0` 表示不保持連線。
- **依次執行**：同一台裝置上的 `maa run` 按順序排隊，不同的裝置互不影響。其他命令依賴目前的遊戲畫面，因此裝置正在使用時會直接報錯。
- **檢視和取消**：在任何終端中都可以檢視和取消任務。

| 命令 | 作用 |
| --- | --- |
| `maa daemon serve` | 在目前的終端機啟動背景服務，按下 `Ctrl+C` 會停止所有任務並退出 |
| `maa ps` | 列出正在執行、排隊和最近結束的任務 |
| `maa watch [編號]` | 顯示任務的進度直到它結束，然後輸出任務總結。按下 `Ctrl+C` 只會停止顯示，不影響任務 |
| `maa cancel [編號]...` | 取消一個或者多個任務，但不關閉遊戲 |

只有一個未結束的任務時，`maa watch` 和 `maa cancel` 可以省略編號。

預設情況下，命令會等待任務結束，關閉終端會取消任務。加上 `-d` 時，命令在提交任務後立即退出，任務在背景繼續執行：

```bash
maa run daily -d
maa watch
```

此時命令的退出狀態只表示任務是否提交成功。停止背景服務會取消背景的任務。

背景服務只支援 v2 的 profile。更新 maa-cli 後，下次執行任務或操作裝置時，閒置的系統服務會自動重新啟動。在終端機中啟動的背景服務需要手動重新啟動。沒有背景服務時，`maa run` 也會等待其他命令結束，但不保證先後順序。

### 登入時啟動

將背景服務安裝為系統服務後，系統會在登入時自動啟動它，不需要保留終端機。

| 命令 | 作用 |
| --- | --- |
| `maa daemon install` | 安裝並立即啟動服務，同樣支援 `--idle-timeout`。再次安裝會取代之前的設定 |
| `maa daemon uninstall` | 停止並刪除服務 |
| `maa daemon start` | 啟動已安裝的服務。背景服務已在執行時不做任何操作 |
| `maa daemon stop` | 停止服務，直到下次登入或執行 `maa daemon start` |
| `maa daemon restart` | 重新啟動服務 |
| `maa daemon status` | 顯示服務是否已經安裝、背景服務是否正在執行 |

- 如果在終端機中啟動了背景服務，請先在該終端機按 `Ctrl+C` 結束，再停止、重新啟動或移除系統服務。
- 在 Linux（systemd）和 macOS（launchd）上，服務使用安裝時的 `PATH`、代理、maa-cli 和 Android SDK 的環境變數，修改後需要重新安裝。在 Windows（工作排程器）上，服務使用系統設定中的環境變數。
- 在 Linux 上，使用 Waydroid 時請在圖形工作階段中安裝服務。在圖形工作階段外安裝的服務預設會在登出後停止，執行 `loginctl enable-linger` 可使其繼續執行。
- 在 Windows 上，停止或者重新啟動服務會立即結束正在執行的任務。
- 日誌位於 `maa dir log` 目錄中的 `daemon.log`，在 Linux 上用 `journalctl --user -u maa-daemon` 查看。

## 任務總結

執行結束後，maa-cli 會輸出每個任務的開始時間、結束時間和結果，有多個帳號時按帳號分組：

```text
Summary
----------------------------------------
[Fight] 22:55:25 - 23:00:23 (4m 58s) Completed
Fight AP-5 4 times, drops:
1. 採購憑證 × 41, 龍門幣 × 720
2. 採購憑證 × 42, 龍門幣 × 720
total drops: 採購憑證 × 83, 龍門幣 × 1440
----------------------------------------
[Recruit] 23:00:23 - 23:01:28 (1m 5s) Failed: Stuck at RecruitBegin
----------------------------------------
Screenshots of failed tasks: /home/alice/.local/state/maa/devices/127.0.0.1_5555/debug/interface
```

如果 MaaCore 回報了失敗原因，`maa run` 和 `maa watch` 會在 `Failed` 後顯示原因，並在總結末尾列出該裝置的截圖目錄。

以下任務會輸出詳細的結果：

- 刷理智：關卡、次數、使用的理智藥和掉落
- 基建：製造站和貿易站的產物，以及各個設施中的幹員
- 公招：每次的標籤、星級和是否招募
- 集成戰略：探索和投資的次數

## 日誌

預設只輸出警告和錯誤。`-v` 會輸出任務的進度，每多寫一個 `v` 會更加詳細，例如 `-vv`，`-q` 則相反。也可以透過環境變數 `MAA_LOG` 設定日誌級別，可用的值為 `Error`、`Warn`、`Info`、`Debug` 和 `Trace`。

日誌預設輸出到終端。`--log-file` 將日誌寫入日誌目錄中以目前時間命名的檔案，`--log-file=<路徑>` 寫入指定的檔案。日誌目錄可以透過 `maa dir log` 取得。

每行日誌的開頭預設包含時間和級別。將環境變數 `MAA_LOG_PREFIX` 設定為 `Never` 會去掉它們，設定為 `Auto` 則只在寫入檔案時保留。

### MaaCore 的日誌

MaaCore 有自己的日誌，其中記錄了辨識和點選的細節，任務的執行結果不符合預期時可以查看。每台裝置的日誌分別儲存在日誌目錄旁邊的 `devices/<裝置>/debug/asst.log` 中，例如在 Linux 上：

```text
~/.local/state/maa/debug/                                  # maa dir log
~/.local/state/maa/devices/127.0.0.1_5555/debug/asst.log   # 地址為 127.0.0.1:5555 的裝置
~/.local/state/maa/devices/waydroid/debug/asst.log         # Waydroid
```

## 更新

```bash
maa update      # 更新 MaaCore 和資源
maa hot-update  # 只更新資源和活動資訊
maa self update # 更新 maa-cli 自身
```

- 活動資訊會在每次執行任務時自動更新。資源也可以自動更新，參見 [`resource.auto_update`](cli-config.md#資源)。
- 更新不會影響正在執行的任務，更新失敗時仍然可以使用已安裝的版本。
- 不要直接修改 MaaCore 和資源的安裝目錄中的檔案，這些檔案會被多個版本共用。需要修改資源時，請使用[自訂資源](config.md#自訂資源)。
- 透過套件管理器安裝的 maa-cli 和 MaaCore，需要透過套件管理器更新。
- `maa self update` 只會安裝更新的版本。從預發行版切換回穩定版時，使用 `maa self update stable --force`。

## 其他命令

| 命令 | 作用 |
| --- | --- |
| `maa list` | 列出所有自訂任務 |
| `maa activity [客戶端]` | 查看目前開放的活動和關卡，預設為官服 |
| `maa remainder <週期>` | 計算當天在[自訂週期](tasks.md#自訂週期)中的餘數，預設使用遊戲時間 |
| `maa dir <目錄>` | 輸出目錄的路徑，例如 `maa dir config` 輸出設定目錄 |
| `maa version` | 查看 maa-cli 和 MaaCore 的版本 |
| `maa init` | 建立 profile |
| `maa convert <輸入> [輸出]` | 在 TOML、YAML 和 JSON 之間轉換設定檔案的格式 |
| `maa import <檔案或 URL>` | 將檔案匯入設定目錄，檔案的類型透過 `-t` 指定，預設為任務檔案 |
| `maa migrate` | [遷移舊的設定](migration.md) |
| `maa cleanup` | 刪除快取、日誌、除錯檔案和 0.7 留下的不再使用的檔案，正在使用的裝置除外。會先列出這些檔案，直接按 Enter 即確認刪除 |

其他選項可以透過 `maa help <命令>` 查看。
