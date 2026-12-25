# 安装

## 安装 maa-cli

### macOS

使用 [Homebrew tap](https://github.com/MaaAssistantArknights/homebrew-tap/) 安装：

```bash
brew install MaaAssistantArknights/tap/maa-cli      # 稳定版
brew install MaaAssistantArknights/tap/maa-cli-beta # 预发行版
```

### Linux

官方的预编译版本需要 **glibc 2.39 或更高版本**，例如 Ubuntu 24.04。可以通过 `ldd --version` 查看系统的 glibc 版本。在更旧的系统上需要[从源码编译](#从源码编译)。

- Arch Linux：安装 [AUR 包](https://aur.archlinux.org/packages/maa-cli/)

  ```bash
  yay -S maa-cli
  ```

- Nix：使用 [nixpkgs](https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix) 中的包

  ```bash
  nix run nixpkgs#maa-cli
  ```

- 其他发行版：使用 Homebrew，命令与 macOS 相同，或者使用[安装脚本](#安装脚本)

### Windows

使用 [winget](https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/) 安装：

```powershell
winget install maa-cli
```

**通过 winget 安装时，命令的名字是 `maa-cli`**，需要将文档中的 `maa` 替换为 `maa-cli`，例如 `maa-cli install`。

更新和卸载分别使用 `winget update maa-cli` 和 `winget uninstall maa-cli`。

### 安装脚本

Linux 和 macOS：

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

Windows（PowerShell）：

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

### 支持平台

预编译版本支持以下平台：

| 平台 | Target | 等级 |
| --- | --- | --- |
| Linux x86_64（glibc ≥ 2.39） | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64（glibc ≥ 2.39） | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1：每次修改都会运行完整的测试，包括依赖 MaaCore 的测试
- Tier 2：每次修改都会运行测试，但不包括依赖 MaaCore 的测试
- Tier 3：只在发布时编译，没有经过测试

### 从源码编译

需要先安装 [Rust](https://www.rust-lang.org/tools/install)：

```bash
# 稳定版
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
# 开发版
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --locked
```

以下特性默认启用。可以通过 `--no-default-features` 关闭所有特性，再通过 `--features` 启用需要的特性：

- `cli_installer`：`maa self update` 命令
- `core_installer`：`maa install` 和 `maa update` 命令
- `gix`：内置的 Git 实现，不安装 `git` 也可以更新资源

## 安装 MaaCore

maa-cli 通过 MaaCore 执行任务，需要另外安装。

在 Windows 上，先以管理员身份运行下面的命令，安装 MaaCore 需要的 Visual C++ 运行库：

```powershell
winget install "Microsoft.VCRedist.2015+.x64" --override "/repair /passive /norestart" --uninstall-previous --accept-package-agreements --force
```

然后安装 MaaCore 和资源：

```bash
maa install
```

通过包管理器安装 maa-cli 时，也可以通过同一个包管理器安装 MaaCore，不需要运行 `maa install`：

- Homebrew：`brew install MaaAssistantArknights/tap/maa-core`
- Arch Linux：`yay -S maa-assistant-arknights`
- Nix：安装 maa-cli 时已经包含 MaaCore

这些版本由各个包管理器自行编译，与 `maa install` 下载的官方版本在功能和性能上可能略有差异。

下载较慢或者失败时，请参考[下载较慢](cli-config.md#下载较慢)。

## 运行第一个任务

1. 创建 profile，按照提示选择游戏客户端和连接方式：

   ```bash
   maa init
   ```

   各种设备的设置方法参见[设备](config.md#设备)。

2. 打开模拟器或者连接设备，然后启动游戏并登录：

   ```bash
   maa startup -v
   ```

   `-v` 会输出任务的进度。如果连接失败，请参考[无法连接设备](faq.md#无法连接设备)。

3. 刷一次 1-7：

   ```bash
   maa fight 1-7 --times 1 -v
   ```

接下来可以查看其他[预定义任务](usage.md#预定义任务)，或者编写自己的[自定义任务](tasks.md)。

## 命令补全

通过包管理器安装时，补全脚本通常已经安装好。否则可以生成对应 shell 的脚本，其中 `<shell>` 可以是 `bash`、`zsh`、`fish`、`powershell` 或者 `elvish`：

```bash
env MAA_COMPLETE=<shell> maa # 动态补全，可以补全自定义任务的名字
maa complete <shell>         # 静态补全
```
