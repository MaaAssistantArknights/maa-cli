# クイックスタート

maa-cli でアークナイツを起動し、1-7 を周回してみましょう。先に [maa-cli と MaaCore をインストール](01-install.md)し、使用する端末にゲームをインストールして一度手動でログインしてください。

## プロファイルの作成

maa-cli では、端末やゲームクライアント、アカウントなどの設定をまとめたファイルを「プロファイル」（profile）と呼びます。

次の表から該当するコマンドを一つだけ実行します。`default` という名前のプロファイルが作成され、ファイルのパスが表示されます。クライアントの設定に使うので控えておいてください。

| 端末 | 作成コマンド | 接続前の準備 |
| --- | --- | --- |
| Windows · [MuMu Player](04-devices.md#mumu-player) | `maa init MuMu` | エミュレーターの設定でローカル ADB デバッグを有効にする |
| Windows · [LDPlayer](04-devices.md#ldplayer) | `maa init LDPlayer` | エミュレーターの設定でローカル ADB デバッグを有効にする |
| Windows · [騰訊応用宝](04-devices.md#mumuplayer-pro-と騰訊応用宝) | `maa init Androws` | 手動で起動する |
| macOS · [MuMuPlayer Pro](04-devices.md#mumuplayer-pro-と騰訊応用宝) | `maa init MuMuPro` | 手動で起動する |
| macOS · [PlayCover](04-devices.md#playcover) | `maa init PlayCover` | PlayCover で MaaTools を有効にする |
| Linux · [Waydroid](04-devices.md#waydroid) | `maa init Waydroid` | Waydroid を導入して解像度を設定し、別途 `adb` をインストールする |
| [Android Emulator または ModAVD](04-devices.md#android-emulator) | `maa init AVD` | プロファイルに仮想端末名 `avd_name` を設定するか、手動で起動する |
| [Android 実機とその他のエミュレーター](04-devices.md#実機とその他の-android-エミュレーター) | `maa init Generic` | `adb` を導入し、ADB デバッグを有効にして実機を接続するかエミュレーターを起動する |

### ゲームクライアントの選択

中国大陸公式版の場合はそのまま[ゲームの起動](#ゲームの起動)に進めます。

日本版を使う場合は、作成したプロファイルを開き、`[device]` より前にある `client_type` を次のように書き換えます。行頭に `#` があれば削除してください。

```toml
client_type = "YoStarJP"
```

各サーバーの値は[クライアント一覧](03-profile.md#クライアント)を参照してください。ほかの `#` で始まる行はコメントです。指定しない項目には既定値が使われます。

## ゲームの起動

```bash
maa startup
```

maa-cli が端末に接続し、ゲームを起動してログインします。Windows の MuMu と LDPlayer、Linux の Waydroid、`avd_name` を指定した Android Emulator は maa-cli から[自動起動](04-devices.md#エミュレーターの起動と停止)できます。

ホーム画面が表示されたらゲームを開いたままコマンドの終了を待ちます。接続に失敗した場合は「[端末に接続できない](10-faq.md#端末に接続できない)」を参照してください。

## タスクの実行

### 組み込みタスク

まずは自動指揮で 1-7 を一度クリアしてみましょう。自動指揮が未解放の場合は、解放済みのステージに置き換えてください。

```bash
maa fight 1-7 --times 1
```

`--times 1` は作戦回数の上限です。省略すると理性が足りなくなるまで周回します。ほかのコマンドは「[組み込みタスク](05-commands.md#組み込みタスク)」を参照してください。

### カスタムタスク

作戦後に任務報酬を自動で受け取るには、二つのタスクを一つのファイルにまとめます。まず設定ディレクトリの場所を確認します。

```bash
maa dir config
```

その下に `tasks/daily.yaml` を作成します。`tasks` ディレクトリがなければ先に作成してください。

```yaml
version: 2
tasks:
  - type: Fight
    params:
      times: 1
    inputs:
      stage: { id: stage, default: "1-7" }
  - type: Award
```

拡張子を除いたファイル名がタスク名になります。まず `daily` をプレビューします。ステージの入力を求められたら、Enter キーで既定値の `1-7` を選ぶか、別のステージ名を入力します。

```bash
maa run daily --dry-run
```

プレビューでは端末に接続せず、入力内容も保存しません。順序を確認したら次のいずれかで実行します。

- `maa run daily`：画面の指示に従ってステージを入力するか、Enter キーで既定値を使います。
- `maa run daily -S stage=1-7`：コマンドで[ステージを指定](06-tasks.md#事前回答)し、入力を省略します。

どちらもゲームを起動してログインし、作戦を一度実行して任務報酬を受け取った後、ゲームを終了します。

## 次のステップ

- [カスタムタスク](06-tasks.md)：日付やイベントに応じたステージ選択や複数アカウントへの順次ログイン（対応サーバーのみ）。
- [定期実行](07-background.md#定期実行)：毎日指定した時刻に `daily` を自動実行します。
- [更新](08-update.md)：ゲームの更新後、新ステージや新オペレーターの認識に必要なリソースをダウンロードします。
