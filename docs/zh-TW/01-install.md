# 安裝

先安裝指令列工具 maa-cli，再[安裝 MaaCore](#安裝-maacore) 和資源。MaaCore 負責執行任務。

## 安裝 maa-cli

### 安裝指令稿

推薦使用安裝指令稿。指令稿會根據系統和處理器架構下載最新穩定版。

#### Linux 和 macOS

Linux 使用者先執行 `ldd --version` 檢查 glibc 版本。預先編譯的套件要求 glibc 2.39 或更高版本（如 Ubuntu 24.04）。版本較低時，請用 [Homebrew](#套件管理員) 安裝或[從原始碼編譯](#從原始碼編譯)。

在終端機執行：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

預設安裝目錄為 `~/.local/bin`。如果該目錄不在 `PATH` 中，按指令稿輸出的提示執行指令，將其加入 `PATH`。

#### Windows

在 PowerShell 中執行：

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

指令稿會將 maa-cli 安裝到 `%LOCALAPPDATA%\Programs\maa-cli`，並將該目錄加入 `PATH`。安裝後重新開啟終端機。

#### 驗證安裝

執行以下指令查看 maa-cli 版本：

```bash
maa --version
```

<details>
<summary>指定安裝目錄或安裝預發行版</summary>

在 Linux 和 macOS 上，用 `--dir` 指定安裝目錄。例如，安裝到 `~/bin`：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash -s -- --dir ~/bin
```

在 Windows 上，下載 `install.ps1` 後，用 `-InstallDir` 指定安裝目錄：

```powershell
.\install.ps1 -InstallDir "C:\Tools"
```

如需試用預發行版，請先查看對應版本的[發行說明](https://github.com/MaaAssistantArknights/maa-cli/releases)。在上述指令末尾加上 `--channel beta`（Linux、macOS）或 `-Channel beta`（Windows）即可選擇 Beta 通道。安裝 Nightly 版時，請將 `beta` 換成 `nightly`。舊腳本使用的通道名稱 `alpha` 仍然可用。

</details>

<details>
<summary>預先編譯版本支援的平台</summary>

| 平台 | Target | 等級 |
| --- | --- | --- |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64 | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1：每次程式碼變更都執行完整測試，包括需要 MaaCore 的測試。
- Tier 2：每次程式碼變更都執行測試，但跳過需要 MaaCore 的測試。
- Tier 3：僅在發佈時編譯，不執行測試。

</details>

### 套件管理員

套件管理員提供的版本可能晚於 GitHub Releases 發布。透過套件管理員安裝的 maa-cli 請用原套件管理員更新。MaaCore 的安裝與更新方式見[安裝 MaaCore](#安裝-maacore)。

#### Homebrew

在 macOS 和 Linux 上，可透過 [MAA 的 Homebrew tap][homebrew] 安裝穩定版：

```bash
brew install MaaAssistantArknights/tap/maa-cli
```

執行 `brew upgrade maa-cli` 更新。穩定版 `maa-cli` 和預發行版 `maa-cli-beta` 不能同時安裝。

#### WinGet

在 Windows 上，可透過 [WinGet][winget] 安裝：

```powershell
winget install maa-cli
```

安裝後的指令名稱為 `maa-cli`。請將後續指令中的 `maa` 換成 `maa-cli`，例如 `maa-cli version`。

使用 `winget upgrade maa-cli` 更新，使用 `winget uninstall maa-cli` 解除安裝。

#### Arch Linux (AUR)

在 Arch Linux 上，可從 [AUR][aur] 安裝 maa-cli。以 `yay` 為例：

```bash
yay -S maa-cli
```

可以用 `maa install` 安裝官方預先編譯的 MaaCore，也可以安裝 AUR 中的 [maa-assistant-arknights][aur-core]。若選擇官方預先編譯版，`yay -Syu` 會更新 maa-cli，MaaCore 則用 `maa update` 更新。

#### Nix

在 Linux 和 macOS 上，[nixpkgs 中的 maa-cli][nix] 已包含 MaaCore 和資源。啟用 `nix-command` 和 `flakes` 後，可將 maa-cli 安裝至目前使用者的 Nix profile：

```bash
nix profile install nixpkgs#maa-cli
```

使用 `nix profile upgrade maa-cli` 一併更新 maa-cli 和 MaaCore。

若只想暫時執行，可用 `nix run nixpkgs#maa-cli -- version` 查看版本。後續指令中的 `maa` 請換成 `nix run nixpkgs#maa-cli --`。

### 從原始碼編譯

安裝 [Rust](https://www.rust-lang.org/tools/install)、C 編譯器和連結器後，執行以下指令編譯並安裝穩定版：

```bash
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
```

要安裝最新開發版，移除 `--tag stable`。

<details>
<summary>編譯功能</summary>

以下功能預設啟用。用 `--no-default-features` 停用全部預設功能，再用 `--features` 啟用所需功能：

- `cli_installer`：提供更新 maa-cli 自身的 `maa self update` 指令
- `core_installer`：提供安裝和更新 MaaCore 的 `maa install` 和 `maa update` 指令

</details>

## 安裝 MaaCore

**Windows** 需要 Visual C++ 執行階段程式庫。如未安裝，以系統管理員身分開啟 PowerShell 並執行以下指令。ARM64 裝置請將 `x64` 改為 `arm64`：

```powershell
winget install --id Microsoft.VCRedist.2015+.x64 -e
```

安裝或更新 MaaCore 時，請依下表選擇對應的指令。

| MaaCore 來源 | 安裝 | 更新 |
| --- | --- | --- |
| 官方預先編譯版 | `maa install` | `maa update` |
| 官方預先編譯版（WinGet 使用者） | `maa-cli install` | `maa-cli update` |
| AUR | `yay -S maa-assistant-arknights` | 隨系統更新 (`yay -Syu`) |
| Nix | 隨 maa-cli 安裝 | `nix profile upgrade maa-cli` |

執行 `maa install` 時也會執行與 [`maa hot-update`](08-update.md) 相同的更新。安裝後執行 `maa version`，應同時看到 maa-cli 和 MaaCore 的版本。下載速度慢或下載失敗時，參見[下載較慢](08-update.md#下載較慢)。

## 下一步

[建立 profile](02-quickstart.md#建立-profile)，設定裝置和遊戲伺服器。

[homebrew]: https://github.com/MaaAssistantArknights/homebrew-tap/
[winget]: https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/
[aur]: https://aur.archlinux.org/packages/maa-cli/
[aur-core]: https://aur.archlinux.org/packages/maa-assistant-arknights/
[nix]: https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix
