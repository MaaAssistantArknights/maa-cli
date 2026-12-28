# maa-cli 使用指南

maa-cli 是 [MAA](https://github.com/MaaAssistantArknights/MaaAssistantArknights/) 的指令列工具，支援 Linux、macOS 和 Windows。

進入明日方舟主畫面後，執行 `maa fight 1-7 --times 1`，MAA 就會用代理指揮打一次 1-7。你也可以把基建換班、作戰、公開招募和領取獎勵寫進一份任務檔案，用一個指令依序完成，也可以排定每天執行的時間。

## 初次使用

1. [安裝 maa-cli 和 MaaCore](01-install.md)。你在終端機裡用 maa-cli 下達指令，MaaCore 負責辨識遊戲畫面、模擬點選。
2. [連線到裝置，執行第一個任務](02-quickstart.md)。繁中服玩家請先在 profile 設定 `client_type = "txwy"`，再啟動遊戲、刷 1-7，最後把日常任務組合起來。

如果你用的是 0.7 版，請先看[升級指南](09-migration.md)，瞭解哪些指令和設定需要修改。

也可以讓 AI agent 協助安裝和設定。請將以下提示貼給 AI 助理：

```text
請閱讀 https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/docs/agent.md，幫我設定 maa-cli。
```

## 日常使用

| 我想…… | 看這裡 |
| --- | --- |
| 刷關卡、抄作業，或查看任務結果 | [指令](05-commands.md)列出了內建任務、常用選項和日誌位置。 |
| 根據日期或活動選擇關卡，給多個帳號安排任務 | [自訂任務](06-tasks.md)介紹如何在檔案中編排任務，再用 `maa run` 執行。 |
| 每天定時執行任務，或關掉終端機後繼續執行 | [排程執行和背景服務](07-background.md)介紹如何管理排程、查看進度和取消任務。 |

## 設定與維護

- [設定](03-profile.md)：尋找設定檔，選擇遊戲用戶端和帳號，設定資料回報。
- [裝置](04-devices.md)：連接實機或模擬器，設定模擬器的啟動方式、螢幕擷取與觸控。
- [更新](08-update.md)：分別更新 maa-cli、MaaCore 和遊戲資源，選擇更新通道和下載來源。
- [從 0.7 升級](09-migration.md)：移轉舊版設定，匯入 WPF GUI 的任務。
- [常見問題](10-faq.md)：排除連線、設定和下載問題，或向開發者回報。
