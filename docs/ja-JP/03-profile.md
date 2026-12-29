# 設定

接続先の端末とログインするアカウントはプロファイルで、実行内容はタスクファイルで指定します。日課を別の端末で実行するだけなら、プロファイルを切り替えるだけで済みます。

## 設定ディレクトリ

ターミナルで `maa dir config` を実行すると絶対パスが表示されます。以下ではこのディレクトリを `$MAA_CONFIG_DIR` と表記します。別の場所から設定を読み込むには環境変数 `MAA_CONFIG_DIR` を設定してください。

| パス | 内容 |
| --- | --- |
| `profiles/` | [プロファイル](#プロファイル)：接続先の端末、起動するクライアント、ログインするアカウント |
| `tasks/` | [タスクファイル](06-tasks.md)：実行内容と順序。1 ファイルが一つのカスタムタスクに対応 |
| `cli.toml` | [更新設定](08-update.md#更新設定) |
| `infrast/`、`copilot/`、`ssscopilot/` など | 基地の配置プランや作戦ファイルなど、タスクで使うファイル |
| `resource/` | [カスタムリソース](#カスタムリソース) |

## プロファイル

`maa init <端末の種類>` を実行すると、`profiles/` に `default` という名前の設定ファイルが作成されます。端末の種類とコマンドの対応は「[プロファイルの作成](02-quickstart.md#プロファイルの作成)」を参照してください。同名のファイルがあると `maa init` はエラーになり、上書きしません。

### 同じタスクを別の端末で実行する方法

普段エミュレーターで実行している `daily` を今日は Android スマートフォンで実行するとします。元の `default` は残し、`--name` でスマートフォン用のプロファイルを作成します。

```bash
maa init Generic --name phone
```

[スマートフォンを接続](04-devices.md#実機とその他の-android-エミュレーター)し、`-p` でプロファイル名（拡張子を除いたファイル名）を指定します。

```bash
maa run daily -p phone
```

次に `maa run daily` を実行するときは、`-p` を省略すれば従来どおり `default` が使われます。同じ端末に複数のサーバーのクライアントがある場合も、サーバーごとにプロファイルを作成できます。

### クライアント

必須項目は `version` と `[device]` だけです。既定では中国大陸公式版が起動します。ほかのサーバーは `client_type` で指定します。Android 端末で日本版を起動する例です。

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "Generic"
```

TOML では `client_type` と `account` を最初のテーブル見出し（`[device]` など）より前に書きます。`[device]` の下に書くと端末設定の一部になります。

サーバーによってアカウント切り替えとデータ送信の可否、および `timezone: Game` のときの[ゲーム内時刻](06-tasks.md#タイムゾーン)のタイムゾーンが決まります。タスクファイルの時間条件は既定ではクライアントに関係なくローカル時刻を使います。

| `client_type` | クライアント | タイムゾーン | アカウント切り替え | データ送信 |
| --- | --- | --- | --- | --- |
| `Official` | 中国大陸公式版 | UTC+8 | 可 | 可 |
| `Bilibili` | Bilibili 版 | UTC+8 | 可 | 可 |
| `txwy` | 繁体字中国語版 | UTC+8 | 可 | 不可 |
| `YoStarEN` | グローバル版 | UTC-7 | 不可 | 可 |
| `YoStarJP` | 日本版 | UTC+9 | 不可 | 可 |
| `YoStarKR` | 韓国版 | UTC+9 | 可 | 可 |

### アカウント

通常は現在ログイン中のアカウントを使います。日本版では切り替えはできません。対応サーバーで起動時に切り替えるには、その端末で対象アカウントに一度手動でログインしてください。maa-cli はログイン画面にあるアカウントを選ぶだけで、パスワードは入力しません。

`account` はアカウントを一意に特定できる部分だけで構いません。例えば末尾が `1234` の電話番号が一つしかない場合は次のように指定します。

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

数字だけでも引用符で囲んでください。`1234` を含む名前が複数ある場合は、区別できる別の部分を使います。

一度の実行で順番にログインする方法は「[複数アカウント](06-tasks.md#複数アカウント)」を参照してください。

### データ送信

既定では作戦のドロップや公開求人の結果を外部サイトに送信しません。[ペンギン急便データ統計処](https://penguin-stats.cn)と[一図流](https://ark.yituliu.cn)は個別に有効化できます。

以下は両方に送信し、ペンギン急便には指定したユーザー ID で、一図流には匿名で報告する例です。

```toml
version = 2

[device]
type = "MuMuPro"

[report.penguin]
enable = true
id = "12345678"

[report.yituliu]
enable = true
```

`id` は各サイトのユーザー ID です。匿名で送信するサイトでは `id` を省略します。

### その他の設定

```toml
version = 2

[device]
type = "MuMuPro"

[behavior]
auto_reconnect = "once"
deployment_with_pause = false

[advanced]
inference_engine = "cpu"
user_resource = false
```

| 項目 | 既定値 | 説明 |
| --- | --- | --- |
| `behavior.auto_reconnect` | `"once"` | 切断後に[再ログイン](#切断後の再ログイン)してタスクを再開するかどうか |
| `behavior.deployment_with_pause` | `false` | 自動戦闘、保全駐在、統合戦略でオペレーター配置時に一時停止するかどうか |
| `advanced.inference_engine` | MaaCore が選択 | 文字認識に使うデバイス。`"cpu"` は CPU、`"webgpu:0"` は WebGPU 経由で GPU 0 を使用 |
| `advanced.user_resource` | `false` | [カスタムリソース](#カスタムリソース)を読み込むかどうか |

Windows では `inference_engine` を `"0"` にすると DirectML 経由で GPU 0 を使えます。別の GPU を使う場合は番号を変更します。

### 切断後の再ログイン

自動で再ログインするのは今回の実行で maa-cli がゲームを起動した場合だけです。`maa fight` などの組み込みタスクを単独で実行した場合や、カスタムタスクに `start_game: false` を設定した場合は対象外です。

`[behavior]` の `auto_reconnect` で試行回数を制限します。

| 値 | 切断時の動作 |
| --- | --- |
| `"once"`（既定） | アカウントごとに 1 回まで再ログイン |
| `"always"` | 切断のたびに再ログイン |
| `"never"` | 再ログインしない |

再ログインすると中断したタスクを再開します。理性を消費する作戦、公開求人、統合戦略は残り回数だけ実行します。切断時に進行中だった戦闘も 1 回に数えます。基地の配置交代や復刻イベントの連続作戦など、再開できないタスクは失敗扱いになります。

**理性回復剤の使用数や投資回数が上限を超えることがあります。** 使用や投資の確定時に切断されると、maa-cli は操作が成功したか判断できません。

## カスタムリソース

> [!WARNING]
> ファイルの変更が MaaCore の動作にどう影響するか把握している場合にのみ有効にしてください。
>
> MaaCore のリソースは画面認識用の画像だけではありません。多くのタスクの処理手順も独自のドメイン固有言語（DSL）で記述されています。差し替えると認識する画面やタップ位置、その後の操作まで変わることがあります。

既定では無効です。差し替えるファイルは変更後のものを `$MAA_CONFIG_DIR/resource` の下に置きます。MaaCore 付属のファイルを編集する必要はありません。有効にすると同名のファイルはこちらが優先されます。

- 今回だけ有効にするには、コマンドの末尾に `--user-resource` を付けます。
- 特定のプロファイルで常に有効にするには、その `[advanced]` に `user_resource = true` を設定します。

[バックグラウンドサービス](07-background.md#バックグラウンドサービス)を使っている場合、リソースの変更をすぐに反映するにはサービスを再起動します。インストールしたサービスでは `maa daemon restart` を実行します。手動で起動したサービスでは、`Ctrl+C` で停止してから `maa daemon serve` を実行し直します。

## ファイル形式

本ガイドではプロファイルに TOML、タスクファイルに YAML を使いますが、どちらも TOML、YAML、JSON に対応しています。形式は拡張子で判定します。詳細は[コメント付きの設定例][example-config]を参照してください。

新規作成時は形式のバージョンを明記します。TOML では `version = 2`、YAML では `version: 2` です。省略すると 0.7 の v1 形式として扱われます。「[v1 設定の移行](09-migration.md#v1-設定の移行)」を参照してください。

同じディレクトリに拡張子だけが異なる同名の設定がある場合、`.json`、`.yaml`、`.yml`、`.toml` の順で最初の一つだけを読み込みます。例えば `daily.json` と `daily.yaml` があると、`maa run daily` は `daily.json` だけを読み込みます。`maa convert` で変換したら元のファイルは別の場所に移してください。

タスク名とプロファイル名にはドットを使用できます。例えば `daily.alt.yaml` のタスク名は `daily.alt` です。特定のファイルを指定するには、`maa run daily.yaml` のように拡張子を含めてください。

### エディターでの入力補完

[JSON Schema](https://json-schema.org/) 対応エディターでは、設定項目の補完と名前や値の検証ができます。`maa init` で作成したプロファイルにはスキーマの URL が最初から含まれているため、そのまま補完を使えます。

それ以外のプロファイルには、ファイルの先頭に `"$schema"` を追加します。

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/profile.schema.json"
```

YAML のタスクファイルでは、先頭行のコメントでスキーマを指定します。

```yaml
# yaml-language-server: $schema=https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/task.schema.json
```

`cli.toml` では、最上位（最初のテーブルヘッダーの前）に `"$schema"` を追加します。

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/cli.schema.json"
```

[example-config]: ../../examples
