# 安裝

先安裝指令列工具 maa-cli，再[安裝 MaaCore](#安裝-maacore) 和遊戲資源。MaaCore 負責執行任務。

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

如需試用預發行版，請先查看對應版本的[發行說明](https://github.com/MaaAssistantArknights/maa-cli/releases)。在上述指令末尾加上 `--channel beta`（Linux、macOS）或 `-Channel beta`（Windows）即可選擇 Beta 通道。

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

套件管理員提供的版本可能晚於 GitHub Releases 發佈。

| 套件管理員 | 系統 | 指令 |
| --- | --- | --- |
| [Homebrew][homebrew] | macOS 和 Linux | `brew install MaaAssistantArknights/tap/maa-cli` |
| [winget][winget] | Windows | `winget install maa-cli` |
| [AUR][aur] | Arch Linux | `yay -S maa-cli` |
| [Nix][nix] | Linux 和 macOS | `nix run nixpkgs#maa-cli -- --help` |

- Homebrew：預發行版 `maa-cli-beta` 和穩定版不能同時安裝。
- winget：將文件中的 `maa` 替換為 `maa-cli`，例如 `maa-cli install`。
- Nix：`nix run` 只臨時執行程式，不會安裝。將文件中的 `maa` 替換為 `nix run nixpkgs#maa-cli --`。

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

透過 AUR 或 Nix 使用 maa-cli 時，無需執行 `maa install`：

- **Arch Linux（AUR）**：執行 `yay -S maa-assistant-arknights` 安裝 MaaCore。
- **Nix**：maa-cli 套件已包含 MaaCore。

其他安裝方式請按以下步驟操作。

**Windows** 需要 Visual C++ 執行階段程式庫。如未安裝，以系統管理員身分開啟 PowerShell 並執行以下指令。ARM64 裝置請將 `x64` 改為 `arm64`：

```powershell
winget install --id Microsoft.VCRedist.2015+.x64 -e
```

執行以下指令安裝 MaaCore 和資源：

```bash
maa install
```

下載速度慢或下載失敗時，參見[下載較慢](08-update.md#下載較慢)。

## 下一步

[建立 profile](02-quickstart.md#建立-profile)，設定裝置和遊戲伺服器。

[homebrew]: https://github.com/MaaAssistantArknights/homebrew-tap/
[winget]: https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/
[aur]: https://aur.archlinux.org/packages/maa-cli/
[nix]: https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix
