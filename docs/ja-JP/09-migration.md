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

ここでは `profiles/default.toml` と `tasks/daily.toml` をそれぞれ `profiles/main.toml` と `tasks/daily-v2.toml` に変換します。別名で試せば従来の `maa run daily` は旧設定のまま使えます。拡張子だけを変更すると[片方しか読み込まれない](03-profile.md#ファイル形式)ので注意してください。

### ファイルの変換

`maa dir config` で表示される設定ディレクトリに移動し、次のコマンドを実行します。

```bash
maa migrate v1 profile profiles/default.toml profiles/main.toml
maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
```

元のファイルは変更されません。コメントは引き継がれません。実行時のクライアント選択など自動変換できない設定がある場合は、該当箇所を表示し、そのファイルの出力を見送ります。指示に従って修正してから再度変換してください。

### クライアントとデータ送信設定の確認

v1 ではタスクファイルでも指定できたクライアントとデータ送信の設定が、v2 ではプロファイルに集約されます。移行コマンドの案内に従って `profiles/main.toml` を確認し、不足分を補ってください。

例えば中国大陸公式版でペンギン急便に送信する場合は、最初のテーブル見出しより前に `client_type = "Official"` があることを確認し、次の設定を確認します。

```toml
[report.penguin]
enable = true
id = "12345678"
```

例の `id` を自分のユーザー ID に置き換えます。匿名で送信する場合はこの行を省略します。

### 動作確認と設定の切り替え

新しいタスクをプレビューし、ステージ、回数、実行順を確認します。

```bash
maa run daily-v2 -p main --dry-run
```

問題がなければ一度実行します。

```bash
maa run daily-v2 -p main
```

同じプロファイルを使うほかの v1 タスクも先に移行します。すべて確認できたら旧ファイルを設定ディレクトリの外に移し、`main.toml` を `default.toml` に、`daily-v2.toml` を `daily.toml` に変更します。これで従来の `maa run daily` が新設定で動きます。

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

v2 では `MaaFwAdb` タッチモードが廃止され、移行時に `MaaTouch` に自動変換されます。`MaaFwAdb` で画面取得を高速化していた場合はプロファイルで[対応するエミュレーターの種類](04-devices.md)を選んでください。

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
