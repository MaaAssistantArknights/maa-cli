# 使用

::: important Translation Required
This page is outdated and maybe still in Simplified Chinese. Translation is needed.
:::

maa-cli 主要功能是通过调用 MaaCore，自动化完成明日方舟的游戏任务。此外，为了方便使用，maa-cli 还提供了管理 MaaCore 的功能。

## 管理 MaaCore

maa-cli 可以安装和更新 MaaCore 及资源，只需运行以下命令：

```bash
maa install # 安装 MaaCore 及资源
maa update # 更新 MaaCore 及资源
```

更新会将新版本安装到单独的目录，完成后再切换，因此不会影响正在运行的任务，更新失败时也可以继续使用已安装的版本。不再使用的旧版本会在之后的更新中自动删除。不同版本之间会共用没有变化的文件，请不要直接修改安装目录中的文件。

当前版本所在的目录可以通过 `maa dir library` 和 `maa dir resource` 获取，每次更新后都会变化。

## 更新 maa-cli 自身

maa-cli 可以更新自身，只需运行以下命令：

```bash
maa self update
```

**注意**：使用包管理器安装 maa-cli 的用户请使用包管理器更新 maa-cli，此命令在这些用户中无效。

默认只在所选 channel 的版本比当前版本新时才会更新。如果需要安装所选 channel 的版本，即使它比当前版本旧（例如从 nightly 切回 stable），可以加上 `--force`。版本相同时仍会跳过：

```bash
maa self update stable --force
```

## 初始化配置

一旦完成了 MaaCore 的安装，通常情况下，你无需额外配置就可以直接运行任务。默认配置可能不适用于所有用户，因此你可以通过以下命令来初始化配置：

```bash
maa init
```

這個命令以互動方式建立 `version = 2` 的 profile，其中包括遊戲客戶端和連線方式。預設寫入 `profiles/default.toml`，可以用 `--name` 換一個名字。已有 `version = 1` 或沒有寫版本的任務檔案時，不會直接建立預設的 profile，因為這些任務檔案不能和它一起使用，需要先[遷移](#遷移-v1-設定)。

## 运行任务

完成 MaaCore 的安装和配置后，你可以运行任务了。maa-cli 支持两种类型的任务：预定义任务和自定义任务。

### 预定义任务

对于常见任务，maa-cli 提供了一些预定义的任务：

- `maa startup`: 启动游戏并进入主界面。
- `maa closedown`: 关闭游戏客户端。使用 Waydroid 时，加上 `--runtime` 会同时停止 Waydroid。
- `maa fight [stage]`: 运行战斗任务，`[stage]` 是关卡名称，例如 `1-7`；留空选择上次或者当前关卡。
- `maa copilot <maa_uri>...`: 自动抄作业，其中 `<maa_uri>` 是作业的 URI，多个 URI 会依次执行，`maa_uri` 可以是 `maa://1234` 或者 本地文件路径 `./1234.json`。
- `maa ssscopilot <maa_uri>`: 自动保全派驻，其中 `<maa_uri>` 是保全派驻作业的 URI。
- `maa roguelike <theme>`: 自动集成战略，`<theme>` 是集成战略的主题，可选值为 `Phantom`，`Mizuki`，`Sami`，`Sarkaz` 以及 `JieGarden`.
- `maa reclamation <theme>`: 自动生息演算，`<theme>` 是生息演算的主题，目前仅 `Tales` 主题可用。

上述任务接受一些参数，你可以通过 `maa <task> --help` 来查看具体的参数。

预定义任务需要 `version = 2` 的 profile，客户端、账号和上报设置都从 profile 中读取。除 `maa startup` 外，这些任务直接操作当前的游戏，不会启动游戏或切换账号。

使用 `maa copilot 'prts://s12345' --raid auto` 可依照作業集內每份作業宣告的難度執行普通和／或突襲；未宣告難度時按普通處理。作業集使用多作業模式，請從同一區域的關卡地圖開始。預設仍為 `--raid normal`。

如果你想要打开游戏，使用 3 个理智药刷 BB-7，然后关闭游戏，你可以运行以下命令：

```bash
maa startup && maa fight BB-7 -m 3 && maa closedown
```

### 自訂任務

由於 MAA 支援的任務繁多，maa-cli 無法提供所有任務的預先定義選項。此外，你可能需要像上面的例子一樣執行多個任務。自訂任務可以組合不同的任務，根據條件決定是否執行某個任務以及使用的參數，並且可以依次登入多個帳號，因此適合自動化日常任務。自訂任務透過設定檔案定義，設定檔案的位置和編寫方式請參考[自訂任務文件][custom-task]。

編寫好設定檔案後，你可以透過 `maa run <task>` 執行自訂任務，其中 `<task>` 是不包括副檔名的檔名：

```bash
maa run daily --dry-run    # 預覽將要執行的任務
maa run daily              # 執行 `daily` 任務
maa run daily -p mumu      # 使用名為 `mumu` 的 profile
maa run daily -S stage=1-7 # 提前回答 `id` 為 `stage` 的輸入
```

`--dry-run` 不會連線裝置，只會列出每個帳號的任務、最終的參數以及跳過任務的原因。輸出中的帳號和上報 ID 只保留首尾的字元。

執行過程中按下 `Ctrl+C` 會停止目前的任務並退出，遊戲保持目前狀態。如果有任務執行失敗，`maa run` 會以非零狀態退出。

### 遷移 v1 設定

沒有寫 `version` 的 profile 和任務檔案使用 v1 格式。它們仍然可以用 `maa run` 執行，但 0.9 將不再支援。一次執行中，profile 和任務檔案的版本必須相同。下面的命令把它們轉換成 v2 格式，並預覽轉換後的任務：

```bash
cd "$(maa dir config)"
maa migrate v1 profile profiles/default.toml profiles/main-v2.toml
maa migrate v1 task tasks/daily.yaml tasks/daily-v2.yaml
maa run daily-v2 -p main-v2 --dry-run
```

- 每次轉換一個檔案，原檔案保持不變，註解不會複製到新檔案中。
- 新檔案必須使用不同的名字。只有副檔名不同時會報錯，因為 maa-cli 只會讀取其中一個。
- 客戶端、上報設定和外部環境在 v2 中由 profile 決定。轉換後會列出需要在 profile 中核對的設定。
- 任務檔案中有 v2 無法表達的內容時，例如執行時選擇客戶端，會指出對應的位置，不寫入任何檔案。

### 遷移 WPF GUI 任務

`maa migrate wpf gui.json` 會在同一目錄產生 `gui.toml`。產生的任務檔案使用 v2 格式。客戶端由 profile 決定，命令會提示 GUI 使用的是哪個客戶端，請確認 profile 與它一致。這項功能仍在實驗階段，執行任務前請檢查產生的設定。若輸出檔案已存在，命令會報錯並保留原檔。可用 `maa migrate wpf gui.json daily.yaml` 指定新的輸出路徑。

### 任务总结

不管是预定义任务还是自定义任务，maa-cli 都会在任务运行结束后输出任务的总结信息，
其包括每个子任务的运行时间（开始时间、结束时间、运行时长）。对于部分任务，还会输出任务的结果汇总：

- `fight` 任务: 关卡名称，次数，消耗理智药个数以及掉落统计；
- `infrast`: 各设施进驻的干员，对于制造站和贸易站，还会包括产物类型；
- `recruit`: 每次公招的 tag ，星级以及状态，以及总共的招募次数；
- `roguelike`: 探索次数，投资次数。

有多个账号时，任务总结按账号分组。如果你不想要任务总结，可以通过 `--no-summary` 参数来关闭。

### 任务日志

maa-cli 会输出日志，日志输出级别从低到高分别为 `Error`，`Warn`，`Info`，`Debug` 和 `Trace`。默认的日志输出级别为 `Warn`。日志级别可以通过 `MAA_LOG` 环境变量来设置，例如 `MAA_LOG=debug`。你也可以通过 `-v` 或者 `-q` 来增加或者减少日志输出级别。

maa-cli 默认会向标准误 (stderr) 输出日志。`--log-file` 选项可以将日志输出到文件中，日志保存在 `$(maa dir log)/YYYY/MM/DD/HH-MM-SS.log` 中，其中 `$(maa dir log)` 是日志目录，你可以通过 `maa dir log` 获取。你也可以通过 `--log-file=path/to/log` 来指定日志文件的路径。

默认情况下，所有输出的日志会包含时间戳和日志级别的前缀。你可以通过环境变量 `MAA_LOG_PREFIX` 来改变这个行为。设置为 `Always` 时，总是会包含前缀，设置为 `Auto` 时输出到日志文件时会包含前缀，而输出到 stderr 时不会包含前缀，而设置为 `Never` 时即使是写入日志文件时也不会包含前缀。

MaaCore 的日誌和除錯圖片儲存在 `$(maa dir log)/../devices/<device>/debug` 中，其中 `<device>` 由裝置的地址決定，例如 `127.0.0.1_16384`，使用 Waydroid 時為 `waydroid`。使用 v1 設定時，MaaCore 的日誌儲存在 `$(maa dir log)` 中。

### 其他子命令

除了上述的命令外，maa-cli 还提供了其他一些子命令：

- `maa list`: 列出所有可用的任务；
- `maa dir <dir>`: 获取特定目录的路径，比如 `maa dir config` 可以用来获取配置目录的路径;
- `maa version`: 获取 `maa-cli` 以及 `MaaCore` 的版本信息；
- `maa convert <input> [output]`: 将 `JSON`，`YAML` 或者 `TOML` 格式的文件转换为其他格式;
- `maa complete <shell>`: 生成自动补全脚本;
- `maa activity [client]`: 获取游戏的当前活动信息，`client` 是客户端类型，默认为 `Official`。
- `maa cleanup`: 清除 `maa-cli` 和 `MaaCore` 的快取。按 Enter 或使用 `--batch` 會確認刪除列出的檔案，輸入 `n` 或提前結束輸入會保留檔案。
- `maa import <file> [-t <type>]:` 导入配置文件，`file` 是配置文件的路径。`-t` 选项可以指定配置文件的类型，如 `cli`, `profile`, `infrast` 等。

更多命令的使用方法可以通过 `maa help` 查看，具体命令的使用方法可以 通过 `maa help <command>` 查看。

[custom-task]: config.md#自訂任務
