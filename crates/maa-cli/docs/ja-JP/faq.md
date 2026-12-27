# よくある質問

## デバイスに接続できない

1. エミュレータとゲームが起動していることを確認します。`maa startup` 以外の定義済みタスクはゲームを起動しません。
2. ADB で接続する場合は、`adb devices` を実行し、デバイスが表示されて状態が `device` であることを確認します。表示されない場合は、先に `adb connect <アドレス>` を実行します。[エミュレータのポート][emulator-ports]が profile の `address` と異なる場合があります。エミュレータを複数起動している場合は、それぞれのポートも異なります。
3. PlayCover を使用する場合は、MaaTools が有効で、`address` のポートがゲームのウィンドウのタイトルバーに表示されるものと同じであることを確認します。ゲームのウィンドウが画面に収まらない場合、PlayTools が画像を取得できないことがあります。macOS の解像度を上げるか、PlayCover でゲームの解像度を下げてください。
4. 解像度を 16:9 で 1280x720 以上に設定します。ログに `UnsupportedResolution` がある場合、その解像度には対応していません。
5. `-vv` を付けてもう一度実行するか、[MaaCore のログ](usage.md#maacore-のログ)を確認します。

## There is no profile `default`

profile がまだ作成されていません。`maa init` を実行し、ゲームクライアントとデバイスの種類を選択してください。別の名前の profile がある場合は、`-p <名前>` で選択します。

## uses config v1, but config v2 is required

profile が古い v1 形式です。`maa fight` などの定義済みタスクは v2 のみに対応しています。[v1 の設定の移行](migration.md#v1-の設定の移行)を参照してください。

## has no effect any more, please remove it

0.8 は `overlays/` のファイルを読み込みません。理性剤の数などの制限が気付かないうちに無効になるのを防ぐため、対応する定義済みタスクはエラーになります。必要なパラメータをコマンドラインまたは[カスタムタスク](tasks.md)に記述し、このファイルを削除してください。

## the activities of the game are unknown

条件 `on_side_story` にはイベント情報が必要です。`maa hot-update` でダウンロードしてください。通常はタスクの実行時に自動で更新されますが、`--dry-run` では更新されません。

## タスクの進捗が表示されない

デフォルトでは警告とエラーのみを出力します。`-v` を付けると進捗を出力します。[ログ](usage.md#ログ)を参照してください。

## タスクが失敗する

`Stuck at …` は MaaCore が待っていたステップを示します。実行結果の末尾にあるディレクトリで失敗時のスクリーンショットを確認してください。認識やクリックの詳細は [MaaCore のログ](usage.md#maacore-のログ) `asst.log` に記録されます。

## MaaCore やリソースのダウンロードに失敗する

[ダウンロードが遅い場合](cli-config.md#ダウンロードが遅い場合)を参照してください。

## macOS で `~/.config/maa` を設定ディレクトリとして使用する

macOS では、デフォルトで `~/Library/Application Support/com.loong.maa/config` を使用します。環境変数 `XDG_CONFIG_HOME` を設定すると、その中のディレクトリ `maa` を使用します：

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

シンボリックリンクを作成する方法もあり、この場合は環境変数を設定する必要はありません。デフォルトの設定ディレクトリがすでに存在する場合は、先に `~/.config/maa` に移動してください：

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## 問題の報告方法

[GitHub][issues] に issue を作成し、`maa version` の出力、使用した設定ファイル、`-vv` を付けて実行したときのログ、[MaaCore のログ](usage.md#maacore-のログ)を添付してください。

送信する前に、個人情報を削除してください。設定ファイルには、アカウント、レポート用の ID、MirrorChyan の CDK が含まれている場合があります。MaaCore のログにも、アカウントとレポート用の ID が記録されます。

認識の誤りや、ゲームの更新後にタスクが進まなくなる問題は、通常 MaaCore に原因があります。[MAA のリポジトリ][maa-issues]に報告してください。

[emulator-ports]: https://maa.plus/docs/ja-jp/manual/connection.html#ポート番号の取得
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
