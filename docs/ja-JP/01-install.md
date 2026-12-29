# インストール

まずコマンドラインツールの maa-cli を、次に[タスクを実行する MaaCore とリソースをインストール](#maacore-のインストール)します。

## maa-cli のインストール

### インストールスクリプト

OS と CPU に合った最新の安定版をダウンロードするスクリプトがおすすめです。

#### Linux と macOS

Linux では `ldd --version` で glibc のバージョンを確認します。配布バイナリには glibc 2.39 以上（Ubuntu 24.04 など）が必要です。古い場合は [Homebrew](#パッケージマネージャー) を使うか、[ソースからビルド](#ソースからのビルド)してください。

ターミナルで実行します。

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

既定のインストール先は `~/.local/bin` です。`PATH` に含まれていない場合は、表示されたコマンドで `PATH` に追加してください。

#### Windows

PowerShell で実行します。

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

maa-cli が `%LOCALAPPDATA%\Programs\maa-cli` にインストールされ、このディレクトリが `PATH` に追加されます。ターミナルを開き直してください。

#### インストールの確認

次のコマンドで maa-cli のバージョンを確認します。

```bash
maa --version
```

<details>
<summary>インストール先の指定とプレリリース版の導入</summary>

Linux と macOS では `--dir` でインストール先を指定します。たとえば、`~/bin` にインストールするには次のコマンドを実行します。

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash -s -- --dir ~/bin
```

Windows では `install.ps1` をダウンロードし、`-InstallDir` でインストール先を指定します。

```powershell
.\install.ps1 -InstallDir "C:\Tools"
```

プレリリース版を試す場合は、先に該当バージョンの[リリースノート](https://github.com/MaaAssistantArknights/maa-cli/releases)を確認してください。上のコマンドの末尾に Linux と macOS では `--channel beta`、Windows では `-Channel beta` を追加します。Nightly 版をインストールするには、`beta` を `nightly` に置き換えてください。従来のチャンネル名 `alpha` も使用できます。

</details>

<details>
<summary>配布バイナリの対応環境</summary>

| 環境 | ターゲット | サポートレベル |
| --- | --- | --- |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64 | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1：コードの変更ごとに MaaCore に依存するものを含む全テストを実行します。
- Tier 2：コードの変更ごとに MaaCore に依存するものを除いてテストを実行します。
- Tier 3：リリース時にビルドのみ行い、テストは実行しません。

</details>

### パッケージマネージャー

パッケージの公開は GitHub Releases より遅れることがあります。maa-cli の更新にはインストール時と同じパッケージマネージャーを使います。MaaCore については「[MaaCore のインストール](#maacore-のインストール)」を参照してください。

#### Homebrew

macOS と Linux では [MAA の Homebrew tap][homebrew] から安定版をインストールできます。

```bash
brew install MaaAssistantArknights/tap/maa-cli
```

更新には `brew upgrade maa-cli` を使います。安定版の `maa-cli` とプレリリース版の `maa-cli-beta` は同時にインストールできません。

#### WinGet

Windows では [WinGet][winget] でインストールできます。

```powershell
winget install maa-cli
```

コマンド名は `maa-cli` です。以降のコマンドでは `maa` を `maa-cli` に読み替えてください。たとえば、バージョンの確認には `maa-cli version` を使います。

更新には `winget upgrade maa-cli`、アンインストールには `winget uninstall maa-cli` を使います。

#### Arch Linux (AUR)

Arch Linux では [AUR][aur] から maa-cli をインストールできます。ここでは `yay` を使います。

```bash
yay -S maa-cli
```

MaaCore は `maa install` で公式ビルドをダウンロードするか、AUR から [maa-assistant-arknights][aur-core] をインストールします。公式ビルドを選んだ場合、maa-cli は `yay -Syu` で、MaaCore は `maa update` で更新します。

#### Nix

Linux と macOS で使える [nixpkgs の maa-cli][nix] には MaaCore とリソースが含まれています。`nix-command` と `flakes` を有効にして、ユーザーの Nix プロファイルにインストールします。

```bash
nix profile install nixpkgs#maa-cli
```

`nix profile upgrade maa-cli` で maa-cli と MaaCore をまとめて更新できます。

インストールせずに試す場合は `nix run nixpkgs#maa-cli -- version` でバージョンを確認できます。以降のコマンドでは `maa` を `nix run nixpkgs#maa-cli --` に読み替えてください。

### ソースからのビルド

[Rust](https://rust-lang.org/ja/tools/install/)、C コンパイラ、リンカーを用意し、次のコマンドで安定版をビルドしてインストールします。

```bash
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
```

最新の開発版を使う場合は `--tag stable` を外します。

<details>
<summary>ビルド時のフィーチャー</summary>

以下は既定で有効です。`--no-default-features` ですべて無効にしてから `--features` で必要なものだけを有効にできます。

- `cli_installer`：maa-cli 本体を更新する `maa self update` コマンド
- `core_installer`：MaaCore をインストール・更新する `maa install` と `maa update` コマンド

</details>

## MaaCore のインストール

**Windows** では Visual C++ ランタイムが必要です。未導入の場合は管理者として PowerShell を開き、次のコマンドを実行します。ARM64 端末では `x64` を `arm64` に変更してください。

```powershell
winget install --id Microsoft.VCRedist.2015+.x64 -e
```

MaaCore の入手元に応じてインストールと更新のコマンドを選びます。

| MaaCore の入手元 | インストール | 更新 |
| --- | --- | --- |
| 公式ビルド | `maa install` | `maa update` |
| 公式ビルド（WinGet を使用する場合） | `maa-cli install` | `maa-cli update` |
| AUR | `yay -S maa-assistant-arknights` | システムの更新時 (`yay -Syu`) |
| Nix | maa-cli に同梱 | `nix profile upgrade maa-cli` |

`maa install` は [`maa hot-update`](08-update.md) と同じ更新も行います。インストール後、`maa version` で maa-cli と MaaCore の両方のバージョンを確認してください。ダウンロードが遅い場合や失敗する場合は「[ダウンロードが遅いとき](08-update.md#ダウンロードが遅いとき)」を参照してください。

## 次のステップ

[プロファイルを作成](02-quickstart.md#プロファイルの作成)し、端末とゲームのサーバーを設定します。

[homebrew]: https://github.com/MaaAssistantArknights/homebrew-tap/
[winget]: https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/
[aur]: https://aur.archlinux.org/packages/maa-cli/
[aur-core]: https://aur.archlinux.org/packages/maa-assistant-arknights/
[nix]: https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix
