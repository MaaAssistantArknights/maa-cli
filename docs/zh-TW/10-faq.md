# 常見問題

## 無法連線到裝置

先確認裝置已連線、遊戲已啟動。除 `maa startup` 外，內建任務不會自動啟動模擬器和遊戲。如果用 `maa startup` 也無法連線，檢查 profile 中 `[device]` 下的 `type` 是否與[實際裝置](04-devices.md)一致。

接下來只需檢查你使用的連線方式：

- **ADB**：執行 `adb devices`。裝置應出現在清單中，狀態為 `device`。如果透過網路連線但清單中沒有這台裝置，先執行 `adb connect <位址>`。如果指定了 `address`，請核對[模擬器連接埠][emulator-ports]。多開時每個執行個體的連接埠不同。
- **PlayCover**：在 PlayCover 中啟用 MaaTools。檢查 `address` 中的連接埠是否與遊戲視窗標題列顯示的一致。

如果日誌中出現 `UnsupportedResolution`，請將遊戲畫面的長寬比設為 16:9，解析度不低於 1280 × 720。

仍然無法連線時，在原指令後加上 `-vv` 再執行一次，例如 `maa startup -vv`，並查看 [MaaCore 的日誌](05-commands.md#maacore-的日誌)。

## There is no profile `default`

沒有指定 profile 時，maa-cli 會尋找名為 `default` 的設定。初次使用請先[建立 profile](02-quickstart.md#建立-profile)。

如果已經建立了其他名稱的 profile，用 `-p` 指定名稱。例如，使用 `profiles/phone.toml` 啟動遊戲：

```bash
maa startup -p phone
```

## uses config v1, but config v2 is required

`maa fight` 等內建任務需要 v2 profile。maa-cli 會把沒有版本號碼的設定檔當作 v1 讀取。

- 如果沿用的是 0.7 的設定，請[移轉到 v2](09-migration.md#移轉-v1-設定)，不能只改版本號碼。
- 如果檔案已經按 v2 格式編寫，檢查是否遺漏了版本號碼。TOML 檔案應在第一個表頭之前寫明 `version = 2`。

## has no effect any more, please remove it

0.8 不再讀取 `overlays/` 中的內建任務參數。為了避免理智藥用量上限等設定失效後任務仍繼續執行，maa-cli 檢測到對應的舊檔案時會顯示錯誤並停止。

先把需要保留的參數寫進指令列或[自訂任務](06-tasks.md)，再移走顯示錯誤中列出的檔案。

## the activities of the game are unknown

任務用 `on_side_story` 判斷活動是否開放，但本機還沒有活動資訊。正常執行任務時會自動下載，使用 `--dry-run` 預覽時則不會。

先更新活動資訊，再重新預覽：

```bash
maa hot-update
```

## 看不到任務的進度

預設情況下，任務進度顯示在終端機裡。根據啟動任務時使用的選項，檢查進度會顯示在哪裡：

| 啟動時的設定 | 如何查看進度 |
| --- | --- |
| `-d` | 任務在背景執行。用 `maa watch` 查看；如果有多個任務，先用 `maa ps` 查編號，再執行 `maa watch <編號>` |
| `--log-file` | 查看指定的日誌檔。未指定檔名時，用 `maa dir log` 尋找[日誌目錄](05-commands.md#日誌) |
| `-q` 或 `MAA_LOG` 設為 `Warn`、`Error` | 進度資訊被篩除。下次執行時移除 `-q`，或取消 `MAA_LOG` 設定 |

## 下載 MaaCore 或資源失敗

如果日誌顯示無法連線 GitHub，可以[設定代理伺服器或更換下載來源](08-update.md#下載較慢)，再重試原指令。

## 在 macOS 上使用 `~/.config/maa` 作為設定目錄

macOS 的預設設定目錄是 `~/Library/Application Support/com.loong.maa/config`。如果已有設定，先把原目錄中的檔案移轉到 `~/.config/maa`，再選擇以下一種方式。

**只更改 maa-cli 的設定目錄**，設定 `MAA_CONFIG_DIR`：

```bash
export MAA_CONFIG_DIR="$HOME/.config/maa"
```

**讓遵循 XDG 約定的程式共用 `~/.config`**，設定 `XDG_CONFIG_HOME`。maa-cli 會在這個目錄下尋找 `maa` 子目錄：

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

**不修改環境變數**，可以讓預設目錄指向 `~/.config/maa`。先用 `maa dir config` 確認目前使用的是預設路徑。如果該路徑已有目錄，請先將它移走，避免在目錄內建立同名連結。

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## 回報問題

- 遊戲畫面辨識錯誤、遊戲更新後任務卡住等問題，請到 [MAA 儲存庫][maa-issues]回報。
- 指令、設定、安裝和更新等問題，請到 [maa-cli 儲存庫][issues]回報。

請說明你執行了什麼指令、預期結果和實際結果，並附上 `maa version` 的輸出、相關的 profile 和任務檔案，以及加上 `-vv` 後的日誌。涉及遊戲操作時，請同時附上 [MaaCore 的日誌](05-commands.md#maacore-的日誌)。

**發佈前請刪去設定和日誌中的帳號名稱、回報 ID 和 Mirror醬 CDK。**

[emulator-ports]: https://maa.plus/docs/zh-tw/manual/connection.html#模擬器連接埠相關文件
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
