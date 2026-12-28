# 0.7 からのアップグレード

0.8 では新しい v2 の設定形式を使用します。複数のアカウントに対応し、実行前に設定の誤りを検査します。古い v1 形式は 0.8 でも `maa run` で実行できますが、0.9 では対応を終了します。v1 の書き方は [0.7.9 のドキュメント][v1-doc]を参照してください。

## 互換性のない変更

| 変更 | 必要な対応 |
| --- | --- |
| Linux のビルド済みバイナリには glibc 2.39 以降が必要 | それより古いシステムでは[ソースコードからビルド](install.md#ソースコードからのビルド)する |
| `maa fight` などの[定義済みタスク](usage.md#定義済みタスク)には v2 の profile が必要 | `maa init` で作成するか、既存の profile を[移行](#v1-の設定の移行)する |
| `maa startup`、`maa closedown`、`maa fight` は、クライアント、アカウント、レポートのオプションを受け付けない | [profile](config.md#profile) に記述する |
| v1 と v2 のどちらでも `-a` と `--addr` は使用できない | profile の v1 では `connection.address`、v2 では `device.controller.address`（AVD は `device.address`）にアドレスを設定し、スクリプトや定期実行では `-p <名前>` で profile を選択する |
| `overlays/` のファイルは読み込まれず、定義済みタスクに対応するファイルがあるとエラーになる | 必要なパラメータをコマンドラインまたは[カスタムタスク](tasks.md)に記述し、ファイルを削除する |
| `maa init` は v2 の profile を作成し、デフォルトの形式は TOML | v1 のタスクファイルがある場合は、`--name` で別の名前を指定するか、先にタスクファイルを移行する |
| `maa migrate wpf` は v2 のタスクファイルを生成する | v2 の profile と組み合わせて使用する |
| SSH でリソースを更新するには `ssh` のインストールが必要で、`passphrase` は読み込まれない | ssh-agent を使用するか、ターミナルでパスフレーズを入力する |
| MaaCore とリソースのインストール先は、更新のたびに変わる | スクリプトでは `maa dir library`、`maa dir resource`、`maa dir hot-update` で取得する |
| `maa remainder` はデフォルトで、ローカル時間ではなく v2 の profile のゲーム時間を使用する | ローカル時間を使用する場合は `--timezone=Local` を付ける |
| Cargo の feature `git2`、`vendored-openssl`、`vendored-libgit2` は削除され、内蔵の Git 実装は常に有効 | ソースコードからビルドする場合は `--features` を変更する |

0.7 でインストールした MaaCore とリソースは、次回の更新まで引き続き使用できます。更新は新しいディレクトリにインストールされ、0.7 のファイルは変更されないため、0.7 に戻すこともできます。不要になったら、`maa cleanup` を実行してこれらのファイルを削除します。

## v1 の設定の移行

1 回の実行では、profile とタスクファイルのバージョンが同じである必要があるため、一緒に移行します。`profiles/default.toml` と `tasks/daily.toml` を例に説明します：

1. 新しいファイルに変換します。元のファイルは変更されず、そのコメントは引き継がれません：

   ```bash
   cd "$(maa dir config)"
   maa migrate v1 profile profiles/default.toml profiles/main.toml
   maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
   ```

2. コマンドの指示に従って profile を確認します。古いタスクファイルにはクライアントとレポートの設定が含まれており、これらは新しい profile に記述する必要があります：

   ```toml
   client_type = "Official"

   [report.penguin]
   enable = true
   id = "12345678"
   ```

3. 変換したタスクをプレビューし、確認してから実行します：

   ```bash
   maa run daily-v2 -p main --dry-run
   maa run daily-v2 -p main
   ```

すべて移行したら、古いファイルを削除し、新しいファイルを元の名前に変更できます。maa-cli は拡張子だけが異なるファイルのうち 1 つしか読み込まないため、新旧のファイルを拡張子だけの違いで並べないでください。

実行時にクライアントを選択するなど、v2 で表現できない内容がタスクファイルにある場合、コマンドは該当する箇所を示し、ファイルを生成しません。

### v1 と v2 の違い

| v1 | v2 |
| --- | --- |
| タスクの `variants` がパラメータを決め、一致するものがなければタスクをスキップする | [`overrides`](tasks.md#条件によるパラメータの変更) がパラメータを変更し、[`if`](tasks.md#条件) が実行するかどうかを決める |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"] }`。デフォルトでゲーム時間を使用する |
| `StartUp` と `CloseDown` タスク、または `startup` と `closedown` | [`start_game` と `close_game`](tasks.md#ゲームの起動と終了)。デフォルトですべてのタスクの前にゲームを起動し、後に終了する |
| 入力が必要なパラメータを `params` に記述する | [`inputs`](tasks.md#実行時の入力) に記述する |
| `StartUp` の `account_name` | profile の [`account`](config.md#アカウント)、またはタスクファイルの [`sessions`](tasks.md#複数のアカウント) |
| `[connection]` とその `preset` | [`[device]`](config.md#デバイス) の `type` でデバイスを指定。通常の ADB 接続には `Generic` を選び、接続設定は `[device.controller]` に記述する |
| `[instance_options]` の `touch_mode` | `device.controller.touch_mode` の既定値は `MiniTouch` から `MaaTouch` に変更。`MaaFwAdb` の場合、移行時にメッセージを表示して `MaaTouch` に切り替える |
| `[resource]` の `global_resource` と `platform_diff_resource` | [`client_type`](config.md#クライアント) とデバイスの種類によって決まる |
| 切断後は常に再ログインする | [`behavior.auto_reconnect`](config.md#その他のオプション) のデフォルトは `"once"` で、アカウントごとに 1 回まで |

## `cli.toml` のリソース設定の移行

`cli.toml` の移行は必須ではありません。`resource.backend` と `[resource.remote]` は引き続き使用でき、バックエンド `libgit2` は `gix` と同じ意味になります。[`[resource.source]`](cli-config.md#リソース) に切り替える場合は、新旧の書き方を同時に使用できないため、この 2 つを削除してください：

```toml
[resource]
auto_update = true

# 元は resource.backend と [resource.remote]
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

## WPF GUI のタスクの移行

`maa migrate wpf` は、MAA の Windows 版 GUI からエクスポートした設定をタスクファイルに変換します。これは実験的な機能です。実行する前に、生成されたファイルをよく確認してください：

```bash
maa migrate wpf gui.json daily.yaml
maa migrate wpf gui.json daily.yaml --profile-name Default # 特定の設定を選択
```

- デフォルトでは GUI の現在の設定を使用します。出力ファイルを省略すると、`gui.json` の隣に `gui.toml` を生成します。同名のファイルがある場合はエラーになります。
- コマンドは GUI で使用しているクライアントを表示します。profile の `client_type` に同じものを設定してください。
- 無効にしたタスクは `enable = false` を付けて残します。
- イベントのステージの開催期間は移行時のイベント情報に基づき、その後は自動で更新されません。
- 基地計画のファイルのパスは変わりません。現在のコンピュータでアクセスできることを確認してください。

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/ja-JP/config.md
