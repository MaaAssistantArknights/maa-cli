# 常見問題

## 無法連線裝置

1. 確認模擬器和遊戲已經啟動。除 `maa startup` 外的預先定義任務不會啟動遊戲。
2. 使用 ADB 連線時，執行 `adb devices` 確認能看到裝置，並且狀態為 `device`。沒有看到裝置時，先執行 `adb connect <地址>`。[模擬器的連接埠][emulator-ports]可能與 profile 中的 `address` 不同，多開時每個模擬器的連接埠也不同。
3. 使用 PlayCover 時，確認已經啟用 MaaTools，並且 `address` 中的連接埠與遊戲視窗標題列中的相同。如果遊戲視窗超出螢幕，PlayTools 可能無法提供畫面。請調高 macOS 的解析度，或者在 PlayCover 中調低遊戲的解析度。
4. 將解析度設定為 16:9，並且不低於 1280x720。日誌中出現 `UnsupportedResolution` 說明解析度不受支援。
5. 使用 `-vv` 再次執行，或者查看 [MaaCore 的日誌](usage.md#maacore-的日誌)。

## There is no profile `default`

還沒有建立 profile。執行 `maa init`，按照提示選擇遊戲客戶端和裝置類型。已經建立了其他名字的 profile 時，用 `-p <名字>` 選擇它。

## uses config v1, but config v2 is required

Profile 使用舊的 v1 格式，`maa fight` 等預先定義任務只支援 v2。請參考[遷移 v1 設定](migration.md#遷移-v1-設定)。

## has no effect any more, please remove it

0.8 不再讀取 `overlays/` 中的檔案。為了避免其中的限制悄悄失效，例如理智藥的數量，對應的預先定義任務會回報錯誤。請將需要的參數寫在命令列或者[自訂任務](tasks.md)中，然後刪除這個檔案。

## the activities of the game are unknown

使用 `on_side_story` 條件時需要活動資訊，執行 `maa hot-update` 下載。它通常在執行任務時自動更新，但是 `--dry-run` 不會更新。

## 看不到任務的進度

預設只輸出警告和錯誤，加上 `-v` 輸出進度，參見[日誌](usage.md#日誌)。

## 任務失敗

`Stuck at …` 列出 MaaCore 在失敗前等待的步驟。請在總結末尾的目錄中查看對應時間的截圖，搭配 [MaaCore 的日誌](usage.md#maacore-的日誌) `asst.log` 排查辨識和點選問題。

## 下載 MaaCore 或者資源失敗

參見[下載較慢](cli-config.md#下載較慢)。

## 在 macOS 上使用 `~/.config/maa` 作為設定目錄

maa-cli 在 macOS 上預設使用 `~/Library/Application Support/com.loong.maa/config`。設定環境變數 `XDG_CONFIG_HOME` 後，會使用其中的 `maa` 目錄：

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

也可以建立符號連結，這時不需要設定環境變數。如果預設的設定目錄已經存在，請先將它移動到 `~/.config/maa`：

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## 如何回報問題

請在 [GitHub][issues] 上提交 issue，並附上 `maa version` 的輸出、使用的設定檔案、加上 `-vv` 執行時的日誌，以及 [MaaCore 的日誌](usage.md#maacore-的日誌)。

提交前，請刪除其中的個人資訊。設定檔案中可能有帳號、上報使用的 ID 和 Mirror醬 的 CDK，MaaCore 的日誌中也會記錄帳號和上報使用的 ID。

辨識錯誤或者遊戲更新後任務卡住等問題，通常來自 MaaCore，請在 [MAA 的儲存庫][maa-issues]中回報。

[emulator-ports]: https://maa.plus/docs/zh-tw/manual/connection.html#模擬器連接埠相關文件
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
