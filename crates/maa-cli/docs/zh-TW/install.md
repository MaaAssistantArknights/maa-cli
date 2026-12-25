# 安裝

## 安裝 maa-cli

### macOS

使用 [Homebrew tap](https://github.com/MaaAssistantArknights/homebrew-tap/) 安裝：

```bash
brew install MaaAssistantArknights/tap/maa-cli      # 穩定版
brew install MaaAssistantArknights/tap/maa-cli-beta # 預發行版
```

### Linux

官方的預編譯版本需要 **glibc 2.39 或更高版本**，例如 Ubuntu 24.04。可以透過 `ldd --version` 查看系統的 glibc 版本。在更舊的系統上需要[從原始碼編譯](#從原始碼編譯)。

- Arch Linux：安裝 [AUR 套件](https://aur.archlinux.org/packages/maa-cli/)

  ```bash
  yay -S maa-cli
  ```

- Nix：使用 [nixpkgs](https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix) 中的套件

  ```bash
  nix run nixpkgs#maa-cli
  ```

- 其他發行版：使用 Homebrew，命令與 macOS 相同，或者使用[安裝腳本](#安裝腳本)

### Windows

使用 [winget](https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/) 安裝：

```powershell
winget install maa-cli
```

**透過 winget 安裝時，命令的名字是 `maa-cli`**，需要將文件中的 `maa` 替換為 `maa-cli`，例如 `maa-cli install`。

更新和解除安裝分別使用 `winget update maa-cli` 和 `winget uninstall maa-cli`。

### 安裝腳本

Linux 和 macOS：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

Windows（PowerShell）：

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

### 支援平台

預編譯版本支援以下平台：

| 平台 | Target | 等級 |
| --- | --- | --- |
| Linux x86_64（glibc ≥ 2.39） | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64（glibc ≥ 2.39） | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1：每次修改都會執行完整的測試，包括依賴 MaaCore 的測試
- Tier 2：每次修改都會執行測試，但不包括依賴 MaaCore 的測試
- Tier 3：只在發布時編譯，沒有經過測試

### 從原始碼編譯

需要先安裝 [Rust](https://www.rust-lang.org/tools/install)：

```bash
# 穩定版
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
# 開發版
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --locked
```

以下特性預設啟用。可以透過 `--no-default-features` 關閉所有特性，再透過 `--features` 啟用需要的特性：

- `cli_installer`：`maa self update` 命令
- `core_installer`：`maa install` 和 `maa update` 命令
- `gix`：內建的 Git 實現，不安裝 `git` 也可以更新資源

## 安裝 MaaCore

maa-cli 透過 MaaCore 執行任務，需要另外安裝。

在 Windows 上，先以管理員身份執行下面的命令，安裝 MaaCore 需要的 Visual C++ 執行階段程式庫：

```powershell
winget install "Microsoft.VCRedist.2015+.x64" --override "/repair /passive /norestart" --uninstall-previous --accept-package-agreements --force
```

然後安裝 MaaCore 和資源：

```bash
maa install
```

透過套件管理器安裝 maa-cli 時，也可以透過同一個套件管理器安裝 MaaCore，不需要執行 `maa install`：

- Homebrew：`brew install MaaAssistantArknights/tap/maa-core`
- Arch Linux：`yay -S maa-assistant-arknights`
- Nix：安裝 maa-cli 時已經包含 MaaCore

這些版本由各個套件管理器自行編譯，與 `maa install` 下載的官方版本在功能和效能上可能略有差異。

下載較慢或者失敗時，請參考[下載較慢](cli-config.md#下載較慢)。

## 執行第一個任務

1. 建立 profile，按照提示選擇遊戲客戶端和連線方式：

   ```bash
   maa init
   ```

   各種裝置的設定方法參見[裝置](config.md#裝置)。

2. 開啟模擬器或者連線裝置，然後啟動遊戲並登入：

   ```bash
   maa startup -v
   ```

   `-v` 會輸出任務的進度。如果連線失敗，請參考[無法連線裝置](faq.md#無法連線裝置)。

3. 刷一次 1-7：

   ```bash
   maa fight 1-7 --times 1 -v
   ```

接下來可以查看其他[預先定義任務](usage.md#預先定義任務)，或者編寫自己的[自訂任務](tasks.md)。

## 命令自動補全

透過套件管理器安裝時，補全腳本通常已經安裝好。否則可以生成對應 shell 的腳本，其中 `<shell>` 可以是 `bash`、`zsh`、`fish`、`powershell` 或者 `elvish`：

```bash
env MAA_COMPLETE=<shell> maa # 動態補全，可以補全自訂任務的名字
maa complete <shell>         # 靜態補全
```
