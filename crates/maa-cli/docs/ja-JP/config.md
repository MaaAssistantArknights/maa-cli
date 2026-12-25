# 設定

::: important Translation Required
This page is outdated and maybe still in Simplified Chinese. Translation is needed.
:::

## 設定ディレクトリ

maa-cli の設定ファイルは設定ディレクトリにあります。そのパスは `maa dir config` で確認でき、環境変数 `MAA_CONFIG_DIR` で変更できます。以下では設定ディレクトリを `$MAA_CONFIG_DIR` と表記します。主な内容は次のとおりです：

| パス | 内容 |
| --- | --- |
| `profiles/` | [Profile](#profile)。ゲームクライアント、接続方法、レポート設定 |
| `tasks/` | [カスタムタスク](#カスタムタスク) |
| `cli.toml` | [CLI の設定](#cli-相关配置)。MaaCore、リソース、maa-cli の更新方法など |
| `infrast/`、`copilot/`、`ssscopilot/` など | カスタム基地計画や作戦ファイルなど、タスクが使用するファイル |
| `resource/` | ユーザー独自の MaaCore リソース |

設定ファイルはすべて TOML、YAML、JSON のいずれかの形式で書くことができ、形式は拡張子で決まります。以下の例では、profile に TOML、タスクファイルに YAML を使用します。`maa convert` でファイルの形式を変換できます。

Profile とタスクファイルには `version = 2` が必要です。`version` のないファイルは古い v1 形式です。v1 形式については [0.7.9 のドキュメント][v1-doc]を参照してください。v1 形式のファイルは `maa run` でまだ使えますが、0.9 でサポートを終了します。変換方法は [v1 の設定を移行する](usage.md#v1-の設定を移行する)を参照してください。

## Profile

Profile は 1 台のデバイスとその中のゲームクライアントを表し、`$MAA_CONFIG_DIR/profiles` ディレクトリに置きます。使用する profile の名前は `-p` または `--profile` で指定し、省略すると `default` を使用します。`maa init` で profile を対話的に作成できます。

Profile には少なくともバージョンと接続方法が必要です：

```toml
version = 2

[connection]
type = "MuMuPro"
```

接続方法が `ADB` の場合、すべてのフィールドは次のとおりです：

```toml
version = 2
client_type = "Official" # ゲームクライアント。デフォルトは "Official"
account = "1234"         # ログインするアカウント。省略可

[connection]
type = "ADB"               # 接続方法
address = "127.0.0.1:5555" # デバイスのアドレス
adb_path = "adb"           # adb 実行ファイルのパス
touch_mode = "MaaTouch"    # タッチモード。デフォルトは "MaaTouch"
adb_lite = false           # ADB Lite を使用するか。デフォルトは false
config = "General"         # MaaCore の接続設定。通常は不要

[behavior]
auto_reconnect = "once"       # ゲームの切断後に再ログインするか。デフォルトは "once"
deployment_with_pause = false # オペレーターの配置中に一時停止するか。デフォルトは false

[advanced]
inference_engine = "cpu" # 文字認識に使うデバイス。デフォルトは CPU
user_resource = false    # ユーザー独自のリソースを読み込むか。デフォルトは false

[report.penguin] # ペンギン急便データ統計処理部門へのレポート
enable = true
id = "12345678"  # ユーザー ID。省略可

[report.yituliu] # 一図流へのレポート
enable = true
id = "12345678"  # ユーザー ID。省略可
```

### クライアントとアカウント

`client_type` によって、MaaCore が読み込むリソース、レポートに使うサーバー、[条件](#タスクの条件)のゲーム時間が決まります：

| `client_type` | クライアント | サーバーのタイムゾーン | アカウントの切り替え | レポート |
| --- | --- | --- | --- | --- |
| `Official` | 中国版（公式） | UTC+8 | 対応 | 対応 |
| `Bilibili` | 中国版（Bilibili） | UTC+8 | 対応 | 対応 |
| `txwy` | 繁体字版 | UTC+8 | 対応 | 非対応 |
| `YoStarEN` | グローバル版 | UTC-7 | 非対応 | 対応 |
| `YoStarJP` | 日本版 | UTC+9 | 非対応 | 対応 |
| `YoStarKR` | 韓国版 | UTC+9 | 対応 | 対応 |

`account` を設定すると、ゲームの起動時にそのアカウントへ切り替えます。省略すると、ゲームで現在ログインしているアカウントを使用します。`account` には、電話番号の下 4 桁などログイン名の一部を書きます。デバイスでログイン済みのアカウントのうち、ちょうど 1 つに一致する必要があります。ログインしたことのないアカウントには切り替えられません。アカウントは文字列なので、数字だけの場合も引用符が必要です。

### 接続方法

`connection.type` で接続方法を指定します：

| `type` | デバイス | `address` のデフォルト |
| --- | --- | --- |
| `ADB` | ADB で接続できる任意のデバイス | 唯一のオンラインデバイス |
| `MuMuPro` | macOS の MuMu Player Pro | `127.0.0.1:16384` |
| `Androws` | Windows の Tencent Androws | `127.0.0.1:5555` |
| `Waydroid` | Linux の Waydroid | 実行時に自動取得。設定不可 |
| `PlayCover` | macOS の PlayCover で動作する iOS 版 | `127.0.0.1:1717` |

`PlayCover` 以外は ADB でデバイスに接続し、次のフィールドを使用できます：

- `address`：`127.0.0.1:5555` や `emulator-5554` など、デバイスのアドレスまたはシリアル番号。一般的なエミュレータのポート番号は[エミュレータのポート][emulator-ports]を参照してください。`ADB` では、オンラインのデバイスがちょうど 1 台の場合に省略できます。コマンドラインオプション `-a` または `--addr` が優先されます。
- `adb_path`：`adb` 実行ファイルのパス。`MuMuPro` と `Androws` はデフォルトでエミュレータ付属の `adb` を、その他は環境変数 `PATH` の `adb` を使用します。
- `touch_mode`：`MaaTouch`、`MiniTouch`、`ADB`、`MaaFwAdb` のいずれか。違いは[タッチモード][touch-modes]を参照してください。`MaaFwAdb` は MaaFramework の ADB コントローラーを使用します。
- `adb_lite`：`adb` 実行ファイルの代わりに MaaCore 内蔵の ADB クライアントを使用するかどうか。
- `config`：MaaCore の接続設定。MaaCore のリソースにある `config.json` の `configName` を指定します。`Waydroid` と `Androws` にはそれぞれ専用のデフォルトがあります。その他のデフォルトは、Linux では `CompatPOSIXShell`、macOS では `CompatMac`、Windows では `General` です。

#### Waydroid

maa-cli は Waydroid のセッションを起動、停止できます。`lifecycle` で管理方法を指定します：

```toml
[connection]
type = "Waydroid"
lifecycle = "auto"
```

| `lifecycle` | Waydroid が動作していない場合 | タスクファイルに `close_game: true` がある場合 |
| --- | --- | --- |
| `auto`（デフォルト） | 起動する | 今回の実行で起動した場合は Waydroid を停止し、それ以外はゲームだけを終了する |
| `managed` | 起動する | Waydroid を停止する |
| `keep` | 起動する | ゲームだけを終了する |
| `manual` | エラー | ゲームだけを終了する |

`close_game` が `false` の場合、ゲームも Waydroid も動作し続けます。`maa startup` 以外の[定義済みタスク](usage.md#预定义任务)は Waydroid を起動しません。Waydroid のインストールと設定は [Waydroid のドキュメント][waydroid-doc]を参照してください。

#### PlayCover

```toml
[connection]
type = "PlayCover"
address = "127.0.0.1:1717" # MaaTools のアドレス。ゲームのタイトルバーに表示される
screencap_mode = "Default" # スクリーンショットの方法。デフォルトは "Default"
```

カスタムタスクの実行時にゲームが動作していなければ、maa-cli が自動的に開きます。`screencap_mode` は `Default`、`BGR`、`SCK` のいずれかで、`SCK` は macOS の ScreenCaptureKit を使用します。PlayCover のインストールと設定は [PlayCover のドキュメント][playcover-doc]を参照してください。

### その他のオプション

- `behavior.auto_reconnect`：ゲームとサーバーの接続が切れた後に、再ログインしてタスクを続けるかどうか。`never`（しない）、`once`（アカウントごとに 1 回まで）、`always`（常に）のいずれかです。再ログインできるのは、今回の実行でゲームにログインした場合、つまり `start_game` が `true` か、タスクに `StartUp` が含まれる場合だけです。コマンドラインオプション `--no-auto-reconnect` は `never` と同じです。
- `behavior.deployment_with_pause`：自動指揮、保全駐在、統合戦略で、オペレーターの配置中にゲームを一時停止するかどうか。
- `advanced.inference_engine`：`cpu`、または `webgpu:0` のような GPU。数字は GPU の番号です。Windows では `"0"` のように番号だけを書くこともでき、その場合は DirectML を使用します。
- `advanced.user_resource`：`$MAA_CONFIG_DIR/resource` のリソースを読み込むかどうか。MaaCore 付属の同名のリソースより優先されます。コマンドラインオプション `--user-resource` で一時的に有効にできます。

### レポート

`report.penguin` と `report.yituliu` は、戦闘のドロップと公開求人の結果をそれぞれペンギン急便データ統計処理部門と一図流にレポートします。`enable` を `true` にしない限り、レポートしません。`id` がない場合は匿名でレポートします。

## カスタムタスク

カスタムタスクは `$MAA_CONFIG_DIR/tasks` ディレクトリのファイルです。`maa run <task>` で実行します。`<task>` は拡張子を除いたファイル名です。

### 基本構造

```yaml
version: 2
start_game: true  # タスクの前にゲームを起動してログインするか。デフォルトは true
close_game: false # すべてのタスクの後にゲームを終了するか。デフォルトは false

tasks:
  - type: Fight      # タスクのタイプ
    name: 1-7 周回   # タスクの名前。省略可、デフォルトはタスクのタイプ
    params:          # タスクのパラメータ
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [求人票, 龍門幣]
  - type: Award
```

`tasks` のタスクは順番に実行されます。タスクのタイプとパラメータは [MAA 統合ドキュメント][task-types]を参照してください。そのほかの規則は次のとおりです：

- クライアント、アカウント、レポートは profile で決まります。そのため、`client_type`、`account_name`、`server`、`report_to_penguin`、`penguin_id`、`report_to_yituliu`、`yituliu_id` はタスクのパラメータに書けません。
- パラメータの値の型が間違っている場合はエラーになります。未知のパラメータには警告だけを表示し、そのまま MaaCore に渡します。
- パラメータ `enable` が `false` のタスクはスキップされます。
- パラメータ `filename` が相対パスの場合、`$MAA_CONFIG_DIR` 内の、タスクのタイプを小文字にした名前のサブディレクトリが基準になります。たとえば、カスタム基地計画のファイルは `$MAA_CONFIG_DIR/infrast`、保全駐在の作戦ファイルは `$MAA_CONFIG_DIR/ssscopilot` が基準です。これらのファイルは MaaCore が読み込むため、JSON 形式でなければなりません。

### ゲームの起動と終了

`start_game` が `true` の場合、最初のタスクの前にゲームを起動し、profile のアカウントに切り替えます。`close_game` が `true` の場合、すべてのタスクの後にゲームを終了します。すべてのタスクがスキップされる場合、ゲームは起動しません。

別のタイミングでゲームを起動、終了したい場合は、対応するオプションを `false` にして、`tasks` に `StartUp` または `CloseDown` タスクを追加します。`start_game` が `false` で `StartUp` タスクもない場合、ほかのタスクは現在のゲームをそのまま操作し、アカウントを切り替えません。

### タスクの条件

タスクの `if` フィールドは、そのタスクを実行する条件です。たとえば、次のタスクは毎日 16:00 から 24:00 の間だけ実行されます：

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

次の条件を使用できます：

| 条件 | 例 |
| --- | --- |
| 特定の曜日 | `weekdays: [Mon, Wed, Fri]` |
| 任意の周期の特定の日 | `{ divisor: 3, remainder: 1 }` |
| 1 日の中の時間帯 | `{ time_from: "16:00", time_until: "23:00" }` |
| 日付の範囲 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| サイドストーリーが開催中かどうか | `on_side_story: true` |
| すべての条件を満たす | `all: [{ weekdays: [Mon] }, { on_side_story: false }]` |
| いずれかの条件を満たす | `any: [{ weekdays: [Mon] }, { on_side_story: true }]` |
| 条件を満たさない | `not: { weekdays: [Sat, Sun] }` |

- 1 つの条件に書けるのは、このうちの 1 種類だけです。複数を組み合わせるには `all` または `any` を使用します。
- 時間帯と日付の範囲は、開始時刻を含み、終了時刻を含みません。どちらか一方は省略できます。時間帯はデフォルトで 00:00 に始まり、24:00 に終わります。`time_from` が `time_until` より遅い場合、時間帯は 0 時をまたぎます。
- `divisor` は周期の日数、`remainder` はその日の番号を `divisor` で割った余りで、デフォルトは 0 です。0001-01-01 の番号は 1 です。その日の余りは `maa remainder <divisor> --timezone=<timezone>` で確認できます。ゲーム時間を使う場合、`<timezone>` は `Official`、`Bilibili`、`txwy` では 4、`YoStarJP`、`YoStarKR` では 5、`YoStarEN` では -11 です。
- `on_side_story` は、リソースのホットアップデートでダウンロードしたイベント情報を使用します。開催中のイベントは `maa activity` で確認できます。イベント情報がない場合はエラーになるので、`maa hot-update` を実行してください。

**タイムゾーン**：デフォルトではゲーム時間、つまりクライアントに対応するサーバーの時刻を使用し、1 日は 04:00 に始まります。たとえば、火曜日の 03:00 はまだ月曜日です。日付と時刻の条件では、`timezone` で別のタイムゾーンを指定できます。値はローカルタイムゾーンを表す `Local`、または UTC との時差で、`{ weekdays: [Tue], timezone: 8 }` のように書きます。この場合、1 日は 00:00 に始まります。

すべての条件は実行開始時の時刻で判断され、タスクの実行中に判断し直すことはありません。

### 条件によるパラメータの変更

条件によって異なるパラメータを使うには、`overrides` を使用します：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      # サイドストーリーの開催中は、現在または前回のステージを周回する
      - if: { on_side_story: true }
        params: { stage: "" }
      # それ以外の火曜日、木曜日、土曜日は CE-6 を周回する
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
```

デフォルトでは、条件を満たす最初の項目だけが有効になり、そのパラメータがタスクのパラメータにマージされます。`drops` のようなオブジェクトは再帰的にマージされ、配列を含むその他の値は置き換えられます。条件を満たす項目がない場合、タスクは元のパラメータで実行されます。タスクをスキップするには、タスクの `if` を使用してください。

`override_strategy` を `merge`（デフォルトは `first`）にすると、条件を満たすすべての項目が順番に有効になり、後のパラメータが前のパラメータを上書きします。次の例は、週末に 1 日以内に期限が切れる理性剤を使い、土曜日は CE-6、日曜日は 1-7 を周回します：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
      # medicine は使用数の上限、medicine_expire_days は期限切れまでの日数の上限
      - if: { weekdays: [Sat, Sun] }
        params: { medicine: 1000, medicine_expire_days: 1 }
```

maa-cli はカスタム基地計画に書かれた時間帯を読み込まないため、`plan_index` は条件で選ぶ必要があります。次の例は 2 日間で 6 回交代します：

```yaml
version: 2
tasks:
  - type: Infrast
    name: 基地の交代（2 日 6 回）
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # `$MAA_CONFIG_DIR/infrast` にあるファイル
    overrides:
      # 1 日目の 04:00 - 12:00、12:00 - 20:00、20:00 - 04:00
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 2 }
      # 2 日目
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 5 }
```

ゲーム時間では 1 日が 04:00 に始まるため、20:00 から翌日 04:00 までのシフトは同じ日に属します。

### ユーザー入力

ステージなど、実行時に入力したいパラメータは `inputs` に書きます：

```yaml
version: 2
tasks:
  - type: Fight
    params: { series: 0 }
    inputs:
      # ステージを選択する
      stage:
        id: stage                       # 事前に回答するための ID。省略可
        description: 周回するステージ   # 説明。省略可、デフォルトはパラメータ名
        options:                        # 選択肢。値だけ、または値と説明
          - "1-7"
          - { value: CE-6, description: 龍門幣 }
        default_index: 1                # デフォルトの選択肢の番号。1 から始まる。省略可
        allow_custom: true              # ほかの値の入力を許可するか。デフォルトは false
      # 整数を入力する
      medicine:
        id: medicine
        type: int                       # 値の型。bool、int、float、string のいずれか
        default: 0                      # デフォルト値。省略可
```

- キーはパラメータ名です。同じパラメータを `params` と `inputs` の両方に書くことはできません。
- `type` は、`default` または `options` から推測できる場合は省略できます。配列とオブジェクトは入力できません。
- 何も入力せずに Enter を押すと、デフォルト値を使用します。デフォルト値がない場合は、もう一度入力を求めます。`--batch` を付けた場合、または端末で実行していない場合は、入力を求めずにデフォルト値を使用し、デフォルト値がなければエラーになります。
- `id` のある入力には、`maa run daily -S stage=1-7 -S medicine=3` のように事前に回答できます。

`overrides` の項目にも `inputs` を書けます。変更するフィールドだけを書いてください。項目の `params` に書いたパラメータは、入力を求めなくなります：

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # サイドストーリーの開催中はステージを選択しない
      - if: { on_side_story: true }
        params: { stage: "" }
      # 日曜日はデフォルトで理性剤を 5 個使う
      - if: { weekdays: [Sun] }
        inputs: { medicine: { default: 5 } }
```

### 複数のアカウント

`sessions` には複数のアカウントを書きます。アカウントは順番にログインし、タスクを実行します：

```yaml
version: 2
close_game: true

tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }

sessions:
  - account: "1234"
  # id を使って入力に事前に回答する
  - account: "5678"
    set: { stage: CE-6, medicine: 3 }
  # 独自のタスクを使用する
  - account: "9012"
    tasks:
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- `tasks` のあるアカウントは自分のタスクを、その他のアカウントはトップレベルの `tasks` を実行します。すべてのアカウントに `tasks` がある場合、トップレベルの `tasks` は省略できます。
- コマンドラインオプション `-S` はすべてのアカウントに適用され、`set` より優先されます。事前に回答していない入力は、アカウントごとに求められます。
- すべてのアカウントは同じ profile を使用しますが、その `account` は使用しません。`Official` と `Bilibili` のように異なるクライアントは、別々の profile で個別に実行する必要があります。
- すべてのタスクがスキップされるアカウントにはログインしません。ログインに失敗した場合は、そのアカウントのタスクをスキップして次のアカウントに進みます。
- `start_game` が `false` の場合、各アカウントで最初に実行するタスクは `StartUp` でなければなりません。

## CLI 相关配置

CLI 相关的配置需要放在 `$MAA_CONFIG_DIR/cli.toml` 中。目前其包含的配置如下：

```toml
# MaaCore 安装和更新相关配置
[core]
channel = "Stable" # 更新通道，可选值为 "Alpha"，"Beta" "Stable"，默认为 "Stable"
test_time = 0    # 用于测试镜像速度的时间，0 表示不测试，默认为 3
# 查询 MaaCore 最新版本的 api 地址，留空表示使用默认地址
api_url = "https://github.com/MaaAssistantArknights/MaaRelease/raw/main/MaaAssistantArknights/api/version/"

# 配置是否安装 MaaCore 对应的组件，不推荐使用，分开安装可能会导致版本不一致，从而导致一些问题，该选项可能在未来的版本中移除
[core.components]
library = true  # 是否安装 MaaCore 的库，默认为 true
resource = true # 是否安装 MaaCore 的资源，默认为 true

# CLI 更新相关配置
[cli]
channel = "Stable" # 更新通道，可选值为 "Nightly"，"Beta" "Stable"，默认为 "Stable"
# 查询 maa-cli 最新版本的 api 地址，留空表示使用默认地址
api_url = "https://github.com/MaaAssistantArknights/maa-cli/raw/version/"
# 下载预编译二进制文件的地址，留空表示使用默认地址
download_url = "https://github.com/MaaAssistantArknights/maa-cli/releases/download/"

# 配置是否安装 maa-cli 对应的组件
[cli.components]
binary = true # 是否安装 maa-cli 的二进制文件，默认为 true

# 资源热更新相关配置
[resource]
auto_update = true  # 是否在每次运行任务时自动更新资源，默认为 false
warn_on_update_failure = true # 是否在更新失败时发出警告而不是直接报错
backend = "git" # 资源热更新后端，可选值为 "git"（系统中的 `git` 命令）或者 "gix"（内置实现），默认为 "git"

# 资源热更新远程仓库相关配置
[resource.remote]
branch = "main" # 远程仓库的分支，不设置时使用远程仓库的默认分支
# 远程资源仓库的 URL，留空以使用默认 URL
# GitHub 仓库支持 HTTPS 和 SSH 两种协议访问，建议使用 HTTPS 协议，因为通常情况下不需要额外配置
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
# url = "git@github.com:MaaAssistantArknights/MaaResource.git"
# 使用 SSH 协议时，`ssh` 会使用默认密钥和 ssh-agent 中的密钥，要使用其他密钥，需要指定密钥的路径
# ssh_key = "~/.ssh/id_ed25519"
# 如果密钥受密码保护，`ssh` 会在终端中询问密码；无人值守时，请使用 ssh-agent 来管理密钥
```

**注意事项**：

- MaaCore 的更新通道中 `Alpha` 只在 Windows 上可用；
- 由于 CLI 默认的 API 链接和下载链接都是 GitHub 的链接，因此在国内可能会有一些问题，你可以通过配置 `api_url` 和 `download_url` 来使用镜像。
- 即使启动了资源热更新，你依然需要安装 MaaCore 的资源，因为资源热更新并不包含所有的资源文件，只是包含部分可更新的资源文件，基础资源文件仍然需要安装。
- 资源热更新是通过 Git 来拉取远程仓库，如果后端设置为 `git`，但是没有安装 `git` 命令行工具，那么 maa-cli 会改用内置的 `gix` 后端。旧的后端 `libgit2` 已被 `gix` 取代，配置中的 `libgit2` 等同于 `gix`。
- 使用 SSH 协议时，两种后端都需要 `ssh` 命令。maa-cli 不能将配置文件中的密码 `passphrase` 传递给 `ssh`，如果你的 SSH 私钥受密码保护，请使用 ssh-agent 来管理你的密钥，或者在终端中输入密码。
- `cdk = true`（MirrorChyan）は手入力用です。maa-cli は制御端末で入力を非表示にし、パイプやリダイレクトによる標準入力からは認証情報を読み取りません。`--batch` を指定した場合や制御端末がない場合は入力に失敗します。自動化には `env` または `cmd` を使用してください。
- 修改远程仓库的 `url` 或 `branch` 后，新的设置会在下次更新时生效。
- 每次更新都会将资源写入新的目录，不会影响正在运行的任务，旧的目录会在之后的更新中自动删除。当前资源所在的目录可以通过 `maa dir hot-update` 获取。
- 0.7 及之前的版本安装的资源会继续使用，直到下次更新。更新后，你可以手动删除数据目录（`maa dir data`）中的 `MaaResource` 和 `MirrorChyan`。

## 設定例

- [設定例][example-config]
- [メンテナーの設定][wangl-cc-dotfiles]

## JSON Schema

[`schemas` ディレクトリ][schema-dir]には maa-cli の JSON Schema があります。設定ファイルの検証や、エディターでの自動補完に使用できます：

- Profile：[`v2/profile.schema.json`][profile-v2-schema]
- タスクファイル：[`v2/task.schema.json`][task-v2-schema]
- CLI の設定：[`cli.schema.json`][cli-schema]
- v1 形式の profile とタスクファイル：[`asst.schema.json`][asst-schema] と [`task.schema.json`][task-schema]

エディターは、ファイル内の `$schema` から対応する JSON Schema を見つけます。値はパスまたは URL です。TOML と JSON のファイルでは `$schema` はフィールドです。YAML のファイルでは、コメント `# yaml-language-server: $schema=<パスまたは URL>` を使用します。

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/ja-JP/config.md
[task-types]: https://maa.plus/docs/ja-jp/protocol/integration.html#タスク-タイプ一覧
[emulator-ports]: https://maa.plus/docs/ja-jp/manual/connection.html#ポート番号の取得
[touch-modes]: https://maa.plus/docs/ja-jp/manual/connection.html#タッチモード
[playcover-doc]: https://maa.plus/docs/ja-jp/manual/device/macos.html#✅-playcover-ネイティブに動作、最も流暢である-🚀
[waydroid-doc]: https://maa.plus/docs/ja-jp/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[wangl-cc-dotfiles]: https://github.com/wangl-cc/dotfiles/tree/main/home/dot_config/maa
[schema-dir]: ../../schemas/
[task-schema]: ../../schemas/task.schema.json
[asst-schema]: ../../schemas/asst.schema.json
[cli-schema]: ../../schemas/cli.schema.json
[profile-v2-schema]: ../../schemas/v2/profile.schema.json
[task-v2-schema]: ../../schemas/v2/task.schema.json
