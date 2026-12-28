# よくある質問

## 端末に接続できない

まず端末が接続され、ゲームが起動していることを確認します。`maa startup` 以外の組み込みタスクはエミュレーターやゲームを自動起動しません。`maa startup` でも接続できなければ、プロファイルの `[device]` の `type` が[実際の端末](04-devices.md)と一致しているか確認してください。

次にお使いの接続方法に該当する項目を確認します。

- **ADB**：`adb devices` で一覧に端末があり、状態が `device` になっているか確認します。ネットワーク接続で表示されない場合は先に `adb connect <アドレス>` を実行します。`address` を指定した場合は[エミュレーターのポート][emulator-ports]を確認します。複数起動時はインスタンスごとに異なります。
- **PlayCover**：PlayCover で MaaTools を有効にします。`address` のポートがゲームウィンドウのタイトルバーの表示と一致するか確認します。

ログに `UnsupportedResolution` が表示された場合は画面の横縦比を 16:9、解像度を 1280 × 720 以上にしてください。

それでも接続できなければ元のコマンドに `-vv` を付けて再実行し（例：`maa startup -vv`）、[MaaCore のログ](05-commands.md#maacore-のログ)を確認します。

## There is no profile `default`

プロファイルを指定しない場合、maa-cli は `default` という名前の設定を探します。初めて使う場合は[プロファイルを作成](02-quickstart.md#プロファイルの作成)してください。

別名で作成済みなら `-p` で指定します。`profiles/phone.toml` を使って起動する例です。

```bash
maa startup -p phone
```

## uses config v1, but config v2 is required

`maa fight` などの組み込みタスクには v2 プロファイルが必要です。バージョン番号のない設定ファイルは v1 として読み込まれます。

- 0.7 の設定は番号だけを変えず、[v2 に移行](09-migration.md#v1-設定の移行)してください。
- v2 形式で書いた場合は番号の記載漏れを確認します。TOML では最初のテーブル見出しより前に `version = 2` と書きます。

## has no effect any more, please remove it

0.8 は `overlays/` の組み込みタスク用パラメーターを読み込みません。理性回復剤の使用上限などが無効なまま実行されるのを防ぐため、該当する旧ファイルがあるとエラーで停止します。

必要な項目をコマンドラインか[カスタムタスク](06-tasks.md)に移してから、エラーに表示されたファイルを移動してください。

## the activities of the game are unknown

タスクが `on_side_story` でイベント開催の有無を判定しようとしていますが、ローカルに情報がありません。通常の実行時には自動でダウンロードされますが、`--dry-run` では取得しません。

先にイベント情報を更新してから再度プレビューしてください。

```bash
maa hot-update
```

## 進捗が表示されない

通常はターミナルに進捗が表示されます。起動時の設定に応じて出力先を確認してください。

| 起動時の設定 | 確認方法 |
| --- | --- |
| `-d` | バックグラウンド実行中です。`maa watch` で確認します。複数ある場合は `maa ps` で番号を調べ、`maa watch <番号>` を実行します。 |
| `--log-file` | 指定したログファイルを確認します。ファイル名を省略した場合は `maa dir log` で[ログディレクトリ](05-commands.md#ログ)を調べます。 |
| `-q` を指定、または `MAA_LOG` が `Warn` か `Error` | 進捗が除外されています。次回は `-q` を外すか `MAA_LOG` の設定を解除します。 |

## MaaCore やリソースをダウンロードできない

ログに GitHub に接続できないと表示された場合は、[プロキシを設定するか取得元を変更](08-update.md#ダウンロードが遅いとき)して元のコマンドを再実行してください。

## macOS で `~/.config/maa` を設定ディレクトリにする方法

macOS の既定の設定ディレクトリは `~/Library/Application Support/com.loong.maa/config` です。既存の設定があれば先に `~/.config/maa` に移し、以下のいずれかを選びます。

**maa-cli だけ変更する場合**は `MAA_CONFIG_DIR` を設定します。

```bash
export MAA_CONFIG_DIR="$HOME/.config/maa"
```

**XDG 準拠のプログラムで `~/.config` を共用する場合**は `XDG_CONFIG_HOME` を設定します。maa-cli はその下の `maa` ディレクトリを探します。

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

**環境変数を変更しない場合**は既定の場所から `~/.config/maa` へのシンボリックリンクを作成できます。まず `maa dir config` で現在のパスが既定値か確認します。ディレクトリが既にある場合はその中に同名のリンクを作らないよう、先に移動してください。

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## 問題の報告

- 画面の誤認識やゲーム更新後にタスクが進まなくなった場合は [MAA リポジトリ][maa-issues]に報告してください。
- コマンド、設定、インストール、更新の問題は [maa-cli リポジトリ][issues]に報告してください。

実行したコマンド、期待した結果、実際の結果を記載し、`maa version` の出力、該当するプロファイルとタスクファイル、`-vv` を付けたログを添付してください。ゲーム操作に関わる場合は [MaaCore のログ](05-commands.md#maacore-のログ)も添付します。

**公開前に設定とログからアカウント名、送信用 ID、MirrorChyan の CDK を削除してください。**

[emulator-ports]: https://docs.maa.plus/ja-jp/manual/connection.html#エミュレータ関連ドキュメントおよび参考ポート
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
