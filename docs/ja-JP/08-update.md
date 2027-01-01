# 更新

ゲームの更新後に新ステージや新オペレーターを認識できないときは、まず `maa hot-update` でリソースを更新します。新しい自動化機能を使うには MaaCore を更新してください。コマンドラインツールの maa-cli は別途更新します。

```bash
maa hot-update  # リソースとイベント情報のみ更新
maa update      # MaaCore とリソースを更新
maa self update # maa-cli 本体を更新
```

パッケージマネージャーで導入した MaaCore や maa-cli は同じ方法で更新してください。リソースには引き続き `maa hot-update` が使えます。

更新で実行中のタスクが中断されることはありません。ダウンロードに失敗しても現在のバージョンを使えます。リソースを変更する場合はインストール先を直接編集せず、[カスタムリソース](03-profile.md#カスタムリソース)を使ってください。

バックグラウンドサービスを使っている場合は、maa-cli の更新後、すべてのタスクが終了してから[サービスを手動で再起動](07-background.md#maa-cli-の更新後)してください。

## 更新チャネル

MaaCore と maa-cli は既定で安定版を使います。コマンドラインで指定したチャネルは今回の更新にのみ適用されます。たとえば、`maa self update beta` は Beta チャネルから maa-cli を更新します。MaaCore や `cli.toml` に変更はありません。

| コンポーネント | チャネル |
| --- | --- |
| MaaCore | `Stable`、`Beta`、`Alpha`（Windows のみ） |
| maa-cli | `Stable`、`Beta`、`Nightly`（毎日ビルド） |

既定値を変更するには[更新設定](#更新設定)で `channel` を指定します。

通常 `maa self update` は新しいバージョンだけをインストールします。プレリリース版からバージョン番号の低い安定版に戻すには `--force` が必要です。

```bash
maa self update stable --force
```

## 更新設定

[設定ディレクトリ](03-profile.md#設定ディレクトリ)に `cli.toml` を作成し、変更する項目だけを書きます。全項目と説明は[設定例][example-config]を参照してください。

タスクの実行前にMaaResource を自動更新するには、次の設定を追加します。

```toml
[resource]
auto_update = true
```

`resource.auto_update` は既定で無効です。無効でも実行前に[イベント情報](#イベント情報)と一部の緊急修正リソースの更新を確認します。

## ダウンロードが遅いとき

maa-cli とリソースは既定で GitHub からダウンロードします。MaaCore はリリース情報に記載された URL を使用します。

MaaCore や maa-cli のダウンロードが遅い場合は `cli.toml` の最上位（すべての `[テーブル名]` より前）に `github_proxy` を設定できます。GitHub のダウンロード URL の先頭にこの値が付きます。ファイルが改ざんされるおそれがあるため、信頼できるプロキシだけを使ってください。

```toml
# github_proxy = "https://proxy.example.com/"
```

- リソースが遅い場合：[Git](#git) の `url` をミラーの URL に変更するか、[MirrorChyan](#mirrorchyan) を使います。
- maa-cli の最新バージョン番号を取得できない場合：`[cli]` の `api_url` で別の問い合わせ先を指定します。

## MaaCore

`[core]` は `maa install` と `maa update` に適用されます。

| 項目 | 既定値 | 説明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新チャネル。`"Stable"`、`"Beta"`、`"Alpha"`（Windows のみ） |
| `test_time` | `3` | 旧設定との互換性のために受け付けます。速度測定は行いません。 |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 最新バージョンの問い合わせ先 |

maa-cli は同じリリースの MaaCore 動的ライブラリと基本リソースを一緒にインストールします。追加リソースだけを更新するには `maa hot-update` を実行してください。

`maa update` は `maa install` でインストールした MaaCore を新しいバージョンに更新します。ファイルが欠落または破損している場合は、MaaCore を使用するすべてのタスクを停止してから、`maa install --force` で選択したチャンネルのバージョンを再インストールしてください。

ダウンロードしたパッケージのサイズを確認した後、修復処理は既存のインストールを削除します。その後で処理が中断した場合は、再度 `maa install` を実行してください。

## maa-cli

`[cli]` は `maa self update` に適用されます。

| 項目 | 既定値 | 説明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新チャネル。`"Stable"`、`"Beta"`、`"Nightly"` |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 最新バージョンの問い合わせ先 |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | パッケージのダウンロード元 |

## リソース

MaaCore 付属リソースは本体と同時に配布されます。ゲーム更新後の新リソースはまず [MaaResource][maa-resource] リポジトリに公開されます。maa-cli は個別に取得した新リソースを優先するため、MaaCore の次のリリースを待つ必要はありません。

`[resource]` で実行前の自動更新を設定します。取得元の設定は `maa hot-update`、`maa install`、`maa update` にも適用されます。

| 項目 | 既定値 | 説明 |
| --- | --- | --- |
| `auto_update` | `false` | タスク実行前に自動更新するか |
| `warn_on_update_failure` | `false` | 更新失敗時に警告だけを出して旧リソースを使い続けるか |
| `source` | Git | 取得元。[Git](#git) または [MirrorChyan](#mirrorchyan) |

### Git

既定では Git を使います。リポジトリやブランチを変更するには `[resource.source]` に `url` または `branch` を設定します。

```toml
[resource.source]
type = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
# branch = "main"
# ssh_key = "~/.ssh/id_ed25519"
```

| 項目 | 既定値 | 説明 |
| --- | --- | --- |
| `backend` | `"gix"` | 既定では内蔵の `gix` を使用します。`"git"` に設定すると、システムの Git 2.41 以降が必要です。Git が見つからない場合は更新に失敗します。 |
| `url` | GitHub の MaaResource | リポジトリの URL。HTTPS と SSH に対応 |
| `branch` | リポジトリの既定ブランチ | ブランチ名 |
| `ssh_key` | `ssh` の既定の鍵 | SSH 接続時の秘密鍵のパス |

HTTPS でダウンロードする際、内蔵の `gix` バックエンドは Git の `http.proxy` 設定を使用します。空文字列を設定するとプロキシが無効になります。直接接続するホストは環境変数 `NO_PROXY` で指定できます。

SSH の URL を使うには `ssh` が必要です。秘密鍵にパスフレーズがあると `ssh` がターミナルで入力を求めます。定期実行では入力できないので、先に `ssh-agent` を設定してください。

### MirrorChyan

GitHub の代わりに外部サービス [MirrorChyan](https://mirrorchyan.com/en/projects?rid=MAA) からリソースを取得するには有効な CDK が必要です。平文保存を避けるため、環境変数やパスワードマネージャーから渡すことをおすすめします。

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MAA_MIRRORCHYAN_CDK" }
check_interval = 600
```

| `cdk` の書式 | 取得元 |
| --- | --- |
| `{ env = "MAA_MIRRORCHYAN_CDK" }` | 環境変数。[定期実行](07-background.md#実行環境)では `MAA_` で始まる名前が必要 |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | コマンドの出力（パスワードマネージャーなど） |
| `"CDK"` | 設定ファイル内の平文 |
| `true` | 毎回ターミナルで入力。`--batch` では使用不可 |

`check_interval` は自動更新チェックの最短間隔（秒）です。既定値は `600` で、`0` なら毎回確認します。手動で `maa hot-update` を実行すると MirrorChyan のリソースは必ず即座に確認します。

## イベント情報

開催中のイベントと開放中のステージの情報は [`on_side_story`](06-tasks.md#条件) の条件判定に使います。`--dry-run` によるプレビューと `maa closedown` では更新しません。ダウンロードに失敗すると警告を出してローカルファイルを使い続けます。

`[hot_update]` はイベント情報と一部の緊急修正リソースの更新設定です。MirrorChyan と異なり、手動の `maa hot-update` にも確認間隔が適用されます。

`maa hot-update` はこれらのファイルと MaaResource を並行して更新します。ファイルのダウンロードに失敗した場合は、MaaResource の更新が終わってからエラーを報告します。成功した更新はそのまま残ります。

| 項目 | 既定値 | 説明 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | ダウンロード元 |
| `check_interval` | `600` | 更新確認の最短間隔（秒）。`0` で毎回確認 |

[example-config]: ../../examples/cli.toml
[maa-resource]: https://github.com/MaaAssistantArknights/MaaResource
