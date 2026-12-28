# 安装

先安装命令行工具 maa-cli，再[安装 MaaCore](#安装-maacore) 和游戏资源。MaaCore 负责执行任务。

## 安装 maa-cli

### 安装脚本

推荐使用安装脚本。脚本会根据系统和处理器架构下载最新稳定版。

#### Linux 和 macOS

Linux 用户先运行 `ldd --version` 检查 glibc 版本。预编译包要求 glibc 2.39 或更高版本（如 Ubuntu 24.04）。版本较低时，请用 [Homebrew](#包管理器) 安装或[从源码编译](#从源码编译)。

在终端运行：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

默认安装目录为 `~/.local/bin`。如果该目录不在 `PATH` 中，按脚本输出的提示运行命令，将其加入 `PATH`。

#### Windows

在 PowerShell 中运行：

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

脚本会将 maa-cli 安装到 `%LOCALAPPDATA%\Programs\maa-cli`，并将该目录加入 `PATH`。安装后重新打开终端。

#### 验证安装

运行以下命令查看 maa-cli 版本：

```bash
maa --version
```

<details>
<summary>安装预发行版或指定安装目录</summary>

在 Linux 和 macOS 上，用 `--channel` 指定更新通道，用 `--dir` 指定安装目录。例如，将预发行版安装到 `~/bin`：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash -s -- --channel beta --dir ~/bin
```

在 Windows 上，下载 `install.ps1` 后用 `-Channel` 和 `-InstallDir` 指定更新通道和安装目录：

```powershell
.\install.ps1 -Channel beta -InstallDir "C:\Tools"
```

</details>

<details>
<summary>预编译版本支持的平台</summary>

| 平台 | Target | 等级 |
| --- | --- | --- |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64 | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1：每次代码变更都运行完整测试，包括依赖 MaaCore 的测试。
- Tier 2：每次代码变更都运行测试，但跳过依赖 MaaCore 的测试。
- Tier 3：仅在发布时编译，不运行测试。

</details>

### 包管理器

包管理器提供的版本可能晚于 GitHub Releases 发布。

| 包管理器 | 系统 | 命令 |
| --- | --- | --- |
| [Homebrew][homebrew] | macOS 和 Linux | `brew install MaaAssistantArknights/tap/maa-cli` |
| [winget][winget] | Windows | `winget install maa-cli` |
| [AUR][aur] | Arch Linux | `yay -S maa-cli` |
| [Nix][nix] | Linux 和 macOS | `nix run nixpkgs#maa-cli -- --help` |

- Homebrew：预发行版 `maa-cli-beta` 和稳定版不能同时安装。
- winget：将文档中的 `maa` 替换为 `maa-cli`，例如 `maa-cli install`。
- Nix：`nix run` 只临时运行程序，不会安装。将文档中的 `maa` 替换为 `nix run nixpkgs#maa-cli --`。

### 从源码编译

安装 [Rust](https://www.rust-lang.org/tools/install)、C 编译器和链接器后，运行以下命令编译并安装稳定版：

```bash
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
```

要安装最新开发版，去掉 `--tag stable`。

<details>
<summary>编译特性</summary>

以下特性默认启用。用 `--no-default-features` 禁用全部默认特性，再用 `--features` 启用所需特性：

- `cli_installer`：提供更新 maa-cli 自身的 `maa self update` 命令
- `core_installer`：提供安装和更新 MaaCore 的 `maa install` 和 `maa update` 命令

</details>

## 安装 MaaCore

通过 AUR 或 Nix 使用 maa-cli 时，无需运行 `maa install`：

- **Arch Linux（AUR）**：运行 `yay -S maa-assistant-arknights` 安装 MaaCore。
- **Nix**：maa-cli 包已包含 MaaCore。

其他安装方式请按以下步骤操作。

**Windows** 需要 Visual C++ 运行库。如未安装，以管理员身份打开 PowerShell 并运行以下命令。ARM64 设备请将 `x64` 改为 `arm64`：

```powershell
winget install --id Microsoft.VCRedist.2015+.x64 -e
```

运行以下命令安装 MaaCore 和资源：

```bash
maa install
```

下载速度慢或下载失败时，参见[下载较慢](08-update.md#下载较慢)。

## 下一步

[创建 profile](02-quickstart.md#创建-profile)，配置设备和游戏区服。

[homebrew]: https://github.com/MaaAssistantArknights/homebrew-tap/
[winget]: https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/
[aur]: https://aur.archlinux.org/packages/maa-cli/
[nix]: https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix
