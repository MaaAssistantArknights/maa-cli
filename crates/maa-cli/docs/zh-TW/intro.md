# 介紹

maa-cli 是 [MAA][maa-home] 的命令列工具，透過 MaaCore 自動完成明日方舟的日常任務。它不需要圖形介面，可以在 Linux、macOS 和 Windows 上使用，也可以放進腳本或者定時任務中執行。

## 功能

- **預先定義任務**：一條命令執行一個任務，例如 `maa fight 1-7` 刷理智，`maa copilot prts://12345` 抄作業。
- **自訂任務**：將日常任務寫在一個檔案中，用 `maa run daily` 依次執行。可以根據星期、時間和活動決定執行哪些任務，在執行時輸入關卡等參數，並依次登入多個帳號。
- **多種裝置**：支援 Android 模擬器和實機、macOS 上的 PlayCover、Linux 上的 Waydroid。可以自動啟動遊戲，在斷線後重新登入。
- **安裝和更新**：安裝和更新 MaaCore、資源以及 maa-cli 自身。

## 快速預覽

```bash
maa install                # 安裝 MaaCore 和資源
maa init                   # 選擇遊戲客戶端和連線方式
maa startup                # 啟動遊戲並登入
maa fight 1-7 --times 1    # 刷一次 1-7
```

## 文件

- [安裝](install.md)：安裝 maa-cli 和 MaaCore，執行第一個任務
- [使用](usage.md)：執行任務，查看結果和日誌，更新
- [設定](config.md)：設定目錄和 profile，包括客戶端、裝置和上報
- [自訂任務](tasks.md)：編寫任務檔案，包括條件、輸入和多個帳號
- [CLI 設定](cli-config.md)：更新通道、下載地址和資源更新方式
- [從 0.7 升級](migration.md)：不相容的變化，遷移 v1 設定和 WPF GUI 的任務
- [常見問題](faq.md)

[maa-home]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/
