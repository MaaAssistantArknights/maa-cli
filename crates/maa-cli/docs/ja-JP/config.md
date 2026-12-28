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

`[device]` の `type` は必須で、操作するデバイスを指定します。`[device.controller]` は画面の取得方法と入力方法を指定します。既定の設定を使う場合はこのテーブル全体を省略できます。記述する場合は `type` が必須です。

| `device.type` | デバイス | 既定のコントローラ | ほかに選べるコントローラ |
| --- | --- | --- | --- |
| `Generic` | Android エミュレータ、実機、または専用の Wayland ディスプレイ | `ADB` | [`MaaFw`](#maafw) |
| `MuMuPro` | macOS の MuMu Player Pro | `ADB` | — |
| `Androws` | Windows の Tencent Androws | `ADB` | — |
| `MuMu` | MuMu (Windows) | `MuMu` | `ADB` |
| `LDPlayer` | LDPlayer (Windows) | `LDPlayer` | `ADB` |
| `AVD` | Android Emulator または ModAVD | `ModAVD` | `ADB` |
| `PlayCover` | macOS の PlayCover で動作する iOS クライアント | `PlayTools` | — |
| `Waydroid` | Linux の Waydroid | `ADB` | [`MaaFw`](#maafw) |

#### エミュレータと実機

アドレスまたはシリアル番号を指定して ADB デバイスに接続するには `Generic` を選びます。オンラインのデバイスが 1 台だけの場合は `[device.controller]` 全体を省略できます。

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "ADB"
address = "127.0.0.1:5555"
```

`MuMuPro` と `Androws` はエミュレータ付属の `adb` を探します。既定のアドレスはそれぞれ `127.0.0.1:16384` と `127.0.0.1:5555` です。この 2 つのプリセットと `Generic` の ADB 設定は `[device.controller]` に記述します。

| フィールド | デフォルト値 | 説明 |
| --- | --- | --- |
| `address` | 上記参照 | [エミュレータのアドレスとポート][emulator-ports]、または `emulator-5554` など `adb devices` に表示されるシリアル番号 |
| `adb_path` | `PATH` 上またはエミュレータ付属の `adb` | `adb` 実行ファイルのパス |
| `touch_mode` | `MaaTouch` | [タッチモード][touch-modes]。`MiniTouch` または `ADB` も選択可能 |
| `adb_lite` | `false` | 可能な場合は MaaCore 内蔵の ADB クライアントを使用 |
| `config` | デバイスとシステムに応じて自動選択 | MaaCore のリソースにある `config.json` の `configName`。通常は設定不要 |

#### MuMu / LDPlayer (Windows)

`maa init` は Windows レジストリからインストール先を検索します。Enter キーで検出結果を採用するか、別のパスを入力してください。

```toml
version = 2

[device]
type = "MuMu"
path = 'C:\Program Files\Netease\MuMu'
index = 0
lifecycle = "auto"
```

`path` はインストール先、`index` はインスタンス番号（既定値 0）です。LDPlayer では `type = "LDPlayer"` とし、`ldconsole.exe` のあるディレクトリを `path` に指定します。ローカル ADB デバッグを有効にしてください。

MuMu と LDPlayer では `address` を指定できません。MuMu の ADB アドレスは MuMuManager から取得します。LDPlayer では `emulator-` に `5554 + 2 × index` を付けます。たとえば、インスタンス 1 は `emulator-5556` です。LDPlayer 9 と 14 で同じ番号のインスタンスを同時に起動するとポートが競合するため、同時に起動しないでください。

既定ではエミュレータと同名のコントローラを使い、MaaCore がエミュレータの高速スクリーンショットと ADB を比較して速い方を選びます。高速スクリーンショットを無効にするには、`[device.controller]` で `type = "ADB"` を指定します。どちらの場合も起動と停止には [Waydroid](#waydroid) と同じ `lifecycle` の規則が適用されます。

どちらのコントローラでも設定できるオプションは `touch_mode` と `adb_lite` だけです。既定のタッチモードは LDPlayer では `MiniTouch`、MuMu では `MaaTouch` です。`MuMu` コントローラに限り、`touch_mode = "MuMu"` でネイティブのタッチ入力を使えます。ほかのタッチモードでも高速スクリーンショットは有効です。

#### Android Emulator

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
```

以下のフィールドは `[device]` に記述します。

| フィールド | デフォルト | 説明 |
| --- | --- | --- |
| `avd_name` | | 起動する仮想デバイス。名前は `emulator -list-avds` で確認できます。省略すると、すでに起動しているエミュレータに接続するだけになります |
| `address` | `avd_name` 指定時は `emulator-5554`、省略時は唯一のオンラインデバイス | `emulator-` に続けてコンソールのポート。`avd_name` を指定した場合は、このポートで起動します |
| `lifecycle` | `auto` | エミュレータを起動・停止するかどうか。値は [Waydroid](#waydroid) と同じです。`avd_name` が必要です |
| `window` | `false` | maa-cli が起動する場合に、エミュレータのウィンドウを表示するかどうか |
| `gpu` | `host` | maa-cli が起動する場合の描画方法。エミュレータの `-gpu` オプションに渡されます。`host` は GPU を使用します。GPU やドライバが対応していない場合は `software` を指定してください。`DISPLAY` のない Linux では、既定値は `auto` です。仮想デバイス自体の設定より優先されます |
| `sdk_path` | 自動検出 | Android SDK のディレクトリ。デフォルトでは `ANDROID_HOME`、Android Studio の既定のディレクトリ、`PATH` にある `adb` と `emulator` の順に使用します。ModAVD ではルートディレクトリの `sdk` を指定します |

`avd_name` を指定したエミュレータは、`maa device start` と `maa device stop` でも起動・停止できます。

`window` と `gpu` にも `avd_name` が必要です。エミュレータがすでに起動している場合、maa-cli はそれをそのまま使用します。ゲームへの初回ログインなどでウィンドウが必要な場合は、先に自分でエミュレータを起動してください。

デスクトップ環境のない Linux では、`auto` はソフトウェア描画になり、CPU 使用率が高くなります。GPU を使うには、`GALLIUM_DRIVER=zink xvfb-run -a` を通して maa を実行します。Xvfb と、GPU 用の Mesa ドライバが必要です。

既定の `ModAVD` コントローラで設定できるオプションは `adb_lite` だけです。タッチ入力は自動で処理されます。maa-cli はまず Android SDK の親ディレクトリにある `extras/` から、ModAVD に付属する [ModAVDExtras][modavd] を探します。MaaCore（v6.23.0 以降）はこのライブラリでエミュレータの画面を直接読み取り、コンソール経由でタッチ操作を行います。

Apple Silicon 搭載の Mac、Windows x86-64、Linux x86-64（glibc 2.34 以降）では、付属のライブラリが見つからない場合、maa-cli はデータディレクトリ（`maa dir data`）内の `modavd/v1.0.2/extras/` を使用します。初回使用時にライブラリをダウンロードして SHA-256 を検証します。ダウンロードまたは検証に失敗すると、警告を表示し、低速な ADB 経由のスクリーンショットに切り替え、次回の実行時に再試行します。他のプラットフォームや `--dry-run` ではダウンロードしません。

`GuestAngle` が有効な場合、このライブラリを使うとエミュレータがクラッシュしたり、スクリーンショットが真っ黒になったりすることがあります。次の設定を profile に追加すると、ライブラリの検索とダウンロードを省略して通常の ADB を使います。この場合、コントローラのオプションは `touch_mode` と `adb_lite` だけです。

```toml
[device.controller]
type = "ADB"
```

#### PlayCover

先に [PlayCover のドキュメント][playcover-doc]に従ってゲームをインストールし、MaaTools を有効にしてください。ポートはゲームのウィンドウのタイトルバーに表示されます。

```toml
version = 2

[device]
type = "PlayCover"

[device.controller]
type = "PlayTools"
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

Waydroid のアドレスは自動で取得するため、`address` は指定できません。`adb_path` が必要な場合は `[device]` に記述します。既定の `ADB` コントローラでは、`[device.controller]` に `config`、`touch_mode`、`adb_lite` を指定できます。

`maa startup` と、[ゲームを起動する](tasks.md#ゲームの起動と終了)カスタムタスクは、Waydroid を自動で起動できます。その他のタスクでは、Waydroid を先に起動しておく必要があります。`lifecycle` で起動と停止の方法を指定します：

| `lifecycle` | Waydroid が動作していない場合 | タスクファイルがゲームを終了する場合 |
| --- | --- | --- |
| `auto`（デフォルト） | 起動する | 今回の実行で起動した場合は Waydroid を停止し、それ以外はゲームだけを終了する |
| `keep` | 起動する | ゲームだけを終了する |
| `manual` | エラーになる | ゲームだけを終了する |

`maa device start` と `maa device stop` で、`lifecycle` に関係なく Waydroid を手動で起動、停止できます。Waydroid を停止すると、ゲームも終了します。

#### MaaFw

##### Linux

画面の取得と入力には既定で `Wlr` を使います。画面出力全体が対象になるため、ホストのデスクトップを誤操作するおそれがあります。**`Wlr` は隔離した専用のディスプレイでのみ使用してください。**

`Generic` では `WAYLAND_DISPLAY` を使用します。`wayland_display` で Wayland ソケットを明示的に指定することもできます。`target_is_pc` の既定値は `false` です。ゲームは手動で起動・終了し、[タスクファイル](tasks.md#ゲームの起動と終了)で `start_game` と `close_game` を両方とも `false` にしてください。

`Waydroid` では Waydroid セッションと同じソケットを使用する必要があります。`target_is_pc` は `false` 固定で、ゲームの起動と終了には引き続き `adb` を使います。

次の例では画面の取得に `PipeWire`、入力に `UInput` を使います。ソケット名、ノード ID、解像度は実際の値に置き換えてください。

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "MaaFw"
control_unit = "Linux"
wayland_display = "wayland-maa"

[device.controller.screencap]
type = "PipeWire"
node_id = 42

[device.controller.input]
type = "UInput"
width = 1280
height = 720
```

`PipeWire` の `node_id` と `UInput` の `width`、`height` には正の整数が必要です。`UInput` の `device_path` の既定値は `/dev/uinput` です。`Libei` を使う場合は `[device.controller.input]` の内容を `type = "Libei"` と `socket_path` に置き換え、入力用ソケットのパスを指定してください。

##### AndroidNative

`AndroidNative` を選べるのは `Generic` だけで、Android の実行環境が必要です。`library_path` と `screen_resolution` は必須です。`display_id` の既定値は `0`、`force_stop` の既定値は `false` です。

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "MaaFw"
control_unit = "AndroidNative"
library_path = "/path/to/library"
screen_resolution = { width = 1280, height = 720 }
```

### クライアント

`client_type` でゲームクライアントを指定します。デフォルトは中国版（公式）です：

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "Generic"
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
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/ja-jp/manual/connection.html#タッチモード
[playcover-doc]: https://maa.plus/docs/ja-jp/manual/device/macos.html#✅-playcover-ネイティブに動作、最も流暢である-🚀
[waydroid-doc]: https://maa.plus/docs/ja-jp/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[schema-dir]: ../../schemas/
[profile-schema]: ../../schemas/v2/profile.schema.json
[task-schema]: ../../schemas/v2/task.schema.json
[cli-schema]: ../../schemas/cli.schema.json
