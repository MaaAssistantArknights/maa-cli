# カスタムタスク

実行順にタスクを一つのファイルにまとめ、[設定ディレクトリ](03-profile.md#設定ディレクトリ)の `tasks` サブディレクトリに保存します。拡張子を除いたファイル名がタスク名です。

初めてなら[クイックスタートの `daily.yaml`](02-quickstart.md#カスタムタスク) を基に編集し、`maa run daily --dry-run` で[プレビュー](05-commands.md#カスタムタスク)してみましょう。

| 目的 | 設定方法 |
| --- | --- |
| 常に 1-7 を周回 | [`params`](#基本構成) に `stage` を設定 |
| 月曜だけ作戦を実行 | [`if`](#条件) で曜日を限定 |
| 月曜は 1-7、それ以外は別のステージ | [`overrides`](#条件によるパラメーターの変更) で条件に応じてステージを変更 |
| 実行のたびにステージを選択 | [`inputs`](#実行時のパラメーター入力) に `stage` を定義 |
| 今回のステージをコマンドラインで指定 | [`-S`](#事前回答) で事前に回答 |
| 朝と夜で別のステージを周回 | [スケジュールごと](07-background.md#スケジュールへの引数の指定)にステージを指定 |
| 複数アカウントに順番にログイン | [`sessions`](#複数アカウント) に個別に設定（対応サーバーのみ） |

## 基本構成

次の例では 1-7 で作戦を行い、購買部の FP 交換所で買い物をしてから報酬を受け取ります。例の `buy_first` にある `招聘许可` と `龙门币` は、それぞれ求人票と龍門幣を表す設定値です。

```yaml
version: 2
start_game: true # 実行前にゲームを起動してログイン（既定値 true）
close_game: true # 全タスク終了後にゲームを閉じる（既定値 true）

tasks:
  - type: Fight    # タスクの種類
    name: 周回作戦 # 表示名。省略時はタスクの種類
    params:        # タスクのパラメーター
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [招聘许可, 龙门币]
  - type: Award
```

`tasks` の各項目には `type` で種類、`name` で表示名、`params` でパラメーターを指定します。`type` は大文字と小文字を区別します。`Fight` や `SSSCopilot` のように、[MAA 連携ガイド][task-types]の表記に合わせてください。

- タスクは既定で有効です。一時的にスキップするには、そのタスクの `params` に `enable: false` を設定します。
- `filename` はファイル名だけでも指定できます。基地の配置プランは `$MAA_CONFIG_DIR/infrast`、保全駐在の作戦ファイルは `$MAA_CONFIG_DIR/ssscopilot` に JSON 形式で保存します。
- `Copilot` の `filename`、`copilot_list`、`operbox_data_path` の相対パスは `$MAA_CONFIG_DIR/copilot` を基準とします。`ParadoxCopilot` の `filename` と `list` では `$MAA_CONFIG_DIR/paradoxcopilot` が基準です。絶対パスはそのまま使用します。
- クライアントとデータ送信は[プロファイル](03-profile.md#プロファイル)で一括設定します。タスクのパラメーターに `client_type`、`server`、`report_to_penguin`、`penguin_id`、`report_to_yituliu`、`yituliu_id` は指定できません。

maa-cli はパラメーターの名前、型、範囲、リストの各項目を検証します。たとえば `formation_index` は `0` で現在の編成を維持し、`1`～`4` で編成を指定します。`Copilot` では、`filename` で作戦を 1 件指定した場合に限り、`loop_times` に `1` 以上の値を設定できます。`copilot_list` も指定した場合は `filename` の作戦だけを実行します。基地の `threshold` は `0`～`1` です。公開求人の `recruitment_time` は星 3～6 ごとに 60～540 分を指定します。固定値、条件による上書き、質問の既定値、選択肢、回答に同じ制限が適用されます。`params`、`inputs`、`overrides` にそのタスクがサポートしていないパラメーターを指定すると、エラーになります。

YAML と JSON では、任意のパラメーターに `null` を指定すると、省略した場合と同じ扱いになります。たとえば `overrides` に `times: null` と書くと、元の周回数が維持されます。

`overrides` の適用と回答の処理が終わると、maa-cli は実行対象のタスクのパラメーターの組み合わせを検証します。たとえば `Roguelike` の `mode: 5` は `theme: Sami` でのみ使えます。`maa run daily --dry-run` で事前に確認できます。古いリソースでの自動指揮の上限が 6 回になるなど、リソースに依存する制限は MaaCore が確認します。

## ゲームの起動と終了

通常はタスク開始前にゲームを起動してログインし、全タスク終了後に閉じます。変更する場合はファイルの最上位で以下の項目を設定します。`tasks` に `StartUp` や `CloseDown` を追加するとエラーになります。

| 項目 | 既定値 | `false` の場合 |
| --- | --- | --- |
| `start_game` | `true` | 起動せず、実行中のゲームをそのまま操作 |
| `close_game` | `true` | タスク終了後もゲームを開いたままにする |

条件を一つも満たさないなど、実行対象がなければゲームは起動しません。個々のタスクが失敗しても後続のタスクは実行され、終了時には `close_game` に従います。`Ctrl+C` で中断した場合はゲームを開いたままにします。

起動・終了だけを行うには `maa startup` または `maa closedown` を使います。

## 条件

タスクに `if` を設定すると、条件を満たさない場合にスキップします。条件判定は実行開始時の 1 回だけです。次の例ではローカル時刻で毎日 16:00 から深夜 0 時までの間だけ FP 交換所で買い物をします。

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

| 条件 | 例 |
| --- | --- |
| 指定した曜日 | `{ weekdays: [Mon, Wed, Fri] }` |
| 毎日の時間帯 | `{ time_from: "16:00", time_until: "23:00" }` |
| 日時の範囲 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| [独自の周期](#独自の周期)の特定の日 | `{ divisor: 3, remainder: 1 }` |
| イベント開催の有無 | `{ on_side_story: true }` |
| すべての条件を満たす | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| いずれかの条件を満たす | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| 条件を満たさない | `{ not: { weekdays: [Sat, Sun] } }` |

一つの `if` に書ける条件は 1 種類です。複数組み合わせる場合は `all` ですべて、`any` で少なくとも一つを満たすことを指定します。

時間帯も日時の範囲も開始を含み、終了を含みません。片方だけでも指定できます。日付をまたぐ指定も可能で、`{ time_from: "22:00", time_until: "04:00" }` は当日 22:00 から翌日 04:00 までを表します。

`on_side_story` にはイベント情報が必要です。実行時に自動でダウンロードされますが、`maa hot-update` で手動更新もできます。開催中のイベントは `maa activity` で確認できます（日本版は `maa activity YoStarJP`）。

### タイムゾーン

条件は既定で PC のタイムゾーンを使い、1 日は 00:00 に始まります。`timezone` で次の値を指定できます。

| `timezone` | 使う時刻 | 1 日の始まり |
| --- | --- | --- |
| 省略または `Local` | PC のタイムゾーン | 00:00 |
| `Game` | プロファイルの[クライアント](03-profile.md#クライアント)のサーバーのゲーム内時刻 | 04:00 |
| 整数（-12〜14） | UTC との差（時間）。`8` なら UTC+8 | 00:00 |

ゲーム内時刻で火曜かどうかを判定する例です（中国大陸公式版では火曜 03:00 でもまだ月曜扱いです）。

```yaml
if: { weekdays: [Tue], timezone: Game }
```

タスクファイルの `timezone` に `Official` などのクライアント名は指定できません。`all`、`any`、`not` で条件を組み合わせるときは、サブ条件ごとに `timezone` を設定してください。

### 独自の周期

数日おきに実行するには、`divisor` で周期の日数、`remainder` で周期内の何日目か（0 始まり）を指定します。例えば `{ divisor: 3, remainder: 1 }` は 3 日周期の 2 日目に成立します。

ローカル時刻で、3 日周期での今日の `remainder` を確認します。

```bash
maa remainder 3
```

条件に `timezone` を設定している場合は、確認時にも `--timezone` で同じ時刻を指定します。`Local` や整数はそのまま書き、`Game` はクライアント名に置き換えます。例えば中国大陸公式版なら `maa remainder 3 --timezone Official` を実行します。

## 条件によるパラメーターの変更

`overrides` で条件に応じてパラメーターを変更します。各項目の `if` に条件、`params` に変更内容を書きます。既定では最初に一致した項目だけを適用し、一致しなければ元の設定を使います。

次の例ではイベント中はゲーム内で現在または前回選んだステージを使います。それ以外は火・木・土曜に CE-6、ほかの日に 1-7 を周回します。ステージはゲーム内の日付で開放されるため、曜日でステージを選ぶ `weekdays` 条件には `timezone: Game` を付けます。

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
      - if: { weekdays: [Tue, Thu, Sat], timezone: Game }
        params: { stage: CE-6 }
```

### 複数の条件の同時適用

`override_strategy` を `merge` にすると、一致する項目をすべて順に適用します。次の例ではゲーム内の日付で火・木・土曜は CE-6 を選び、ローカル時刻の週末は期限まで 1 日以内の理性回復剤を使います。土曜は両方が適用されます。

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat], timezone: Game }
        params: { stage: CE-6 }
      - if: { weekdays: [Sat, Sun] }
        params: { medicine_expire_days: 1 }
```

同じパラメーターが複数回現れると、`drops` などのオブジェクトは階層ごとにマージされ、配列を含むその他の値は後の指定で上書きされます。

## 実行時のパラメーター入力

実行時に指定する項目は `inputs` にパラメーター名をキーとして書きます。リストからステージを選んで理性回復剤の数を入力する例です。

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage               # 事前回答用の ID
        description: 作戦ステージ # 入力時に表示する説明。省略時はパラメーター名
        options:                # 選択肢。説明も指定可能
          - "1-7"
          - { value: CE-6, description: 龍門幣 }
        default_index: 1        # 既定の選択肢の番号（1 始まり）
        allow_custom: true      # 選択肢以外の値も許可（既定値 false）
      medicine:
        id: medicine
        default: 0              # 既定値
```

`enable` の入力が必要な場合、maa-cli は最初にその値を尋ねます。続いて残りのパラメーターをタスクの定義順に尋ねます。設定ファイルの記述順を変えても質問の順序は変わりません。Enter キーで既定値を使えます。既定値がなければ値を入力してください。

### 入力の型と既定値

- `options` がある場合は `default_index` で既定の選択肢を、`options` がない場合は `default` で既定値を指定します。
- 入力値の型はタスクのパラメーターで決まります。例えば `times: {}` と書くと、既定値を設定せずに作戦回数を尋ねます。`enable` などの真偽値は「はい」か「いいえ」で答えるため、`options` は指定できません。
- タスクの `params` と `inputs` に同じパラメーターを指定することはできません。[条件に応じて入力を省略](#条件による入力の省略)できます。

`--batch` 指定時やターミナルがない環境では入力を求めません。事前回答がない項目は既定値を使い、既定値もなければエラーになります。

### 事前回答

`-S <id>=<値>` で回答を渡すとその項目の入力を省略できます。[クイックスタート](02-quickstart.md#カスタムタスク)の `daily` には `id: stage` があるので、次のようにステージを指定できます。

```bash
maa run daily -S stage=1-7
```

`-S` は一つのコマンドに複数回指定できます。[前述の入力項目が二つある例](#実行時のパラメーター入力)を `tasks/fight.yaml` に保存すると、ステージと理性回復剤の使用上限を同時に指定できます。

```bash
maa run fight -S stage=1-7 -S medicine=3
```

該当する `id` がファイルにないとエラーになります。タスクのスキップなどで回答が使われなかった場合は警告が出ます。

### 条件による入力の省略

`overrides` の各項目には `if` と `params` のみを指定します。条件を満たすと、そのパラメーターの入力を省略し、事前に指定した回答よりも固定値を優先します。次の例ではイベント中はステージを尋ねず、日曜は理性回復剤の使用上限を 5 個に固定します。

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # イベント中はステージを選択しない
      - if: { on_side_story: true }
        params: { stage: "" }
      # 日曜は理性回復剤の数を尋ねない
      - if: { weekdays: [Sun] }
        params: { medicine: 5 }
```

以前の設定で `overrides` 内に `inputs` を指定していた場合、質問をタスクの `inputs` に移してください。条件によって既定値や選択肢を変える場合は、`if` の条件が重ならない複数のタスクに分けてください。

## 複数アカウント

`sessions` にアカウントを列挙すると順番にログインしてタスクを実行します。ログインに失敗したら次に進みます。`account` の書式は[プロファイルのアカウント](03-profile.md#アカウント)と同じです。`sessions` を指定するとプロファイルの `account` は無効になります。

切り替えには再ログインが必要なため `start_game: false` は指定できません。**グローバル版と日本版ではアカウントを切り替えられません。** 同じタスクファイル内のアカウントは同一サーバーに限ります。中国大陸公式版と Bilibili 版は別々のプロファイルで個別に実行してください。

次の例では最初の 2 アカウントで作戦と FP 交換を行います。一つ目は実行時にステージを選び、二つ目は CE-6 固定です。三つ目は公開求人だけを行います。

```yaml
version: 2

tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
  - type: Mall
    params: { shopping: true }

sessions:
  - account: "1234"
  - account: "5678"
    set: { stage: CE-6 } # ID が stage の項目への回答
  - account: "9012"
    tasks:               # 上の tasks を置き換える
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- 既定では最上位の `tasks` を実行します。アカウント側の `tasks` は最上位のリスト全体を置き換えます。
- `set` で入力の `id` ごとにアカウント別の事前回答を指定できます。コマンドラインの `-S` は全アカウントに適用され、`set` より優先されます。
- 事前回答のない項目はアカウントごとに入力を求められます。

## 設定例

### 日課

[クイックスタート](02-quickstart.md#カスタムタスク)よりも多くのタスクを組み合わせた例です。リポジトリの[日課の設定例](../../examples/tasks/daily.yaml)では日曜に期限間近の理性回復剤を使う方法も紹介しています。

基地の配置交代、作戦、公開求人、FP 交換、報酬受け取りの順に実行します。イベントがなければ実行時にステージを選びます。イベント中は現在または前回選択したステージを使うので、事前にゲーム内で選んでください。FP 交換はローカル時刻の 16:00 から深夜 0 時までの間だけ行います。

```yaml
version: 2

tasks:
  - type: Infrast
    params:
      facility: [Mfg, Trade, Control, Power, Reception, Office, Dorm]
      drones: Money
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6, AP-5], default_index: 1, allow_custom: true }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
  - type: Recruit
    params: { refresh: true, select: [4, 5], confirm: [3, 4, 5], times: 4 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true, buy_first: [招聘许可, 龙门币], blacklist: [碳, 家具] }
  - type: Award
```

### 基地の 2 日間 6 交代制

毎日 3 回、2 日で六つの配置プランを順に使います。六つのプランを `$MAA_CONFIG_DIR/infrast/normal.json` にまとめ、`plan_index` で 0 から始まる番号を指定します。

表はゲーム内時刻で、1 日は 04:00 に始まり、夜勤は深夜 0 時を過ぎても同じプランです。そのため、以下の周期条件と時間条件の両方に `timezone: Game` を指定しています。

| シフト | 1 日目（余り 0） | 2 日目（余り 1） |
| --- | --- | --- |
| 04:00–12:00 | プラン 0 | プラン 3 |
| 12:00–20:00 | プラン 1 | プラン 4 |
| 20:00–翌日 04:00 | プラン 2 | プラン 5 |

`maa remainder 2 --timezone` にクライアント名（プロファイルの `client_type`）を付けて実行すると、今日がどちらの列か確認できます。中国大陸公式版の場合：

```bash
maa remainder 2 --timezone Official
```

maa-cli は配置プラン内の時間帯を読み取りません。以下の `if` は実行時のプラン選択だけを行います。自動で交代するには別途 [PC の現地時刻でスケジュールを登録](07-background.md#定期実行)してください。

```yaml
version: 2
tasks:
  - type: Infrast
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # $MAA_CONFIG_DIR/infrast に配置
    overrides:
      # 1 日目
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 2 }
      # 2 日目
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 5 }
```

[task-types]: https://docs.maa.plus/ja-jp/protocol/integration.html#タスク-タイプ一覧
