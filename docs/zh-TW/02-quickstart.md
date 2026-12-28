# 快速入門

先用 maa-cli 啟動明日方舟，再試試刷 1-7。開始前，請[安裝 maa-cli 和 MaaCore](01-install.md)，並在要使用的裝置上安裝遊戲，手動登入一次。

## 建立 profile

maa-cli 把裝置、遊戲用戶端和帳號等設定儲存在一份設定檔裡，稱為 *profile*。

在下表中找到你的裝置，只需執行對應的指令。指令會建立名為 `default` 的 profile，並顯示檔案路徑。記下這個路徑，稍後選擇遊戲用戶端時可能會用到。

| 裝置 | 建立指令 | 連線前的準備 |
| --- | --- | --- |
| Windows · [MuMu 模擬器](04-devices.md#mumu-模擬器) | `maa init MuMu` | 在模擬器設定中開啟本機 ADB 偵錯 |
| Windows · [雷電模擬器](04-devices.md#雷電模擬器) | `maa init LDPlayer` | 在模擬器設定中開啟本機 ADB 偵錯 |
| Windows · [騰訊應用寶](04-devices.md#mumu-模擬器-pro-和騰訊應用寶) | `maa init Androws` | 手動啟動模擬器 |
| macOS · [MuMu 模擬器 Pro](04-devices.md#mumu-模擬器-pro-和騰訊應用寶) | `maa init MuMuPro` | 手動啟動模擬器 |
| macOS · [PlayCover](04-devices.md#playcover) | `maa init PlayCover` | 在 PlayCover 中啟用 MaaTools |
| Linux · [Waydroid](04-devices.md#waydroid) | `maa init Waydroid` | 安裝 Waydroid，設定解析度，另行安裝 `adb` |
| [Android Emulator 或 ModAVD](04-devices.md#android-emulator) | `maa init AVD` | 在 profile 中填寫虛擬裝置名稱 `avd_name`，或手動啟動模擬器 |
| [Android 實機和其他模擬器](04-devices.md#實機和其他-android-模擬器) | `maa init Generic` | 安裝 `adb`，開啟 ADB 偵錯，連接實機或啟動模擬器 |

### 選擇遊戲用戶端

**繁中服請選 `txwy`。** 用文字編輯器開啟剛才建立的 profile，在 `[device]` 之前加入以下這一行。如果已經有 `client_type`，請直接修改原本的值，並移除行首的 `#`。

```toml
client_type = "txwy"
```

省略 `client_type` 時，maa-cli 會啟動陸服官方版（`Official`）。玩陸服官方版的玩家可以直接[啟動遊戲](#啟動遊戲)。如果你玩的是 B 服，請改用：

```toml
client_type = "Bilibili"
```

其他伺服器的可用值見[用戶端對照表](03-profile.md#用戶端)。檔案中其餘以 `#` 開頭的行都是註解，未指定的選項沿用預設值。

## 啟動遊戲

```bash
maa startup
```

maa-cli 會連線到裝置，啟動遊戲並登入。Windows 上的 MuMu 和雷電、Linux 上的 Waydroid，以及已指定 `avd_name` 的 Android Emulator 都可以由 maa-cli [自動啟動](04-devices.md#啟動與停止模擬器)。

看到遊戲主畫面後，請等指令執行完畢，先別關閉遊戲。如果連線失敗，依照[無法連線到裝置](10-faq.md#無法連線到裝置)中的步驟檢查。

## 執行任務

### 內建任務

先用代理指揮打一次 1-7。如果還沒解鎖這關的代理指揮，換成已解鎖的關卡。

```bash
maa fight 1-7 --times 1
```

`--times 1` 限制作戰次數。省略這個選項時，MAA 會反覆刷這關，直到理智用完。其他內建指令見[內建任務](05-commands.md#內建任務)。

### 自訂任務

如果想在作戰後自動領取任務獎勵，可以把兩項任務寫進同一個檔案。先查看設定目錄的位置：

```bash
maa dir config
```

在這個目錄下建立 `tasks/daily.yaml`。如果還沒有 `tasks` 目錄，先建立它。

```yaml
version: 2
tasks:
  - type: Fight
    params:
      times: 1
    inputs:
      stage: { id: stage, default: "1-7" }
  - type: Award
```

任務名稱就是不含副檔名的檔名。先預覽 `daily`，提示選擇關卡時按 Enter 鍵使用預設值 `1-7`，也可以輸入其他關卡名稱：

```bash
maa run daily --dry-run
```

預覽不會連線到裝置，也不會儲存這次輸入。確認任務順序後，任選一種方式執行：

- `maa run daily`：按提示輸入關卡，或按 Enter 鍵使用預設值。
- `maa run daily -S stage=1-7`：直接在指令中[指定關卡](06-tasks.md#預先作答)，跳過輸入提示。

兩種方式都會啟動遊戲並登入，作戰一次，領取任務獎勵，最後關閉遊戲。

## 下一步

- [自訂任務](06-tasks.md)：根據日期或活動選擇關卡，或依序登入多個帳號。
- [排程執行](07-background.md#排程執行)：讓 `daily` 每天在指定時間自動執行。
- [更新](08-update.md)：遊戲更新後，下載辨識新關卡和新幹員所需的資源。
