# 排程執行和背景服務

- [排程執行](#排程執行)：每天在指定時間執行自訂任務，無需啟動背景服務。
- [背景服務](#背景服務)：關閉提交任務的終端機後繼續執行，或讓同一裝置上的任務排隊執行。

## 排程執行

以[快速入門](02-quickstart.md#自訂任務)中的 `daily` 為例。排程執行時，maa-cli 不會詢問關卡，預設選擇 1-7。先用 `--batch` 模擬無人操作時的輸入方式，配合 `--dry-run` 預覽任務：

```bash
maa run daily --batch --dry-run
```

檢查通過後，新增排程，每天按本機時間在 04:30 和 16:30 各執行一次 `daily`：

```bash
maa schedule add daily --at 04:30 --at 16:30
```

要限定執行日期，在任務檔案中設定[條件](06-tasks.md#條件)。排程和條件預設都按本機時間，設定了 `timezone: Game` 的條件按[遊戲時間](06-tasks.md#時區)判斷。

### 管理排程

| 指令 | 用途 |
| --- | --- |
| `maa schedule list` | 列出排程名稱、執行時間和指令 |
| `maa schedule add <任務> --at <時間>` | 新增排程或替換同名排程 |
| `maa schedule remove <名稱>` | 按排程名稱刪除排程 |

排程名稱預設為任務名稱，只能包含英文字母、數字、`-` 和 `_`。任務名稱含中文等不支援的字元時，須用 `--name` 指定排程名稱。

修改時間時，用同名排程替換原排程，重新列出所有時間和參數。在 macOS 上，替換或刪除排程會停止該排程正在執行的任務。

### 傳遞參數給排程

`--` 後面的參數會傳給 `maa run`。同一排程的所有執行時間共用一組參數。例如，早晚都用 `main` 這份 profile 執行 `daily`：

```bash
maa schedule add daily --at 07:00 --at 17:00 -- -p main
```

如果早晚要刷不同的關卡，用 `--name` 給同一個任務建立兩個排程，分別用 [`-S`](06-tasks.md#預先作答) 指定關卡：

```bash
maa schedule add daily --name morning --at 07:00 -- -S stage=1-7
maa schedule add daily --name evening --at 17:00 -- -S stage=2-5
```

`morning` 和 `evening` 不會替換原來的 `daily` 排程。如果希望根據實際執行時間選擇關卡，也可以在任務檔案中使用 [`overrides`](06-tasks.md#依條件修改參數)。

### 錯過的排程

- 電腦睡眠：喚醒後補跑一次。
- 電腦關機：Linux 和 Windows 在下次登入後補跑，macOS 不補跑。

## 背景服務

在一個終端機中啟動服務：

```bash
maa daemon serve
```

保持該終端機開啟。在另一個終端機中提交 `daily` 並查看進度：

```bash
maa run daily -d
maa watch
```

服務啟動後，其他終端機中的任務會自動交給服務執行。`-d` 決定提交任務的終端機是否等待任務結束：

- 加 `-d`：提交成功後指令立即返回，關閉提交任務的終端機不影響執行。用 `maa watch` 或 `maa ps` 確認執行結果。
- 不加 `-d`：指令等待任務結束，關閉提交任務的終端機會取消任務。

在執行 `maa daemon serve` 的終端機中按 `Ctrl+C` 會停止所有任務並結束服務。無需保留終端機時，可將服務設為[登入時自動啟動](#登入時自動啟動)。

### 查看和取消任務

| 指令 | 用途 |
| --- | --- |
| `maa ps` | 列出執行中、排隊中和最近結束的任務及其編號 |
| `maa watch [編號]` | 查看目前進度與已有結果，繼續追蹤執行情況 |
| `maa cancel [編號]...` | 取消一個或多個任務，不關閉遊戲 |

例如，在 `maa ps` 中查到執行編號為 `3`，就可以用 `maa watch 3` 查看各帳號已完成的任務和目前的作戰進度。如果遊戲斷線後自動登入成功，還會顯示該帳號重新登入的次數。執行結束後，用同一個指令查看任務摘要和錯誤訊息。

背景服務保留最近 100 次已結束的執行紀錄，重新啟動後會清空。

只有一個未結束的任務時，可省略編號。在 `maa watch` 中按 `Ctrl+C` 只結束查看，不會取消任務。

### 任務排隊和裝置連線

同一裝置上的多個 `maa run` 按提交順序執行，不同裝置互不影響。內建任務、螢幕擷取與點選需要特定的遊戲畫面，不參與排隊。裝置正在執行其他任務時，這些指令會直接顯示錯誤。

任務成功且遊戲未關閉時，服務預設保留裝置連線 5 分鐘，供下一個任務沿用。期間其他 MAA 程式無法使用該裝置。啟動或安裝服務時，可用 `--idle-timeout` 設定保留時間（秒），設為 `0` 則不保留連線。

### 登入時自動啟動

如果已手動啟動 `maa daemon serve`，先停止它，再安裝系統服務：

```bash
maa daemon install
```

安裝後服務立即啟動，以後每次登入時自動啟動。

| 指令 | 用途 |
| --- | --- |
| `maa daemon install` | 安裝並啟動服務，支援 `--idle-timeout`；再次執行會覆蓋原設定 |
| `maa daemon status` | 查看安裝和執行狀態 |
| `maa daemon start` | 啟動服務 |
| `maa daemon stop` | 停止服務，下次登入時仍會自動啟動 |
| `maa daemon restart` | 重新啟動服務 |
| `maa daemon uninstall` | 停止並刪除服務 |

在 Windows 上，停止或重新啟動服務會立即終止正在執行的任務。

### 更新 maa-cli 之後

更新後首次在終端機執行 maa-cli 時，如果背景服務仍在使用其他版本，會提醒你手動重新啟動。更新不會自動重新啟動服務，也不會中斷正在執行的任務。

下次連線時，如果 maa-cli 和背景服務的版本不同，但通訊協定相容，maa-cli 會發出警告並繼續使用該服務。如果通訊協定不相容，指令會回報錯誤，不會改在本機執行任務。即使連線成功，舊版服務也可能因與新版 Worker 的通訊協定不相容而無法啟動任務。

更新前，請用 `maa ps` 確認執行中和排隊中的任務都已結束。更新後，請依啟動方式重新啟動服務。

- 系統服務：執行 `maa daemon restart`。
- 手動啟動的服務：按 `Ctrl+C` 結束，再執行 `maa daemon serve`。

## 執行環境

排程任務和系統服務不會讀取目前終端機臨時設定的環境變數。

- Linux 和 macOS：maa-cli 在新增排程或安裝服務時儲存以下環境變數。變數更改後，重新新增同名排程或重新安裝服務。
- Windows：使用登入時的環境變數。

<details>
<summary>Linux 和 macOS 儲存的環境變數</summary>

- `PATH` 和代理伺服器變數
- 以 `MAA_` 開頭的變數
- `XDG_*_HOME`
- `ANDROID_HOME` 和 `ANDROID_*_HOME`

</details>

使用 Waydroid 時，須在圖形桌面的終端機中新增排程或安裝服務，不能透過 SSH 設定。

在 Linux 上透過 SSH 設定的排程和服務可能在登出後停止。執行 `loginctl enable-linger` 可讓它們在登出後繼續執行。

## 查看日誌

排程任務和背景服務的日誌不輸出到終端機。Linux 使用 `journalctl` 查詢；macOS 和 Windows 先用 `maa dir log` 查看日誌目錄，再開啟對應檔案。下表以排程 `daily` 為例。

| 日誌 | Linux | macOS 和 Windows |
| --- | --- | --- |
| 排程 | `journalctl --user -u maa-schedule-daily` | `schedule-daily.log` |
| 背景服務 | `journalctl --user -u maa-daemon` | `daemon.log` |
