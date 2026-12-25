# Installation

## Install maa-cli

### macOS

Install it from the [Homebrew tap](https://github.com/MaaAssistantArknights/homebrew-tap/):

```bash
brew install MaaAssistantArknights/tap/maa-cli      # stable version
brew install MaaAssistantArknights/tap/maa-cli-beta # pre-release version
```

### Linux

The official prebuilt binaries need **glibc 2.39 or newer**, such as in Ubuntu 24.04. `ldd --version` prints the version of your system. On older systems, [build from source](#build-from-source).

- Arch Linux: Install the [AUR package](https://aur.archlinux.org/packages/maa-cli/)

  ```bash
  yay -S maa-cli
  ```

- Nix: Use the package in [nixpkgs](https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix)

  ```bash
  nix run nixpkgs#maa-cli
  ```

- Other distributions: Use Homebrew with the same commands as on macOS, or the [installation script](#installation-script)

### Windows

Install it with [winget](https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/):

```powershell
winget install maa-cli
```

**winget installs the command as `maa-cli`.** Replace `maa` in this documentation with `maa-cli`, such as `maa-cli install`.

Update it with `winget update maa-cli` and uninstall it with `winget uninstall maa-cli`.

### Installation Script

Linux and macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

Windows (PowerShell):

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

### Supported Platforms

There are prebuilt binaries for these platforms:

| Platform | Target | Tier |
| --- | --- | --- |
| Linux x86_64 (glibc ≥ 2.39) | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64 (glibc ≥ 2.39) | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1: All tests run for every change, including those that need MaaCore
- Tier 2: Tests run for every change, except for those that need MaaCore
- Tier 3: Only built for releases, without tests

### Build From Source

Install [Rust](https://www.rust-lang.org/tools/install) first:

```bash
# stable version
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
# development version
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --locked
```

These features are enabled by default. Disable all of them with `--no-default-features`, and enable the ones you need with `--features`:

- `cli_installer`: the command `maa self update`
- `core_installer`: the commands `maa install` and `maa update`
- `gix`: a built-in implementation of Git, which updates the resources without an installed `git`

## Install MaaCore

maa-cli executes tasks with MaaCore, which has to be installed separately.

On Windows, first install the Visual C++ runtime for MaaCore. Run this command as administrator:

```powershell
winget install "Microsoft.VCRedist.2015+.x64" --override "/repair /passive /norestart" --uninstall-previous --accept-package-agreements --force
```

Then install MaaCore and its resources:

```bash
maa install
```

If a package manager has installed maa-cli, it can install MaaCore as well. `maa install` is not needed in this case:

- Homebrew: `brew install MaaAssistantArknights/tap/maa-core`
- Arch Linux: `yay -S maa-assistant-arknights`
- Nix: MaaCore comes with maa-cli

Each package manager builds MaaCore on its own. Features and performance may differ slightly from the official version that `maa install` downloads.

See [slow downloads](cli-config.md#slow-downloads) if the download is slow or fails.

## Execute the First Task

1. Create a profile. It asks for the game client and the connection:

   ```bash
   maa init
   ```

   See [devices](config.md#devices) for the settings of each kind of device.

2. Start the emulator or connect the device. Then start the game and log in:

   ```bash
   maa startup -v
   ```

   `-v` prints the progress. If the connection fails, see [cannot connect to the device](faq.md#cannot-connect-to-the-device).

3. Fight 1-7 once:

   ```bash
   maa fight 1-7 --times 1 -v
   ```

Next, look at the other [predefined tasks](usage.md#predefined-tasks), or write your own [custom tasks](tasks.md).

## Shell Completion

Package managers usually install the completion script. Otherwise, generate it for your shell, where `<shell>` is `bash`, `zsh`, `fish`, `powershell` or `elvish`:

```bash
env MAA_COMPLETE=<shell> maa # dynamic completion, including the names of custom tasks
maa complete <shell>         # static completion
```
