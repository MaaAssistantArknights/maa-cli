# 端末

ゲーム画面は横縦比 16:9（横長）、解像度 1280 × 720 以上に設定してください。

次の表で種類を確認し、`maa init <端末の種類>` でプロファイルを作成します。Windows の MuMu Player なら `maa init MuMu` です。作成済みなら `[device]` の `type` が端末の種類と一致するか確認します。

| 種類 | 端末 |
| --- | --- |
| [`MuMu`](#mumu-player) | Windows 版 MuMu Player |
| [`LDPlayer`](#ldplayer) | Windows 版 LDPlayer |
| [`Androws`](#mumuplayer-pro-と騰訊応用宝) | Windows 版 騰訊応用宝 |
| [`MuMuPro`](#mumuplayer-pro-と騰訊応用宝) | macOS 版 MuMuPlayer Pro |
| [`Win32`](#win32) | Windows ネイティブクライアント |
| [`PlayCover`](#playcover) | macOS の PlayCover で動かす iOS 版 |
| [`Waydroid`](#waydroid) | Linux の Waydroid |
| [`AVD`](#android-emulator) | Android Emulator（ModAVD を含む） |
| [`Generic`](#実機とその他の-android-エミュレーター) | ADB で接続する実機やその他のエミュレーター |

専用の種類があればそちらを選びます。端末を自動検出でき、種類によっては自動起動やスクリーンショットの高速化にも対応します。`Generic` が必要なのは実機と表にない Android エミュレーターだけです。

以下に端末別の設定例を示します。共通設定は「[接続先アドレス](#接続先アドレス)」「[エミュレーターの起動と停止](#エミュレーターの起動と停止)」「[スクリーンショットとタッチ操作](#スクリーンショットとタッチ操作)」を参照してください。

## MuMu Player

設定でローカル ADB デバッグを有効にします。複数起動する場合はマルチインスタンスマネージャーで番号を確認し、`index`（既定値 `0`）に指定します。

```toml
version = 2

[device]
type = "MuMu"
index = 0
```

検出できない場合は `[device]` にインストール先を指定します（例：`path = 'C:\Program Files\Netease\MuMu'`）。

既定の `MuMu` コントローラーでは、`[device.controller]` に `touch_mode = "MuMu"` を設定するとエミュレーター独自のタッチ機能を使えます。

## LDPlayer

設定でローカル ADB デバッグを有効にします。マルチプレイヤーに表示されるインスタンス番号を `index`（既定値 `0`）に指定します。

```toml
version = 2

[device]
type = "LDPlayer"
index = 0
```

検出できない場合は `[device]` の `path` に `ldconsole.exe` のあるインストールディレクトリを指定します。

LDPlayer 9 と 14 で番号が同じインスタンスはポートが重なるため同時起動できません。

タッチモードは既定の `MiniTouch` を推奨します。`MaaTouch` ではスワイプが遅くなることがあります。

## MuMuPlayer Pro と騰訊応用宝

タスク実行前に手動で起動します。複数起動する場合はポートが異なるため、`address` に対象インスタンスのアドレスを指定します。

macOS の MuMuPlayer Pro の既定値は次のとおりです。

```toml
version = 2

[device]
type = "MuMuPro"
address = "127.0.0.1:16384"
```

Windows の騰訊応用宝では `type = "Androws"` を使います。例の `address` を削除して既定値 `127.0.0.1:5555` を使うか、実際のアドレスに変更してください。

通常は付属の `adb` を使います。騰訊応用宝ではまずインストール先で `adb.exe` を探し、なければ `PATH` 上の `adb` を使います。別のバージョンを使うには `[device]` の `adb_path` にパスを指定します。

## Win32

`maa init Win32` で設定を作成します。既定では起動中の `Arknights.exe` に接続します。`window_name` でウィンドウタイトルの完全一致を指定できます。複数の候補があるとエラーになります。

```toml
version = 2

[device]
type = "Win32"
# path = 'C:\Program Files\Hypergryph Launcher\games\Arknights\Arknights.exe'
# window_name = "明日方舟"

[device.controller]
type = "Win32"
screencap_method = "FramePool"
mouse_method = "PostMessageWithWindowPos"
keyboard_method = "SendMessage"
```

`path` にゲーム実行ファイルの絶対パスを指定すると、`maa startup` やログインを伴うタスクでゲームを起動できます。`maa screencap` と `maa click` には起動中のゲームが必要です。終了には `maa closedown` を使います。`maa device start/stop` は使えません。権限の違いで入力や終了が拒否される場合があります。

## PlayCover

[PlayCover のガイド][playcover-doc]に従って iOS 版をインストールし、MaaTools を有効にします。ゲームウィンドウのタイトルバーでポートを確認し、`1717` でなければ例の値を書き換えてください。

```toml
version = 2

[device]
type = "PlayCover"
address = "127.0.0.1:1717"
```

`maa startup` とカスタムタスクではゲームが自動起動するため、事前に開く必要はありません。

<details>
<summary>スクリーンショットの取得方法</summary>

`[device.controller]` の `screencap_mode` で `"Default"`、`"BGR"`、`"SCK"` から選びます。`"SCK"` は macOS の ScreenCaptureKit を使います。

</details>

## Waydroid

[Waydroid のガイド][waydroid-doc]に従ってインストールと解像度設定を行います。別途 `adb` をインストールし、`adb` が `PATH` にない場合は `[device]` の `adb_path` にパスを指定します。

```toml
version = 2

[device]
type = "Waydroid"
```

maa-cli が Waydroid を自動起動し、接続先を取得します。

定期実行やバックグラウンドサービスの設定はグラフィカルデスクトップのターミナルで行います。「[実行環境](07-background.md#実行環境)」を参照してください。

## Android Emulator

`emulator -list-avds` で仮想端末名を確認します。自動起動するには例の `demo` を実際の名前に変更します。`avd_name` を省略すると起動済みの端末にしか接続できません。

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
window = true
```

自動起動時は既定でウィンドウが非表示です。初回ログイン時は例のように `window = true` を設定するか、手動で起動してください。

複数起動する場合はインスタンスごとに異なる `address` を `emulator-<ポート>` 形式で指定します（例：`emulator-5556`）。`avd_name` を指定した場合、ポート番号は偶数にしてください。

maa-cli は `ANDROID_HOME`、Android Studio の既定ディレクトリ、`PATH` の順に `adb` と `emulator` を探します。SDK が別の場所にあれば `sdk_path` に SDK ディレクトリを指定します。ModAVD ではルート直下の `sdk` ディレクトリを指定します。

### ModAVD コントローラー

Android Emulator では既定で `ModAVD` コントローラーを使い、[ModAVDExtras][modavd] で画面取得とタッチ操作を高速化します。MaaCore 6.23.0 以上が必要です。ModAVDExtras は自動ダウンロードされ、失敗すると ADB に切り替わります。

`GuestAngle` が有効な状態で `ModAVD` コントローラーを使うと、クラッシュしたり画面が真っ黒になったりすることがあります。その場合は [ADB に切り替えてください](#スクリーンショットとタッチ操作)。

<details>
<summary>自動ダウンロード対応環境</summary>

- macOS Apple Silicon
- Windows x86-64
- Linux x86-64（glibc 2.34 以上）

ほかの環境では SDK ディレクトリと同じ階層にある `extras` ディレクトリに手動でライブラリを配置できます。

</details>

<details>
<summary>GPU 設定</summary>

`[device]` の `gpu` はエミュレーターの `-gpu` 引数に対応し、仮想端末の描画設定を上書きします。既定値は `host`（GPU 描画）です。GPU やドライバーが対応していない場合は `software` に変更できます。

Linux で `DISPLAY` が未設定の場合、`gpu` の既定値は `auto` です。ソフトウェア描画に切り替わり CPU 使用率が上がることがあります。Xvfb と Mesa ドライバーを導入し、次のコマンドで GPU 描画を試してください。

```bash
GALLIUM_DRIVER=zink xvfb-run -a maa startup
```

</details>

## 実機とその他の Android エミュレーター

`adb` をインストールし、端末の ADB デバッグを有効にして実機を接続するかエミュレーターを起動します。`adb devices` で対象の状態が `device` になっていることを確認します。

```toml
version = 2

[device]
type = "Generic"
```

オンラインの端末が 1 台ならアドレスは不要です。複数ある場合は [`address`](#接続先アドレス) で対象を指定します。

エミュレーター付属の `adb` も使えます。`adb` が `PATH` にない場合は `[device]` の `adb_path` にパスを指定します。

## 接続先アドレス

`MuMu`、`LDPlayer`、`Waydroid` は自動取得のため `address` を設定できません。ほかの種類で `address` を省略した場合の既定値は次のとおりです。

| 種類 | 既定の接続先 |
| --- | --- |
| `Generic` | オンラインの ADB 端末 1 台のみ |
| `AVD` | `avd_name` 指定時は `emulator-5554`、それ以外はオンラインの ADB 端末 1 台のみ |
| `MuMuPro` | `127.0.0.1:16384` |
| `Androws` | `127.0.0.1:5555` |
| `PlayCover` | `127.0.0.1:1717` |

複数台がオンラインの場合や既定値と異なる場合は、`[device]` の `address` に ADB シリアル番号かネットワークアドレスを指定します。

```toml
[device]
type = "Generic"
address = "127.0.0.1:5555"
```

接続中の端末のシリアル番号は `adb devices` で確認できます。主なエミュレーターのポートは [MAA の接続ガイド][emulator-ports]を参照してください。

maa-cli はアドレスで端末を区別します。複数のタスクが同じ端末を同時に操作しないよう、アドレスが複数あっても全プロファイルで統一してください。例えば実機で USB とネットワークの両方のデバッグを使える場合も片方に統一します。

## エミュレーターの起動と停止

次の環境では自動起動・停止に対応しています。

- Windows の MuMu Player と LDPlayer
- Linux の Waydroid
- `avd_name` を指定した Android Emulator

既定では `maa startup` と[カスタムタスク](06-tasks.md#ゲームの起動と終了)はゲームの起動前にエミュレーターを起動します。`[device]` の `lifecycle` で動作を変更できます。

| `lifecycle` | ゲーム起動時に未起動の場合 | タスク完了後にゲームを閉じた場合 |
| --- | --- | --- |
| `"auto"`（既定） | 起動 | 今回起動した場合のみ停止 |
| `"keep"` | 起動 | 起動したまま |
| `"manual"` | エラー | 起動したまま |

`maa closedown` はゲームだけを閉じます。以前の `maa startup` で起動したエミュレーターも停止しません。

手動で起動・停止する次のコマンドは `lifecycle` の制限を受けません。

```bash
maa device start
maa device stop
```

## スクリーンショットとタッチ操作

`maa init` が端末に合わせて取得方法と操作方法を選ぶため、通常 `[device.controller]` の変更は不要です。

`MuMu`、`LDPlayer`、`AVD` は既定で専用コントローラーを使い、ADB より高速に画面を取得します。画面取得や操作に問題がある場合は ADB に切り替えられます。

```toml
[device.controller]
type = "ADB"
touch_mode = "MaaTouch"
```

`touch_mode` は [`MaaTouch`、`MiniTouch`、`ADB`][touch-modes] から選べます。既定値は LDPlayer が `MiniTouch`、それ以外は `MaaTouch` です。

<details>
<summary>その他の ADB 設定</summary>

- `adb_lite`：既定値は `false`。`true` にすると MaaCore 内蔵の ADB クライアントが優先されます。端末検索などには外部の `adb` が必要です。
- `config`：MaaCore の接続設定。リソース `config.json` の `configName` に対応します。既定では端末と OS に応じて選択されます。`Generic`、`MuMuPro`、`Androws`、`Waydroid` のみ対応しています。

</details>

[emulator-ports]: https://docs.maa.plus/ja-jp/manual/connection.html#エミュレータ関連ドキュメントおよび参考ポート
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://docs.maa.plus/ja-jp/manual/connection.html#タッチモード
[playcover-doc]: https://docs.maa.plus/ja-jp/manual/device/macos.html#✅-playcover-ネイティブに動作、最も流暢である-🚀
[waydroid-doc]: https://docs.maa.plus/ja-jp/manual/device/linux.html#✅-waydroid
