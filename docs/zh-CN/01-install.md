# 安装

你需要安装两样东西：命令行工具 maa-cli，以及实际执行任务的 MaaCore。先安装 maa-cli，再用它安装 MaaCore。

## 安装 maa-cli

### 安装脚本

推荐使用安装脚本。它会下载适合你的系统的最新稳定版。

Linux 和 macOS，在终端中运行：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

程序安装在 `~/.local/bin` 中。如果这个目录不在 `PATH` 中，脚本会输出添加它的命令。

Linux 需要 glibc 2.39 或更高版本，例如 Ubuntu 24.04。用 `ldd --version` 可以查看 glibc 的版本。如果版本太低，可以改用 [Homebrew](#包管理器)，或者[从源码编译](#从源码编译)。

Windows，在 PowerShell 中运行：

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

程序安装在 `%LOCALAPPDATA%\Programs\maa-cli` 中，脚本会把它添加到 `PATH`。安装完成后，重新打开终端才能使用。

运行以下命令，如果能看到版本号，就说明安装成功了：

```bash
maa --version
```

<details>
<summary>安装预发行版，或者安装到其他目录</summary>

Linux 和 macOS 上，`--channel` 指定更新通道，`--dir` 指定安装目录：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash -s -- --channel beta --dir ~/bin
```

Windows 上，对应的参数是 `-Channel` 和 `-InstallDir`：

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

- Tier 1：每次修改代码后运行完整的测试，包括依赖 MaaCore 的测试
- Tier 2：每次修改代码后运行测试，但不包括依赖 MaaCore 的测试
- Tier 3：只在发布时编译，没有经过测试

</details>

### 包管理器

你也可以用包管理器安装 maa-cli，不过其中的版本可能更新得慢一些。

| 包管理器 | 系统 | 命令 |
| --- | --- | --- |
| [Homebrew][homebrew] | macOS 和 Linux | `brew install MaaAssistantArknights/tap/maa-cli` |
| [winget][winget] | Windows | `winget install maa-cli` |
| [AUR][aur] | Arch Linux | `yay -S maa-cli` |
| [Nix][nix] | Linux 和 macOS | `nix run nixpkgs#maa-cli -- --help` |

- Homebrew 还提供预发行版，包名是 `maa-cli-beta`，不能与稳定版同时安装。
- 用 winget 安装后，命令的名字是 `maa-cli`，而不是 `maa`。例如，文档中的 `maa install` 要写成 `maa-cli install`。
- `nix run` 只是临时运行 maa-cli，不会安装它。文档中的 `maa` 都要换成 `nix run nixpkgs#maa-cli --`。

### 从源码编译

如果没有适合你的系统的版本，可以从源码编译。编译前先安装 [Rust](https://www.rust-lang.org/tools/install)、C 编译器和链接器。

```bash
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
```

去掉 `--tag stable` 会编译最新的开发版。

<details>
<summary>编译特性</summary>

以下特性默认启用。用 `--no-default-features` 可以全部关闭，再用 `--features` 启用需要的特性。

- `cli_installer`：提供更新 maa-cli 自身的 `maa self update` 命令
- `core_installer`：提供安装和更新 MaaCore 的 `maa install` 和 `maa update` 命令

</details>

## 安装 MaaCore

在 Windows 上，MaaCore 需要 Visual C++ 运行库。如果还没有安装，以管理员身份运行以下命令。ARM64 设备要把 `x64` 改为 `arm64`：

```powershell
winget install --id Microsoft.VCRedist.2015+.x64 -e
```

然后安装 MaaCore 和资源：

```bash
maa install
```

有两种情况不用运行 `maa install`：

- **Arch Linux**：用 `yay -S maa-assistant-arknights` 从 AUR 安装 MaaCore。
- **Nix**：maa-cli 的包已经自带 MaaCore。

如果下载很慢或者失败，见[下载较慢](08-update.md#下载较慢)。

## 下一步

现在 maa-cli 还不知道你用哪台设备、玩哪个服。这些信息保存在 profile 中，所以接下来要[创建 profile](02-quickstart.md#创建-profile)。

[homebrew]: https://github.com/MaaAssistantArknights/homebrew-tap/
[winget]: https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/
[aur]: https://aur.archlinux.org/packages/maa-cli/
[nix]: https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix
