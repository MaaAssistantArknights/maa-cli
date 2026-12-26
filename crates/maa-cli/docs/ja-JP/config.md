# 設定

maa-cli の設定は 3 つの部分に分かれています：

- **Profile**：どのデバイスで実行するか。ゲームクライアント、接続方法、アカウント、レポートの設定を含みます。
- **カスタムタスク**：どのタスクを実行するか。タスクのパラメータと条件を含みます。
- **`cli.toml`**：MaaCore、リソース、maa-cli をどのようにインストール、更新するか。通常は変更する必要はありません。

これらは設定ディレクトリにあります。そのパスは `maa dir config` で確認でき、環境変数 `MAA_CONFIG_DIR` で変更できます。以下では設定ディレクトリを `$MAA_CONFIG_DIR` と表記します：

| パス | 内容 |
| --- | --- |
| `profiles/` | [Profile](#profile)。デフォルトでは `default` を使用する |
| `tasks/` | [カスタムタスク](tasks.md)。1 つのファイルが 1 つのタスクになる |
| `cli.toml` | [CLI の設定](cli-config.md) |
| `infrast/`、`copilot/`、`ssscopilot/` など | カスタム基地計画や作業など、タスクが使用するファイル |
| `resource/` | [カスタムリソース](#カスタムリソース) |

## 最小限の設定

カスタムタスクの実行に必要なファイルは 2 つだけです。`profiles/default.toml` でデバイスを指定します：

```toml
version = 2

[device]
type = "MuMuPro"
```

`tasks/daily.yaml` に実行するタスクを並べます：

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
  - type: Mall
    params: { shopping: true }
  - type: Award
```

プレビューしてから実行します：

```bash
maa run daily --dry-run
maa run daily
```

## ファイル形式

すべての設定ファイルは TOML、YAML、JSON のいずれかの形式で記述でき、形式は拡張子で決まります。`daily.yaml` と `daily.toml` のように拡張子だけが異なるファイルを同時に置かないでください。maa-cli はそのうちの 1 つしか読み込みません。形式は `maa convert` で変換できます。

Profile とタスクファイルには `version = 2` が必要です。`version` のないファイルは古い v1 形式で、[移行](migration.md#v1-の設定の移行)が必要です。

エディタは [JSON Schema][schema-dir] を使って設定ファイルを検査し、入力を補完できます。TOML と JSON では、フィールド `$schema` に JSON Schema のパスまたは URL を指定します。YAML では、ファイルの 1 行目にコメント `# yaml-language-server: $schema=<パスまたは URL>` を記述します：

| ファイル | JSON Schema |
| --- | --- |
| Profile | [`v2/profile.schema.json`][profile-schema] |
| タスクファイル | [`v2/task.schema.json`][task-schema] |
| `cli.toml` | [`cli.schema.json`][cli-schema] |

コメント付きの完全な例は[設定例][example-config]を参照してください。

## Profile

Profile はディレクトリ `$MAA_CONFIG_DIR/profiles` にあります。デフォルトでは `default` を使用し、`-p <名前>` で別の profile を選択できます。例えば、エミュレータごとに 1 つずつ作成できます。`maa init` は質問に答える形で profile を作成し、`maa init --name <名前>` は別の名前の profile を作成します。

`version` と `device` 以外のフィールドはすべて省略できます。

### デバイス

`device.type` でデバイスの種類を指定します：

| `type` | デバイス | `address` のデフォルト値 |
| --- | --- | --- |
| `ADB` | ADB で接続できる任意のエミュレータまたは実機 | 唯一のオンラインのデバイス |
| `MuMuPro` | macOS の MuMu Player Pro | `127.0.0.1:16384` |
| `Androws` | Windows の Tencent Androws | `127.0.0.1:5555` |
| `Waydroid` | Linux の Waydroid | 自動で取得。設定不可 |
| `PlayCover` | macOS の PlayCover で動作する iOS クライアント | `127.0.0.1:1717` |

#### エミュレータと実機

```toml
version = 2

[device]
type = "ADB"
address = "127.0.0.1:5555"
adb_path = "/path/to/adb"
```

ポートはエミュレータによって異なります。[エミュレータのポート][emulator-ports]を参照してください。`emulator-5554` のように、`adb devices` で表示されるシリアル番号も使用できます。オンラインのデバイスが 1 つだけの場合、`address` は省略できます。`adb_path` を設定しない場合は、環境変数 `PATH` にある `adb` を使用します。ほとんどのエミュレータにも `adb` が付属しています。

`MuMuPro` と `Androws` はエミュレータ付属の `adb` を使用するため、通常はほかのフィールドを設定する必要はありません：

```toml
version = 2

[device]
type = "MuMuPro"
```

`PlayCover` 以外の種類はすべて ADB で接続し、次のフィールドを使用できます：

| フィールド | デフォルト値 | 説明 |
| --- | --- | --- |
| `address` | 上の表を参照 | デバイスのアドレスまたはシリアル番号。`Waydroid` では使用できない |
| `adb_path` | `adb`、またはエミュレータ付属の `adb` | `adb` 実行ファイルのパス |
| `touch_mode` | `MaaTouch` | [タッチモード][touch-modes]。`MaaTouch`、`MiniTouch`、`ADB`、`MaaFwAdb` のいずれか |
| `adb_lite` | `false` | `adb` の代わりに MaaCore 内蔵の ADB クライアントを使用する |
| `config` | デバイスの種類とシステムによる | MaaCore の接続設定。通常は設定不要。MaaCore のリソースにある `config.json` の `configName` を指定する |

#### PlayCover

先に [PlayCover のドキュメント][playcover-doc]に従ってゲームをインストールし、MaaTools を有効にしてください。ポートはゲームのウィンドウのタイトルバーに表示されます。

```toml
version = 2

[device]
type = "PlayCover"
address = "127.0.0.1:1717" # デフォルト値
screencap_mode = "Default" # スクリーンショットの方法。"Default"、"BGR"、"SCK" のいずれか
```

`SCK` は macOS の ScreenCaptureKit を使用します。`maa startup` と、[ゲームを起動する](tasks.md#ゲームの起動と終了)カスタムタスクは、ゲームを自動で開きます。その他のタスクでは、ゲームを先に開いておく必要があります。

#### Waydroid

先に [Waydroid のドキュメント][waydroid-doc]に従ってインストールし、解像度を設定してください。

```toml
version = 2

[device]
type = "Waydroid"
lifecycle = "auto"
```

`maa startup` と、[ゲームを起動する](tasks.md#ゲームの起動と終了)カスタムタスクは、Waydroid を自動で起動できます。その他のタスクでは、Waydroid を先に起動しておく必要があります。`lifecycle` で起動と停止の方法を指定します：

| `lifecycle` | Waydroid が動作していない場合 | タスクファイルがゲームを終了する場合 |
| --- | --- | --- |
| `auto`（デフォルト） | 起動する | 今回の実行で起動した場合は Waydroid を停止し、それ以外はゲームだけを終了する |
| `keep` | 起動する | ゲームだけを終了する |
| `manual` | エラーになる | ゲームだけを終了する |

`maa device start` と `maa device stop` で、`lifecycle` に関係なく Waydroid を手動で起動、停止できます。Waydroid を停止すると、ゲームも終了します。

### クライアント

`client_type` でゲームクライアントを指定します。デフォルトは中国版（公式）です：

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "ADB"
```

| `client_type` | クライアント | タイムゾーン | アカウントの切り替え | レポート |
| --- | --- | --- | --- | --- |
| `Official` | 中国版（公式） | UTC+8 | 対応 | 対応 |
| `Bilibili` | 中国版（Bilibili） | UTC+8 | 対応 | 対応 |
| `txwy` | 繁体字版 | UTC+8 | 対応 | 非対応 |
| `YoStarEN` | グローバル版 | UTC-7 | 非対応 | 対応 |
| `YoStarJP` | 日本版 | UTC+9 | 非対応 | 対応 |
| `YoStarKR` | 韓国版 | UTC+9 | 対応 | 対応 |

### アカウント

`account` で、ゲームの起動時にログインするアカウントを指定します。設定しない場合は、ゲームで現在ログインしているアカウントを使用します：

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

切り替えられるのは、そのデバイスでログインしたことのあるアカウントだけです。`account` には、電話番号の下 4 桁など、アカウント名の一部を指定します。複数のアカウントに一致する値は使用できません。数字だけの場合も引用符が必要です。

複数のアカウントに順番にログインするには、タスクファイルで [`sessions`](tasks.md#複数のアカウント) を使用してください。

### レポート

作戦のドロップと公開求人の結果を[ペンギン急便データ統計処理部門](https://penguin-stats.io)と [Yituliu（一図流）](https://ark.yituliu.cn)に送信します。デフォルトでは送信しません：

```toml
version = 2

[device]
type = "MuMuPro"

[report.penguin]
enable = true
id = "12345678" # ユーザー ID。省略すると匿名で送信する

[report.yituliu]
enable = true
```

### その他のオプション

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

| フィールド | デフォルト値 | 説明 |
| --- | --- | --- |
| `behavior.auto_reconnect` | `"once"` | ゲームが切断された後に、再ログインしてタスクを続けるかどうか。`"never"`（しない）、`"once"`（アカウントごとに 1 回まで）、`"always"`（常に）のいずれか |
| `behavior.deployment_with_pause` | `false` | 作業による自動戦闘、保全駐在、統合戦略で、オペレーターの配置中にゲームを一時停止するかどうか |
| `advanced.inference_engine` | `"cpu"` | 文字認識に使うデバイス。`"cpu"`、または `"webgpu:0"` のような GPU。数字は GPU の番号。Windows では `"0"` のように番号だけを指定することもでき、その場合は DirectML を使用する |
| `advanced.user_resource` | `false` | [カスタムリソース](#カスタムリソース)を読み込むかどうか |

切断後に再ログインできるのは、今回の実行でゲームにログインした場合だけです。そのため、`maa startup` 以外の定義済みタスクと、`start_game: false` のカスタムタスクは再ログインしません。

### カスタムリソース

`$MAA_CONFIG_DIR/resource` にあるファイルは、MaaCore 付属の同名のリソースを上書きします。認識やクリックの動作を変更するために使用します。有効にするには、`advanced.user_resource` を `true` に設定するか、コマンドラインオプション `--user-resource` を使用します。

[emulator-ports]: https://maa.plus/docs/ja-jp/manual/connection.html#ポート番号の取得
[touch-modes]: https://maa.plus/docs/ja-jp/manual/connection.html#タッチモード
[playcover-doc]: https://maa.plus/docs/ja-jp/manual/device/macos.html#✅-playcover-ネイティブに動作、最も流暢である-🚀
[waydroid-doc]: https://maa.plus/docs/ja-jp/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[schema-dir]: ../../schemas/
[profile-schema]: ../../schemas/v2/profile.schema.json
[task-schema]: ../../schemas/v2/task.schema.json
[cli-schema]: ../../schemas/cli.schema.json
