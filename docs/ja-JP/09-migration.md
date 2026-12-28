# 0.7 からの移行

0.8 に更新してもインストール済みの MaaCore とリソースは引き続き使えます。設定の移行をすぐに行う必要があるかどうかは、普段使うコマンドによって異なります。

- **`maa run` で実行する場合**：0.8 は 0.7 の v1 設定も読み込めます。旧プロファイルと旧タスクファイルの組み合わせは使えますが、v2 との混在はできません。
- **`maa fight` などの組み込みタスクを直接実行する場合**：v2 プロファイルが必要です。[旧設定を移行](#v1-設定の移行)するか、`maa init <端末の種類>` で[新規作成](02-quickstart.md#プロファイルの作成)してください。

v2 では複数アカウントへの順次ログイン（対応サーバーのみ）と実行前の設定チェックが可能です。0.9 で v1 のサポートが終了するため、0.9 への更新前に移行を済ませてください。旧版の使い方は [0.7.9 のドキュメント][v1-doc]を参照してください。

## 互換性のない変更

### コマンドとスクリプト

| 0.7 での使い方 | 0.8 での変更点 |
| --- | --- |
| `maa startup`、`maa closedown`、`maa fight` のクライアント、アカウント、データ送信の引数 | [プロファイル](03-profile.md#プロファイル)で設定します。 |
| `-a` または `--addr` | v1、v2 ともに廃止。v1 は `connection.address`、v2 は[端末の種類](04-devices.md#接続先アドレス)に応じてアドレスを設定します。スクリプトや定期実行では `-p <名前>` でプロファイルを選びます。 |
| `overlays/` 内のパラメーターファイル | 必要な項目をコマンドラインか[カスタムタスク](06-tasks.md)に移し、元のファイルを移動します。残っていると対応する組み込みタスクがエラーになります。 |
| `maa init` | `maa init <端末の種類>` で TOML 形式の v2 プロファイルを生成します。元の v1 設定を残すには `--name` で別名を指定します。 |
| `maa migrate wpf` | 生成されるタスクファイルは v2 形式です。v2 プロファイルと組み合わせてください。 |

### インストールと更新

- **Linux 向け配布バイナリ**には glibc 2.39 以上が必要です。古い環境では [Homebrew](01-install.md#パッケージマネージャー) を使うか、[ソースからビルド](01-install.md#ソースからのビルド)してください。
- **ソースからのビルド**では `--features` から `git2`、`vendored-openssl`、`vendored-libgit2` を削除します。内蔵 Git は常に有効です。
- **SSH 経由でのリソース更新**にはシステムに `ssh` が必要です。旧設定の `passphrase` を削除し、ssh-agent を使うかターミナルでパスフレーズを入力します。
- **スクリプトでインストール先を参照する場合**は `maa dir library`、`maa dir resource`、`maa dir hot-update` で現在のパスを取得してください。更新で MaaCore やリソースの場所が変わる場合があります。

0.8 での初回更新時には MaaCore とリソースを新しいディレクトリにインストールし、0.7 に戻せるよう旧ファイルを残します。戻す必要がなくなってから `maa cleanup` で削除してください。

## v1 設定の移行

0.8.0-beta.2 で、ファイルを 1 件ずつ変換する `maa migrate v1` は廃止されました。まず `maa dir config` で設定ディレクトリを確認し、スクリプトやスケジュール、普段使うコマンドで各タスクがどのプロファイルと組み合わされているかを調べます。元のファイルは残し、v2 のファイルには別の名前を付けてください。拡張子だけを変えると、maa-cli は[片方しか読み込みません](03-profile.md#ファイル形式)。

### 一つの旧プロファイルを共有する二つのタスク

次の例では、`maa run daily` と `maa run jp` は同じ ADB 端末を使います。`daily` は中国大陸公式版でペンギン急便に匿名でデータを送信し、`jp` は日本版でデータを送信しません。どちらも起動済みのゲームで実行し、タスク終了後もゲームを開いたままにします。

`profiles/default.yaml`

```yaml
connection:
  preset: ADB
  address: "127.0.0.1:5555"
```

`tasks/daily.yaml`

```yaml
client_type: Official
tasks:
  - type: Fight
    params:
      times: { default: 2 }
      report_to_penguin: true
    variants:
      - condition: { type: Weekday, weekdays: [Mon, Wed], timezone: Official }
        params: { stage: "1-7" }
      - condition: { type: Weekday, weekdays: [Tue, Thu], timezone: Official }
        params: { stage: CE-6 }
```

`tasks/jp.yaml`

```yaml
client_type: YoStarJP
tasks:
  - type: Fight
    params:
      stage: { alternatives: ["1-7", "1-8"], default_index: 1 }
      times: 1
```

### クライアントとデータ送信設定に応じたプロファイルの分割

v2 ではクライアントとデータ送信の設定をプロファイルに記述します。二つの組み合わせにそれぞれプロファイルを作成し、実行時に `-p` で選びます。同じクライアントでも、データ送信の有無やユーザー ID が異なる場合はプロファイルを分けてください。旧設定でアカウントを指定していた場合は、[`account`](03-profile.md#アカウント) または [`sessions`](06-tasks.md#複数アカウント) を確認し、ログインを有効にします。

`profiles/cn.yaml`

```yaml
version: 2
client_type: Official
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
report:
  penguin: { enable: true }
```

`profiles/jp.yaml`

```yaml
version: 2
client_type: YoStarJP
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
```

### 条件と対話入力の書き換え

`daily` はゲーム内の日付で月曜から木曜までの間だけ実行します。v1 では `variants` のどの条件にも一致しないとタスクをスキップしますが、v2 では `overrides` のどの条件にも一致しなくても基本のパラメーターで実行します。そこで、まず `if` で実行する曜日を限定し、`overrides` で火曜と木曜のステージを CE-6 に変更します。回数の入力は `params` から `inputs` に移し、何も入力せずに Enter を押すと従来どおり 2 回になります。

`tasks/daily-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    if: { weekdays: [Mon, Tue, Wed, Thu], timezone: Game }
    params: { stage: "1-7" }
    inputs:
      times: { default: 2 }
    overrides:
      - if: { weekdays: [Tue, Thu], timezone: Game }
        params: { stage: CE-6 }
```

`strategy: merge` で一致する複数の項目を順に適用していた場合は、並び順を保ったまま `override_strategy: merge` に変更します。条件によって質問を変える場合は、`if` の条件が重ならないようにタスクを分けてください。

`jp` ではステージの選択肢を `alternatives` から `options` に移します。`default_index` は引き続き 1 から数えます。固定の回数は `params` に残します。

`tasks/jp-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    params: { times: 1 }
    inputs:
      stage: { options: ["1-7", "1-8"], default_index: 1 }
```

### プレビュー結果の比較

0.8 で移行前と移行後の組み合わせをそれぞれプレビューします。次のコマンドでは `--batch` で既定の回答を使います。既定値がない場合やほかの選択肢を確認する場合は、`--batch` を外し、端末で同じ回答を入力してください。パイプで回答を渡すと、v2 は自動的にバッチモードになり、パイプからの入力を無視します。

```bash
maa run daily --dry-run --batch -vv
maa run daily-v2 -p cn --dry-run --batch
maa run jp --dry-run --batch -vv
maa run jp-v2 -p jp --dry-run --batch
```

v1 では MaaCore とリソースのインストールが必要です。サマリーの `Unstarted` はタスクが実行されていないことを示します。パラメーターは `-vv` で標準エラー出力に表示される `Adding task` のログで確認できます。v2 では実行計画がそのまま表示されます。出力を 1 行ずつ照合する必要はありません。タスクの順序、ステージ、回数、クライアント、データ送信設定を確認してください。プレビューに反映されるのは現在の条件だけなので、通常の実行、上書き、スキップの各ケースを確認します。

`--dry-run` では端末に接続しません。タッチモードと切断時の再ログイン設定は別途確認してください。上の二つのプロファイルでは旧 ADB 設定の `MiniTouch` を引き継ぎ、`auto_reconnect: always` を明示しています。v2 で自動的に再ログインするのは、今回の実行で maa-cli がゲームを起動した場合だけです。この例では `start_game: false` なので、`always` を指定しても自動で再ログインしません。確認が済んだら、スクリプトとスケジュールのタスク名と `-p` の指定を更新します。

### AI エージェントへの移行依頼

```text
maa-cli 0.8 の移行ガイド https://github.com/MaaAssistantArknights/maa-cli/blob/v0.8.0-beta.2/docs/ja-JP/09-migration.md に従って v1 設定の移行を手伝ってください。まず maa dir config で設定ディレクトリを特定し、その内容をすべて読んでください。関連するスクリプトやスケジュールも調べ、実際に使われているタスクとプロファイルの組み合わせを一覧にしてください。
元のファイルをすべて残し、v2 設定は別名で保存してください。アカウント、ログイン、データ送信、理性回復剤や純正源石などの消費に関わる設定は、決める前に私に確認してください。回答にはアカウント情報やデータ送信用のユーザー ID をそのまま載せないでください。
旧設定は --dry-run -vv、新設定は --dry-run でプレビューし、質問には同じ回答を使ってタスクとパラメーターを一つずつ比較してください。違い、確認できなかった条件、プレビューでは検証できない動作を一覧にしてください。タスクを実際に実行したり、スクリプトやスケジュールを変更したりしないでください。
```

### v1 と v2 の違い

| v1 | v2 |
| --- | --- |
| `variants` でパラメーターを決め、一致しなければスキップ | [`if`](06-tasks.md#条件) で実行の可否を決め、[`overrides`](06-tasks.md#条件によるパラメーターの変更) でパラメーターを変更 |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"], timezone = "Game" }`（クライアント名は指定不可） |
| `StartUp` と `CloseDown` タスク、または `startup` と `closedown` | [`start_game` と `close_game`](06-tasks.md#ゲームの起動と終了)。既定で実行前に起動し、終了後にゲームを閉じる |
| 対話入力する項目は `params` に記述 | [`inputs`](06-tasks.md#実行時のパラメーター入力) に記述 |
| `StartUp` の `account_name` | プロファイルの [`account`](03-profile.md#アカウント) またはタスクファイルの [`sessions`](06-tasks.md#複数アカウント) |
| `[connection]` と `preset` | [`[device]`](04-devices.md) と `type`。タッチモードは `[device.controller]` で設定。既定値は端末の種類による |
| `[resource]` の `global_resource` と `platform_diff_resource` | [`client_type`](03-profile.md#クライアント) と端末の種類で決定 |
| 切断のたびに再ログイン | [`behavior.auto_reconnect`](03-profile.md#切断後の再ログイン) の既定値は `"once"`。アカウントごとに最大 1 回 |

v2 では `MaaFwAdb` タッチモードが廃止されました。`MaaTouch` に変更してください。`MaaFwAdb` で画面取得を高速化していた場合はプロファイルで[対応するエミュレーターの種類](04-devices.md)を選んでください。

## `cli.toml` のリソース設定の移行

0.8 では `resource.backend` と `[resource.remote]` も使えます。新しい [`[resource.source]`](08-update.md#リソース) に移行する場合は旧設定の両方を削除してください。併用はできません。

システムの Git でリソースを取得する例です。

```toml
[resource]
auto_update = true

[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

`libgit2` バックエンドは廃止されました。旧設定で `libgit2` を指定していた場合は内蔵の `gix` に自動で切り替わります。

## WPF GUI からのタスク移行

Windows 版 MAA の GUI から `gui.json` をエクスポートし、v2 タスクファイルに変換してインポートします。

```bash
maa migrate wpf gui.json daily.yaml
maa import daily.yaml
```

`gui.json` に複数の設定が含まれている場合は変換時に選択を求められます。`maa migrate wpf` に `--profile-name Default` を付ければ `Default` という名前の設定を直接選択できます。

この機能は試験段階です。初回実行前に以下を確認してください。

- **クライアント**：コマンドの案内に従い、v2 プロファイルの [`client_type`](03-profile.md#クライアント) を GUI と同じ値にします。
- **無効なタスク**：無効にしたゲーム起動タスクを除き、すべて保持されます。無効な状態は YAML では `enable: false` と表記されます。
- **イベントステージ**：変換時点の開催期間が記録され、その後は自動更新されません。
- **独自の基地配置プラン**：`filename` を確認します。相対パスの基準は `$MAA_CONFIG_DIR/infrast` です。変換時に `--custom-schedule <ファイル>` でプランファイルを指定することもできます。
- **BlackFlow の初期条件厳選**には `blackflow_start_animals` と `blackflow_start_rewards` が必要です。動物や報酬を指定しなかった場合も、変換後のタスクには `[]` と `0` が残ります。

最後にインポートしたタスクをプレビューします。

```bash
maa run daily --dry-run
```

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/ja-JP/config.md
