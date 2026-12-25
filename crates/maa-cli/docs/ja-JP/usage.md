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

このコマンドは、ゲームクライアントと接続方法を含む `version = 2` の profile を対話形式で作成します。デフォルトでは `profiles/default.toml` に書き込みます。別の名前にするには `--name` を使います。`version = 1` またはバージョンのないタスクファイルがある場合、それらは新しい profile と一緒に使えないため、デフォルトの profile はすぐには作成されません。先に[移行](#v1-の設定を移行する)してください。

## 运行任务

完成 MaaCore 的安装和配置后，你可以运行任务了。maa-cli 支持两种类型的任务：预定义任务和自定义任务。

### 预定义任务

对于常见任务，maa-cli 提供了一些预定义的任务：

- `maa startup`: 启动游戏并进入主界面。
- `maa closedown`: 关闭游戏客户端。使用 Waydroid 时，加上 `--runtime` 会同时停止 Waydroid。
- `maa fight [stage]`: 运行战斗任务，`[stage]` 是关卡名称，例如 `1-7`；留空选择上次或者当前关卡。
- `maa copilot <maa_uri>...`: 自动抄作业，其中 `<maa_uri>` 是作业的 URI，多个 URI 会依次执行，`maa_uri` 可以是 `maa://1234` 或者 本地文件路径 `./1234.json`。
- `maa ssscopilot <maa_uri>`: 自动保全派驻，其中 `<maa_uri>` 是保全派驻作业的 URI。
- `maa roguelike <theme>`: 自动集成战略，`<theme>` 是集成战略的主题，可选值为 `Phantom`，`Mizuki`，`Sami`，`Sarkaz` 以及 `JieGarden`。
- `maa reclamation <theme>`: 自动生息演算，`<theme>` 是生息演算的主题，目前仅 `Tales` 主题可用。

上述任务接受一些参数，你可以通过 `maa <task> --help` 来查看具体的参数。

预定义任务需要 `version = 2` 的 profile，客户端、账号和上报设置都从 profile 中读取。除 `maa startup` 外，这些任务直接操作当前的游戏，不会启动游戏或切换账号。

`maa copilot 'prts://s12345' --raid auto` を使うと、作戦集内の各作戦で指定された難易度に従って通常・強襲を実行します。難易度の指定がない場合は通常として扱います。作戦集は複数作戦モードを使用するため、同じエリアのステージマップから開始してください。既定値は引き続き `--raid normal` です。

如果你想要打开游戏，使用 3 个理智药刷 BB-7，然后关闭游戏，你可以运行以下命令：

```bash
maa startup && maa fight BB-7 -m 3 && maa closedown
```

### カスタムタスク

MAA は多くのタスクに対応しているため、maa-cli はそのすべてを定義済みタスクとして提供できません。また、上の例のように複数のタスクを実行したいこともあります。カスタムタスクでは、さまざまなタスクを組み合わせ、タスクを実行するかどうかと使用するパラメータを条件で決め、複数のアカウントに順番にログインできるため、日課の自動化に適しています。カスタムタスクは設定ファイルで定義します。設定ファイルの場所と書き方は[カスタムタスクのドキュメント][custom-task]を参照してください。

カスタムタスクは `maa run <task>` で実行します。`<task>` は拡張子を除いたファイル名です：

```bash
maa run daily --dry-run    # 実行するタスクをプレビューする
maa run daily              # `daily` タスクを実行する
maa run daily -p mumu      # `mumu` という名前の profile を使用する
maa run daily -S stage=1-7 # `id` が `stage` の入力に事前に回答する
```

`--dry-run` はデバイスに接続せず、アカウントごとのタスク、最終的なパラメータ、タスクをスキップする理由だけを表示します。アカウントとレポート ID は最初と最後の文字だけが表示されます。

実行中に `Ctrl+C` を押すと、現在のタスクを停止して終了します。ゲームはそのままの状態で残ります。失敗したタスクがある場合、`maa run` は 0 以外の終了ステータスで終了します。

### v1 の設定を移行する

`version` のない profile とタスクファイルは v1 形式です。`maa run` ではまだ使えますが、0.9 でサポートを終了します。1 回の実行では、profile とタスクファイルのバージョンが同じでなければなりません。次のコマンドは、これらを v2 形式に変換し、変換後のタスクをプレビューします：

```bash
cd "$(maa dir config)"
maa migrate v1 profile profiles/default.toml profiles/main-v2.toml
maa migrate v1 task tasks/daily.yaml tasks/daily-v2.yaml
maa run daily-v2 -p main-v2 --dry-run
```

- 1 回に 1 つのファイルを変換し、元のファイルはそのまま残します。コメントは新しいファイルにコピーされません。
- 新しいファイルには別の名前が必要です。拡張子だけが異なる場合は、maa-cli が片方しか読み込まないため、エラーになります。
- v2 では、クライアント、レポート設定、外部環境は profile で決まります。変換後、profile で確認が必要な設定が一覧表示されます。
- 実行時のクライアント選択など、v2 で表現できない内容がタスクファイルにある場合は、その位置を示し、何も書き込みません。

### WPF GUI のタスクを移行する

`maa migrate wpf gui.json` は同じディレクトリに `gui.toml` を作成します。作成されるタスクファイルは v2 形式です。クライアントは profile で決まるため、GUI で使用しているクライアントが表示されます。profile と一致しているか確認してください。実験的な機能のため、タスクを実行する前に設定を確認してください。出力ファイルがすでに存在する場合は上書きせずにエラーで終了します。別の出力先を指定するには `maa migrate wpf gui.json daily.yaml` を実行してください。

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

MaaCore のログとデバッグ画像は `$(maa dir log)/../devices/<device>/debug` に保存されます。`<device>` は `127.0.0.1_16384` のようにデバイスのアドレスで決まり、Waydroid の場合は `waydroid` です。v1 の設定を使用する場合、MaaCore のログは `$(maa dir log)` に保存されます。

### 其他子命令

除了上述的命令外，maa-cli 还提供了其他一些子命令：

- `maa list`: 列出所有可用的任务；
- `maa dir <dir>`: 获取特定目录的路径，比如 `maa dir config` 可以用来获取配置目录的路径;
- `maa version`: 获取 `maa-cli` 以及 `MaaCore` 的版本信息；
- `maa convert <input> [output]`: 将 `JSON`，`YAML` 或者 `TOML` 格式的文件转换为其他格式;
- `maa complete <shell>`: 生成自动补全脚本;
- `maa activity [client]`: 获取游戏的当前活动信息，`client` 是客户端类型，默认为 `Official`。
- `maa cleanup`: `maa-cli` と `MaaCore` のキャッシュを削除します。Enter を押すか `--batch` を指定すると、一覧のファイルを削除します。`n` を入力した場合や回答前に入力が終了した場合、ファイルは削除されません。
- `maa import <file> [-t <type>]:` 导入配置文件，`file` 是配置文件的路径。`-t` 选项可以指定配置文件的类型，如 `cli`, `profile`, `infrast` 等。

更多命令的使用方法可以通过 `maa help` 查看，具体命令的使用方法可以 通过 `maa help <command>` 查看。

[custom-task]: config.md#カスタムタスク
