# 0.7 からの移行

0.7 で `maa install` を使って MaaCore をインストールした場合は、0.8 への更新後にもう一度 `maa install` を実行し、MaaCore とリソースを再インストールしてください。パッケージマネージャーで MaaCore をインストールした場合は、`maa hot-update` でリソースだけをダウンロードしてください。

設定をすぐに移行する必要があるかどうかは、普段使うコマンドによって異なります。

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

macOS と Windows では既定のディレクトリが変わりました。Linux や独自に指定したパスには影響しません。以前のディレクトリに設定が見つかった場合は、エラーメッセージに従って新しいディレクトリに設定をコピーしてください。コピーが完了するまで、スケジュールされたタスクは失敗します。

- **Linux 向け配布バイナリ**には glibc 2.39 以上が必要です。古い環境では [Homebrew](01-install.md#パッケージマネージャー) を使うか、[ソースからビルド](01-install.md#ソースからのビルド)してください。
- **ソースからのビルド**では `--features` から `git2` を削除します。内蔵 Git は常に有効です。
- **SSH 経由でのリソース更新**にはシステムに `ssh` が必要です。旧設定の `passphrase` を削除し、ssh-agent を使うかターミナルでパスフレーズを入力します。
- **スクリプトでインストール先を参照する場合**は `maa dir library`、`maa dir resource`、`maa dir hot-update` で現在のパスを取得してください。更新で MaaCore やリソースの場所が変わる場合があります。

0.8 ではインストール先が変わります。0.7 に戻す必要がなくなったら、`maa cleanup` で古いファイルを削除できます。

## v1 設定の移行

`maa dir config` で設定ディレクトリを確認し、元のファイルを残して新しいファイルに別の名前を付けます。プロファイルとタスクファイルの両方の最上位に `version: 2`（TOML では `version = 2`）を指定してください。

### [プロファイル](03-profile.md) に移す設定（`profiles/`）

| v1 の設定 | v2 のプロファイル |
| --- | --- |
| `connection.preset` | `device.type`。通常の ADB 接続には `Generic`、それ以外には対応する[デバイスの種類](04-devices.md)を指定 |
| `connection.address`、`connection.adb_path` | `device.address`、`device.adb_path`。アドレスを自動取得する機種では `address` を省略 |
| `connection.config` | `device.controller.config` |
| `instance_options.touch_mode` | `device.controller.touch_mode`。`MacPlayTools` は `device.type = "PlayCover"` に変更し、`touch_mode` は省略 |
| `instance_options.adb_lite_enabled` | `device.controller.adb_lite` |
| `instance_options.kill_adb_on_exit` | 対応する設定がないため削除 |
| `instance_options.deployment_with_pause` | `behavior.deployment_with_pause` |
| `resource.global_resource`、`resource.platform_diff_resource` | 両方とも削除。`client_type` と `device.type` から自動選択 |
| `resource.user_resource` | `advanced.user_resource` |
| `static_options.cpu_ocr`、`static_options.gpu_ocr` | `advanced.inference_engine`。CPU は `"cpu"`、GPU は `"webgpu:0"` などの文字列で指定 |
| `behavior.auto_reconnect` | `true` は `"always"`、`false` は `"never"` に変更。既定値は切断のたびに再ログインから[アカウントごとに最大 1 回](03-profile.md#切断後の再ログイン)に変更 |
| タスクファイルの `client_type` または `params.client_type` | `client_type`。送信先サーバーはクライアントで決まるため、タスクから `params.server` を削除 |
| `StartUp` の `params.account_name` | [`account`](03-profile.md#アカウント)。複数の場合はタスクファイルの [`sessions`](06-tasks.md#複数アカウント) ごとに `account` を指定。ログインには `start_game` を有効化 |
| `params.report_to_penguin`、`params.penguin_id` | `report.penguin.enable`、`report.penguin.id` |
| `params.report_to_yituliu`、`params.yituliu_id` | `report.yituliu.enable`、`report.yituliu.id` |

ADB コントローラーでは `device.controller.type` に `ADB` を指定します。クライアント、[データ送信](03-profile.md#データ送信)の有無、送信 ID が異なる場合は、プロファイルを分けて `-p` で選択してください。

v2 では `MaaFwAdb` タッチモードが廃止されました。`MaaTouch` に変更してください。`MaaFwAdb` で画面取得を高速化していた場合はプロファイルで[対応するエミュレーターの種類](04-devices.md)を選んでください。

### [タスクファイル](06-tasks.md) に書く設定（`tasks/`）

| v1 の設定 | v2 のタスクファイル |
| --- | --- |
| `StartUp` と `CloseDown` タスク、または `startup` と `closedown` | 両タスクを削除し、最上位で `start_game` と `close_game` を指定。どちらも既定は `true`。起動や終了を行わない場合はそれぞれ `false` に変更 |
| タスクの `type` | タスク名の大文字と小文字を正しい表記に合わせます。たとえば `fight` や `FIGHT` は `Fight` に、`ssscopilot` は `SSSCopilot` に変更します。 |
| `params` | パラメーター名の綴りと大文字・小文字を確認し、タスクがサポートしていない項目を削除してください。固定値は `params` に残し、対話入力する項目は同じ階層の [`inputs`](06-tasks.md#実行時のパラメーター入力) に移動。両方に同じ項目を書かない |
| `alternatives` | `options` に変更。`default_index` は引き続き 1 始まり。省略時に先頭を選ぶ動作を保つには `default_index: 1` を指定 |
| `deps` | `deps` は削除します。v2 では別の回答に応じて質問を出し分けられないため、選択肢ごとに設定を分けてください。 |
| `variants` | 1 件なら条件をタスクの [`if`](06-tasks.md#条件) に、パラメーターを `params` にまとめる。複数なら [`overrides`](06-tasks.md#条件によるパラメーターの変更) の各項目に `if` と `params` を指定 |
| `strategy` | `override_strategy` (`first` / `merge`) |

すでに v2 をお使いの場合は、`inputs` 内の各質問から `type` を削除し、タスク自体の `type` は残してください。例えば `times: { type: int }` は `times: {}` に変更します。

**スキップ条件に注意してください。** v1 はどの分岐にも一致しないとタスクをスキップします。v2 は `overrides` に一致しなくても基本のパラメーターで実行します。スキップするには、タスクの `if` に `any` ですべての分岐条件を列挙します。無条件の分岐があればタスクの `if` は省略します。

分岐ごとに質問が異なる場合は `if` が重ならないタスクに分けます。

| 条件の `type` | `if` の書き方（`type` は削除） |
| --- | --- |
| `Always` | タスクの `if` は省略。`first` の最後の既定分岐では、それまでの条件を `any` にまとめて `not` で反転 |
| `Weekday` | `weekdays` |
| `DayMod` | `divisor`、`remainder` |
| `Time` + `start`、`end` | `time_from`、`time_until` |
| `DateTime` + `start`、`end` | `date_from`、`date_until` |
| `OnSideStory` | `on_side_story: true`。`client` を削除。プロファイルの `client_type` でイベントを判定 |
| `And` / `Combined` + `conditions` | `all` |
| `Or` + `conditions` | `any` |
| `Not` + `condition` | `not` |

`timezone` にクライアント名を指定していた場合は `Game` に変更します。プロファイルのクライアントが使われます。整数や省略時は変更不要です。

### プレビュー結果の比較

0.8 で移行前と移行後の組み合わせをそれぞれプレビューします。次のコマンドでは `--batch` で既定の回答を使います。既定値がない場合やほかの選択肢を確認する場合は、`--batch` を外し、端末で同じ回答を入力してください。パイプで回答を渡すと、v2 は自動的にバッチモードになり、パイプからの入力を無視します。

```bash
maa run daily -p default --dry-run --batch -vv
maa run daily-v2 -p default-v2 --dry-run --batch
```

v1 では MaaCore とリソースのインストールが必要です。サマリーの `Unstarted` はタスクが実行されていないことを示します。パラメーターは `-vv` で標準エラー出力に表示される `Adding task` のログで確認できます。v2 では実行計画がそのまま表示されます。出力を 1 行ずつ照合する必要はありません。タスクの順序、ステージ、回数、クライアント、データ送信設定を確認してください。プレビューに反映されるのは現在の条件だけなので、通常の実行、上書き、スキップの各ケースを確認します。

`--dry-run` では端末に接続しません。タッチモードは別途確認してください。v2 で自動的に再ログインするのは今回の実行でゲームを起動した場合だけです。`start_game: false` なら `"always"` でも再ログインしません。確認後にスクリプトやスケジュールのタスク名と `-p` を更新してください。

### AI エージェントへの移行依頼

```text
maa --version を実行し、<ref> を対応するバージョンタグ（Nightly では nightly）に置き換えてください。移行ガイド https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/<ref>/docs/ja-JP/09-migration.md に従って v1 設定の移行を手伝ってください。まず maa dir config で設定ディレクトリを特定し、その内容をすべて読んでください。関連するスクリプトやスケジュールも調べ、実際に使われているタスクとプロファイルの組み合わせを一覧にしてください。
元のファイルをすべて残し、v2 設定は別名で保存してください。アカウント、ログイン、データ送信、理性回復剤や純正源石などの消費に関わる設定は、決める前に私に確認してください。回答にはアカウント情報やデータ送信用のユーザー ID をそのまま載せないでください。
旧設定は --dry-run -vv、新設定は --dry-run でプレビューし、質問には同じ回答を使ってタスクとパラメーターを一つずつ比較してください。違い、確認できなかった条件、プレビューでは検証できない動作を一覧にしてください。タスクを実際に実行したり、スクリプトやスケジュールを変更したりしないでください。
```

## `cli.toml` のリソース設定の移行

`cli.toml` から `[core.components]` と `[cli.components]` を削除し、インストールや更新用のスクリプトから `--no-resource` を削除してください。これらの設定は無視されます。MaaCore の動的ライブラリと基本リソースは一緒に更新されます。`binary = false` を指定していても、`maa self update` は実行ファイルを更新します。

MaaCore のダウンロードミラーの速度測定は廃止されました。インストールや更新のスクリプトから `--test-time`（`-t`）を削除してください。残っているとコマンドが失敗します。`cli.toml` の `core.test_time` は残っていても無視されます。

MirrorChyan を使用する場合、自動更新の確認時に毎回最新のリソースバージョンを問い合わせます。従来の `resource.source.check_interval` は無視されます。イベント情報や緊急修正の確認間隔には引き続き `hot_update.check_interval` が適用されます。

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

`backend` を省略した場合や、旧設定で `"libgit2"` を指定していた場合は、内蔵の `gix` を使用します。引き続きシステムの Git を使うには、`backend = "git"` を指定し、Git 2.41 以降をインストールしてください。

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
