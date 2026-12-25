# 紹介

maa-cli は [MAA][maa-home] のコマンドラインツールです。MaaCore を使って、アークナイツの日課を自動で実行します。グラフィカルな画面は不要で、Linux、macOS、Windows で動作し、スクリプトや定期実行からも利用できます。

## 機能

- **定義済みタスク**：1 つのコマンドで 1 つのタスクを実行します。例えば `maa fight 1-7` でステージを周回し、`maa copilot prts://12345` で作業どおりに自動戦闘を行います。
- **カスタムタスク**：日課を 1 つのファイルにまとめ、`maa run daily` で順番に実行します。曜日、時刻、イベントに応じて実行するタスクを決めたり、ステージなどのパラメータを実行時に入力したり、複数のアカウントに順番にログインしたりできます。
- **さまざまなデバイス**：Android エミュレータと実機、macOS の PlayCover、Linux の Waydroid に対応しています。ゲームの自動起動や、切断後の再ログインもできます。
- **インストールと更新**：MaaCore とそのリソース、maa-cli 自身をインストール、更新します。

## クイックプレビュー

```bash
maa install                # MaaCore とリソースをインストール
maa init                   # ゲームクライアントと接続方法を選択
maa startup                # ゲームを起動してログイン
maa fight 1-7 --times 1    # 1-7 を 1 回周回
```

## ドキュメント

- [インストール](install.md)：maa-cli と MaaCore のインストール、最初のタスクの実行
- [使い方](usage.md)：タスクの実行、結果とログの確認、更新
- [設定](config.md)：設定ディレクトリと profile（クライアント、デバイス、レポート）
- [カスタムタスク](tasks.md)：タスクファイルの書き方（条件、入力、複数のアカウント）
- [CLI の設定](cli-config.md)：更新チャンネル、ダウンロード元、リソースの更新方法
- [0.7 からのアップグレード](migration.md)：互換性のない変更、v1 の設定と WPF GUI のタスクの移行
- [よくある質問](faq.md)

[maa-home]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/
