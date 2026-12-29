# 安装

运行任务需要两个组件。maa-cli 提供命令行工具 `maa`，负责读取配置和安排任务。MaaCore 负责识别游戏画面和操作设备，运行时需要配套的资源。

本指南适用于 maa-cli 0.8。已有 0.7 配置的用户请先查阅[升级指南](09-migration.md)。

## 安装 maa-cli

[安装脚本](#安装脚本)会根据操作系统和处理器架构下载预编译包。使用 Homebrew、winget、AUR 或 Nix 的系统也可以通过[包管理器](#包管理器)安装。没有适用的预编译包时，可以[从源码编译](#从源码编译)。

### 安装脚本

安装脚本默认下载最新稳定版。

#### Linux 和 macOS

Linux 预编译包要求 glibc 2.39 或更高版本（如 Ubuntu 24.04）。可用 `ldd --version` 查看本机版本。glibc 版本较低时，建议使用 [Homebrew](#包管理器) 或[从源码编译](#从源码编译)。

在终端中执行：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

默认安装目录为 `~/.local/bin`。如果该目录不在 `PATH` 中，请按脚本提示将其加入 `PATH`。

#### Windows

在 PowerShell 中执行：

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1
.\install.ps1
```

默认安装目录为 `%LOCALAPPDATA%\Programs\maa-cli`。脚本会将安装目录加入用户的 `PATH`，重新打开终端后生效。

#### 验证安装

```bash
maa --version
```

看到 maa-cli 的版本号后，继续[安装 MaaCore](#安装-maacore)。

<details>
<summary>指定安装目录或安装预发行版</summary>

在 Linux 和 macOS 上，用 `--dir` 指定安装目录。例如，安装到 `~/bin`：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash -s -- --dir ~/bin
```

在 Windows 上，下载 `install.ps1` 后，用 `-InstallDir` 指定安装目录：

```powershell
.\install.ps1 -InstallDir "C:\Tools"
```

如需试用预发行版，请先查看对应版本的[发布说明](https://github.com/MaaAssistantArknights/maa-cli/releases)。在上述命令末尾加上 `--channel beta`（Linux、macOS）或 `-Channel beta`（Windows）即可选择 Beta 通道。安装 Nightly 版时，将 `beta` 换成 `nightly`。旧脚本使用的通道名 `alpha` 仍然可用。

</details>

<details>
<summary>预编译包支持的平台和测试范围</summary>

| 平台 | 编译目标 | 支持等级 |
| --- | --- | --- |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux ARM64 | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

代码变更时，Tier 1 平台运行完整测试，Tier 2 平台跳过依赖 MaaCore 的测试。Tier 3 平台仅在发布时编译，不运行测试。

</details>

### 包管理器

包管理器提供的版本可能落后于 GitHub Releases。请使用原包管理器更新 maa-cli。MaaCore 的更新方式取决于其[安装来源](#安装-maacore)。

#### Homebrew

在 macOS 和 Linux 上，可通过 [MAA 的 Homebrew tap][homebrew] 安装稳定版：

```bash
brew install MaaAssistantArknights/tap/maa-cli
```

运行 `brew upgrade maa-cli` 更新。稳定版 `maa-cli` 和预发行版 `maa-cli-beta` 不能同时安装。

#### WinGet

在 Windows 上，可通过 [WinGet][winget] 安装：

```powershell
winget install maa-cli
```

安装后的命令名是 `maa-cli`。阅读后续章节时，请将命令中的 `maa` 替换为 `maa-cli`，例如 `maa-cli version`。

使用 `winget upgrade maa-cli` 更新，使用 `winget uninstall maa-cli` 卸载。

#### Arch Linux（AUR）

在 Arch Linux 上，可从 [AUR][aur] 安装 maa-cli。以 `yay` 为例：

```bash
yay -S maa-cli
```

MaaCore 可以用 `maa install` 安装官方预编译版，也可以选择 AUR 中的 [maa-assistant-arknights][aur-core]。如果选择官方预编译版，maa-cli 随系统一起升级（`yay -Syu`），MaaCore 则用 `maa update` 单独更新。

#### Nix

在 Linux 和 macOS 上，[nixpkgs 中的 maa-cli][nix] 已包含 MaaCore 和资源。启用 `nix-command` 和 `flakes` 后，可将 maa-cli 安装到当前用户的 Nix profile：

```bash
nix profile install nixpkgs#maa-cli
```

使用 `nix profile upgrade maa-cli` 一并更新 maa-cli 和 MaaCore。

如果只想临时运行，可以用 `nix run nixpkgs#maa-cli -- version` 查看版本。采用这种方式时，后续命令中的 `maa` 都要替换为 `nix run nixpkgs#maa-cli --`。

### 从源码编译

编译需要 [Rust 工具链](https://www.rust-lang.org/tools/install)、C 编译器和链接器。以下命令编译并安装稳定版。

```bash
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
```

将 `stable` 换成具体的版本标签可安装指定版本。省略 `--tag stable` 时，Cargo 从仓库默认分支构建。

<details>
<summary>编译特性</summary>

默认启用以下特性。可通过 `--no-default-features` 关闭默认特性，再用 `--features` 选取所需特性。

| 特性 | 提供的命令 |
| --- | --- |
| `cli_installer` | `maa self update` |
| `core_installer` | `maa install`、`maa update` |

</details>

## 安装 MaaCore

Windows 上的 MaaCore 依赖 Visual C++ 运行库。尚未安装时，请以管理员身份打开 PowerShell 并执行以下命令。ARM64 设备需将 `x64` 换成 `arm64`。

```powershell
winget install --id Microsoft.VCRedist.2015+.x64 -e
```

安装和更新 MaaCore 时，按下表选择对应的命令。

| MaaCore 来源 | 安装 | 更新 |
| --- | --- | --- |
| 官方预编译版 | `maa install` | `maa update` |
| 官方预编译版（WinGet 用户） | `maa-cli install` | `maa-cli update` |
| AUR | `yay -S maa-assistant-arknights` | 随系统更新（`yay -Syu`） |
| Nix | 随 maa-cli 安装 | `nix profile upgrade maa-cli` |

使用 `maa install` 安装时，maa-cli 还会执行与 [`maa hot-update`](08-update.md) 相同的更新。安装后运行 `maa version`，应同时看到 maa-cli 和 MaaCore 的版本。下载异常时可查阅[下载与更新问题](10-faq.md#下载-maacore-或资源失败)。

## 下一步

[快速开始](02-quickstart.md#创建-profile)介绍如何为设备创建 profile、启动游戏并运行第一次作战。

[homebrew]: https://github.com/MaaAssistantArknights/homebrew-tap/
[winget]: https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/
[aur]: https://aur.archlinux.org/packages/maa-cli/
[aur-core]: https://aur.archlinux.org/packages/maa-assistant-arknights/
[nix]: https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix
