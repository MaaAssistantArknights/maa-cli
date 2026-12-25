# インストール

## maa-cli のインストール

### macOS

[Homebrew tap](https://github.com/MaaAssistantArknights/homebrew-tap/) からインストールします：

```bash
brew install MaaAssistantArknights/tap/maa-cli      # 安定版
brew install MaaAssistantArknights/tap/maa-cli-beta # プレリリース版
```

### Linux

公式のビルド済みバイナリには **glibc 2.39 以降**が必要です。例えば Ubuntu 24.04 で利用できます。システムの glibc のバージョンは `ldd --version` で確認できます。それより古いシステムでは[ソースコードからビルド](#ソースコードからのビルド)してください。

- Arch Linux：[AUR パッケージ](https://aur.archlinux.org/packages/maa-cli/)をインストールします

  ```bash
  yay -S maa-cli
  ```

- Nix：[nixpkgs](https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix) のパッケージを使用します

  ```bash
  nix run nixpkgs#maa-cli
  ```

- その他のディストリビューション：macOS と同じコマンドで Homebrew を使用するか、[インストールスクリプト](#インストールスクリプト)を使用します

### Windows

[winget](https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/) でインストールします：

```powershell
winget install maa-cli
```

**winget でインストールした場合、コマンド名は `maa-cli` です。** ドキュメント中の `maa` を `maa-cli` に読み替えてください。例えば `maa-cli install` です。

更新は `winget update maa-cli`、アンインストールは `winget uninstall maa-cli` で行います。

### インストールスクリプト

Linux と macOS：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

Windows（PowerShell）：

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

### 対応プラットフォーム

次のプラットフォーム向けにビルド済みバイナリがあります：

| プラットフォーム | Target | レベル |
| --- | --- | --- |
| Linux x86_64（glibc ≥ 2.39） | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64（glibc ≥ 2.39） | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1：変更のたびに、MaaCore に依存するテストを含むすべてのテストを実行します
- Tier 2：変更のたびにテストを実行しますが、MaaCore に依存するテストは含みません
- Tier 3：リリース時にビルドするだけで、テストは行いません

### ソースコードからのビルド

先に [Rust](https://www.rust-lang.org/tools/install) をインストールします：

```bash
# 安定版
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
# 開発版
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --locked
```

次の feature はデフォルトで有効です。`--no-default-features` ですべて無効にし、必要なものを `--features` で有効にできます：

- `cli_installer`：`maa self update` コマンド
- `core_installer`：`maa install` と `maa update` コマンド
- `gix`：内蔵の Git 実装。`git` をインストールしなくてもリソースを更新できます

## MaaCore のインストール

maa-cli は MaaCore を使ってタスクを実行します。MaaCore は別途インストールが必要です。

Windows では、まず次のコマンドを管理者として実行し、MaaCore に必要な Visual C++ ランタイムをインストールします：

```powershell
winget install "Microsoft.VCRedist.2015+.x64" --override "/repair /passive /norestart" --uninstall-previous --accept-package-agreements --force
```

次に MaaCore とリソースをインストールします：

```bash
maa install
```

maa-cli をパッケージマネージャーでインストールした場合は、MaaCore も同じパッケージマネージャーでインストールできます。この場合、`maa install` は不要です：

- Homebrew：`brew install MaaAssistantArknights/tap/maa-core`
- Arch Linux：`yay -S maa-assistant-arknights`
- Nix：maa-cli のパッケージに MaaCore が含まれています

これらは各パッケージマネージャーが独自にビルドしたもので、`maa install` でダウンロードする公式版とは機能や性能が少し異なる場合があります。

ダウンロードが遅い、または失敗する場合は、[ダウンロードが遅い場合](cli-config.md#ダウンロードが遅い場合)を参照してください。

## 最初のタスクの実行

1. profile を作成します。質問に従って、ゲームクライアントと接続方法を選択します：

   ```bash
   maa init
   ```

   デバイスごとの設定方法は[デバイス](config.md#デバイス)を参照してください。

2. エミュレータを起動するか、デバイスを接続します。次に、ゲームを起動してログインします：

   ```bash
   maa startup -v
   ```

   `-v` はタスクの進捗を出力します。接続に失敗した場合は、[デバイスに接続できない](faq.md#デバイスに接続できない)を参照してください。

3. 1-7 を 1 回周回します：

   ```bash
   maa fight 1-7 --times 1 -v
   ```

続いて、ほかの[定義済みタスク](usage.md#定義済みタスク)を確認したり、自分の[カスタムタスク](tasks.md)を作成したりできます。

## コマンドの補完

パッケージマネージャーでインストールした場合、補完スクリプトは通常インストール済みです。それ以外の場合は、使用するシェルのスクリプトを生成します。`<shell>` には `bash`、`zsh`、`fish`、`powershell`、`elvish` のいずれかを指定します：

```bash
env MAA_COMPLETE=<shell> maa # 動的補完。カスタムタスクの名前も補完できる
maa complete <shell>         # 静的補完
```
