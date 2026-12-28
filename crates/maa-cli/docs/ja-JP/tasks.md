# カスタムタスク

カスタムタスクは、ディレクトリ `$MAA_CONFIG_DIR/tasks` にあるファイルです。`$MAA_CONFIG_DIR` は[設定ディレクトリ](config.md)を表します。ファイル名がタスク名になり、例えば `daily.yaml` は `maa run daily` で実行します。変更した後は、`maa run daily --dry-run` で結果をプレビューできます。

## 基本構造

```yaml
version: 2
start_game: true # タスクの前にゲームを起動してログインする。デフォルトは true
close_game: true # すべてのタスクの後にゲームを終了する。デフォルトは true

tasks:
  - type: Fight    # タスクの種類
    name: 1-7 周回 # 表示する名前。デフォルトはタスクの種類
    params:        # タスクのパラメータ
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [求人票, 龍門幣] # ゲームに表示される名前
  - type: Award
```

`tasks` のタスクは順番に実行されます。種類とパラメータは [MAA の統合ドキュメント][task-types]を参照してください。

- クライアントとレポートは [profile](config.md#profile) で決まるため、`params` には記述できません。対象のパラメータは `client_type`、`server`、`report_to_penguin`、`penguin_id`、`report_to_yituliu`、`yituliu_id` です。
- パラメータの値の型が正しくない場合はエラーになります。未知のパラメータ名は警告だけで、そのまま MaaCore に渡します。
- パラメータ `enable` を `false` にすると、タスクを一時的にスキップできます。
- パラメータ `filename` には相対パスを使用できます。基地計画は `$MAA_CONFIG_DIR/infrast`、保全駐在の作業は `$MAA_CONFIG_DIR/ssscopilot` からの相対パスです。ほかのタスクも同様で、ディレクトリ名はタスクの種類を小文字にしたものです。これらのファイルは JSON 形式である必要があります。

## ゲームの起動と終了

デフォルトでは、最初のタスクの前にゲームを起動して profile のアカウントにログインし、すべてのタスクを実行した後にゲームを終了します。タスクが失敗した場合もゲームを終了しますが、Ctrl-C で中断した場合は終了しません。その日に実行するタスクがなければ、ゲームの起動も終了も行いません。

終了後もゲームを残すには、`close_game` を `false` にします。現在のゲームをそのまま操作するには、`start_game` を `false` にします。この場合も、デフォルトでは終了後にゲームを終了します。

`Generic` で [MaaFw の Linux 制御ユニット](config.md#maafw)を使う場合は、ゲームを手動で起動・終了し、`start_game` と `close_game` を両方とも `false` にしてください。

`tasks` に `StartUp` と `CloseDown` は使用できません。ゲームの起動または終了だけを行う場合は、`maa startup` と `maa closedown` を使用します。

## 条件

`if` でタスクを実行する条件を指定します。例えば、次のタスクは毎日 16:00 から 24:00 までの間だけ実行されます：

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

| 条件 | 例 |
| --- | --- |
| 特定の曜日 | `{ weekdays: [Mon, Wed, Fri] }` |
| 1 日のうちの時間帯 | `{ time_from: "16:00", time_until: "23:00" }` |
| 日付の範囲 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| [カスタム周期](#カスタム周期)の特定の日 | `{ divisor: 3, remainder: 1 }` |
| イベントが開催中かどうか | `{ on_side_story: true }` |
| すべての条件を満たす | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| いずれかの条件を満たす | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| 条件を満たさない | `{ not: { weekdays: [Sat, Sun] } }` |

- 1 つの `if` に使用できる条件は 1 種類だけです。複数の条件は `all` または `any` で組み合わせます。
- 時間帯と日付の範囲は、開始時刻を含み、終了時刻を含みません。どちらか一方は省略できます。`time_from` が `time_until` より遅い場合、時間帯は 0 時をまたぎます。
- すべての条件は実行を開始した時刻で判定し、実行中に再び判定することはありません。
- `on_side_story` は、自動で更新されるイベント情報を使用します。イベント情報は `maa activity` で確認できます。

### タイムゾーン

デフォルトではゲーム時間を使用します。これは[クライアント](config.md#クライアント)のサーバーのタイムゾーンで、1 日は 04:00 から始まります。例えば、日本版の火曜日の 03:00 は、まだ月曜日に属します。

別のタイムゾーンを使用するには、条件に `timezone` を追加します。この場合、1 日は 00:00 から始まります。値は UTC との時差（時間単位）、またはコンピュータのタイムゾーンを表す `Local` です。例えば `{ weekdays: [Tue], timezone: 9 }` のように記述します。

### カスタム周期

`divisor` は周期の日数で、`remainder` はそのうちの 1 日を 0 から数えて指定します。デフォルトは 0 です。例えば `{ divisor: 3, remainder: 1 }` は 3 日に 1 回満たされます。

当日の余りは `maa remainder <divisor>` で計算できます。デフォルトでは `default` profile のゲーム時間を使用し、`-p <profile>` で別の profile を指定できます。条件に `timezone` を設定した場合は、`--timezone=<タイムゾーン>` を付けます。

## 条件によるパラメータの変更

`overrides` に、条件ごとに使用するパラメータを並べます。例えば、イベント中は現在または前回のステージ、イベントのない火曜日、木曜日、土曜日は CE-6、それ以外は 1-7 を周回します：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
```

デフォルトでは、条件を満たす最初の項目だけを使用し、そのパラメータをタスクのパラメータにマージします。条件を満たす項目がない場合は、タスク本来のパラメータを使用し、タスクはスキップしません。

`override_strategy` を `merge` にすると、条件を満たすすべての項目を順番にマージし、後のパラメータが前のパラメータを上書きします。互いに無関係な条件に適しています。例えば、週末は 1 日以内に期限が切れる理性剤も使用します：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
      - if: { weekdays: [Sat, Sun] }
        params: { medicine_expire_days: 1 }
```

`drops` のようなオブジェクトは再帰的にマージします。配列を含むほかの型の値は置き換えます。

## 実行時の入力

`inputs` に、実行時に入力するパラメータを並べます。キーはパラメータ名です：

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage                     # 事前に回答するための id
        description: 周回するステージ # 入力時に表示する説明。デフォルトはパラメータ名
        options:                      # 選択肢。説明を付けることもできる
          - "1-7"
          - { value: CE-6, description: 龍門幣 }
        default_index: 1              # デフォルトの選択肢の番号。1 から始まる
        allow_custom: true            # 選択肢以外の値を許可する。デフォルトは false
      medicine:
        id: medicine
        type: int                     # 値の型：bool、int、float、string
        default: 0                    # デフォルト値
```

- 同じパラメータを `params` と `inputs` の両方に記述することはできません。
- `options` がある場合は `default_index`、ない場合は `default` でデフォルト値を指定します。これらから型がわかる場合、`type` は不要です。
- そのまま Enter を押すとデフォルト値を使用します。デフォルト値がない場合は、もう一度入力を求めます。
- `--batch` を付けた場合、またはターミナル以外で実行した場合は、入力を求めず、すべてデフォルト値を使用します。デフォルト値がない場合はエラーになります。

### 事前の回答

`id` を設定した入力には、`-S` で事前に回答できます。この場合、入力は求められません：

```bash
maa run daily -S stage=1-7 -S medicine=3
```

タスクがスキップされた場合や、`overrides` でこのパラメータが固定された場合、`-S` は効果がなく、警告を表示します。

### 条件による入力の変更

`overrides` の `params` はパラメータを固定し、入力を求めなくなります。`overrides` の `inputs` は入力を変更し、変更するフィールドだけを記述します：

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # イベント中はステージの入力を求めない
      - if: { on_side_story: true }
        params: { stage: "" }
      # 日曜日はデフォルトで理性剤を 5 個使用する
      - if: { weekdays: [Sun] }
        inputs: { medicine: { default: 5 } }
```

## 複数のアカウント

`sessions` に複数のアカウントを並べると、順番にログインしてタスクを実行します。例えば、2 つのアカウントはそれぞれ別のステージを周回して FP 交換所で購入し、3 つ目のアカウントは公開求人だけを行います：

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
    set: { stage: CE-6 } # id が stage の入力に回答する
  - account: "9012"
    tasks:               # 上の tasks の代わりに実行する
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- `account` の書き方は [profile](config.md#アカウント) と同じです。`sessions` を使用する場合、profile の `account` は無効になります。
- `-S` はすべてのアカウントに適用され、`set` より優先されます。回答のない入力は、アカウントごとに求めます。
- ログインに失敗したアカウントのタスクはスキップし、次のアカウントに進みます。実行するタスクのないアカウントにはログインしません。
- アカウントの切り替えにはログインが必要なため、`sessions` は `start_game: false` と同時に使用できません。
- グローバル版と日本版はアカウントの切り替えに対応していません。中国版の公式と Bilibili のようにクライアントが異なる場合は、別々の profile を使って個別に実行してください。

## 例

### 日課

実行時にステージを選択し、イベント中は自動でイベントのステージを周回します。FP 交換所での購入は 16:00 以降に行います：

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
    params: { shopping: true, buy_first: [求人票, 龍門幣], blacklist: [炭素材, 家具] }
  - type: Award
```

### 2 日 6 シフトの基地

maa-cli はカスタム基地計画の時間帯を読み込みません。条件を使って `plan_index` を選択します：

```yaml
version: 2
tasks:
  - type: Infrast
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # $MAA_CONFIG_DIR/infrast にあるファイル
    overrides:
      # 1 日目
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

ゲーム時間では 1 日が 04:00 から始まるため、20:00 から翌日の 04:00 までのシフトは同じ日に属します。

[task-types]: https://maa.plus/docs/ja-jp/protocol/integration.html#タスク-タイプ一覧
