# CLI の設定

`$MAA_CONFIG_DIR/cli.toml` は、MaaCore、リソース、maa-cli をどのようにインストール、更新するかを指定します。`$MAA_CONFIG_DIR` は[設定ディレクトリ](config.md)を表します。すべてのフィールドは省略でき、このファイルがない場合はすべてデフォルト値を使用します。例えば、ベータ版の MaaCore を使用し、タスクを実行するたびにリソースを更新するには、次のようにします：

```toml
[core]
channel = "Beta"

[resource]
auto_update = true
```

コメント付きの完全な例は[設定例][example-config]を参照してください。

## ダウンロードが遅い場合

GitHub へのアクセスが遅い場合は、次の方法があります：

- **MaaCore と maa-cli のパッケージ**：`github_proxy` で GitHub のプロキシを設定します。GitHub Release のすべてのダウンロード URL の前に、このアドレスを付けます。

  ```toml
  github_proxy = "https://gh-proxy.org/"
  ```

- **リソース**：[MirrorChyan](#mirrorchyan) を使用するか、`url` にミラーリポジトリを設定します。

  ```toml
  [resource.source]
  type = "git"
  url = "https://example.com/MaaResource.git"
  ```

- **maa-cli のバージョン情報**：`cli.api_url` に別のアドレスを設定します。

## MaaCore

`[core]` は `maa install` と `maa update` で使用します：

| フィールド | デフォルト値 | 説明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新チャンネル。`"Stable"`、`"Beta"`、`"Alpha"` のいずれか。`"Alpha"` は Windows のみ対応 |
| `test_time` | `3` | ダウンロードの前に各ミラーの速度を測定する時間（秒）。`0` は測定しない |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 最新バージョンを確認するアドレス |
| `components.library` | `true` | MaaCore の動的ライブラリをインストールするかどうか |
| `components.resource` | `true` | MaaCore 付属のリソースをインストールするかどうか |

`components` は、その一部を自分で管理する場合に使用します。両者のバージョンが異なると正常に動作しない可能性があるため、通常は変更する必要はありません。

## maa-cli

`[cli]` は `maa self update` で使用します：

| フィールド | デフォルト値 | 説明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新チャンネル。`"Stable"`、`"Beta"`、`"Nightly"` のいずれか |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 最新バージョンを確認するアドレス |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | パッケージをダウンロードするアドレス |
| `components.binary` | `true` | maa-cli の実行ファイルをインストールするかどうか |

## リソース

MaaCore には基本的なリソースが付属しています。`[resource]` は、ゲームの更新に対応したリソースを MaaResource からどのように取得するかを指定し、`maa hot-update`、`maa install`、`maa update` で使用します：

| フィールド | デフォルト値 | 説明 |
| --- | --- | --- |
| `auto_update` | `false` | タスクを実行するたびにリソースを更新するかどうか |
| `warn_on_update_failure` | `false` | 更新に失敗したときに警告だけを表示し、インストール済みのリソースを使い続けるかどうか |
| `source` | Git で更新 | リソースの取得元。Git または MirrorChyan |

### Git

```toml
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
ssh_key = "~/.ssh/id_ed25519"
```

| フィールド | デフォルト値 | 説明 |
| --- | --- | --- |
| `backend` | `"git"` | `"git"` はシステムの `git` コマンドを使用し、インストールされていなければ内蔵の `"gix"` を使用する |
| `url` | GitHub の MaaResource | リポジトリのアドレス。HTTPS と SSH に対応 |
| `branch` | リポジトリのデフォルトブランチ | 使用するブランチ |
| `ssh_key` | `ssh` のデフォルトの鍵 | SSH のアドレスで使用する秘密鍵 |

SSH のアドレスを使用するには、`ssh` のインストールが必要です。秘密鍵にパスフレーズがある場合は、`ssh` がターミナルで入力を求めます。無人で実行する場合は ssh-agent を使用してください。

### MirrorChyan

[MirrorChyan](https://mirrorchyan.com/en/projects?rid=MAA) は第三者によるダウンロードサービスで、有効な CDK が必要です：

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MIRRORCHYAN_CDK" }
check_interval = 600
```

`cdk` には次の書き方があります：

| 書き方 | 意味 |
| --- | --- |
| `{ env = "MIRRORCHYAN_CDK" }` | 環境変数から読み込む。定期実行では、その環境でもこの変数を設定する必要がある |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | コマンドの出力を使用する。例えばパスワードマネージャーから読み込む |
| `"CDK"` | 設定ファイルに直接記述する |
| `true` | 毎回ターミナルで入力する。`--batch` では使用できない |

`check_interval` は、タスクの実行時に更新を確認する最短の間隔（秒）です。デフォルトは `600` で、`0` は毎回確認します。`maa hot-update` は常に確認します。

取得元、`url`、`branch` の変更は、次回の更新から有効になります。

## イベント情報

イベント情報と少量の緊急更新のリソースは、`resource.auto_update` に関係なく、タスクを実行するたびに自動で更新されます。更新に失敗したときは警告だけを表示し、既存のファイルを使い続けます。`[hot_update]` でダウンロードの方法を指定します：

| フィールド | デフォルト値 | 説明 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | ダウンロード元のアドレス |
| `check_interval` | `600` | 更新を確認する最短の間隔（秒）。`0` は毎回確認する |

[example-config]: ../../crates/maa-cli/config_examples
