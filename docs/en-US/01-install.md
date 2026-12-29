# Installation

Install the maa-cli command-line tool first, then [install MaaCore](#install-maacore) and its resources. MaaCore runs your tasks.

## Install maa-cli

### Installer script

We recommend the installer script. It downloads the latest stable release for your operating system and processor.

#### Linux and macOS

On Linux, check your glibc version with `ldd --version`. Prebuilt binaries require glibc 2.39 or later (as shipped with Ubuntu 24.04, for example). For older versions, use [Homebrew](#package-managers) or [build from source](#build-from-source).

Run this in a terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

The default installation directory is `~/.local/bin`. If it isn't on your `PATH`, run the command the script prints to add it.

#### Windows

In PowerShell, run:

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

The script installs maa-cli in `%LOCALAPPDATA%\Programs\maa-cli` and adds that directory to your `PATH`. Reopen your terminal afterward.

#### Verify the installation

Check the installed version:

```bash
maa --version
```

<details>
<summary>Choose an installation directory or install a prerelease</summary>

On Linux and macOS, use `--dir` to set the installation directory. For example, to install in `~/bin`:

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash -s -- --dir ~/bin
```

On Windows, download `install.ps1`, then use `-InstallDir` to set the installation directory:

```powershell
.\install.ps1 -InstallDir "C:\Tools"
```

To try a prerelease, check the [release notes](https://github.com/MaaAssistantArknights/maa-cli/releases) first. Append `--channel beta` on Linux and macOS or `-Channel beta` on Windows to the command above. For a nightly build, replace `beta` with `nightly`. The old channel name `alpha` still works.

</details>

<details>
<summary>Platforms with prebuilt binaries</summary>

| Platform | Target | Support level |
| --- | --- | --- |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64 | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1: Every code change runs the full test suite, including tests that require MaaCore.
- Tier 2: Every code change runs all tests except those that require MaaCore.
- Tier 3: Builds run only at release time, without tests.

</details>

### Package managers

Packages may lag behind GitHub Releases. Update maa-cli with the package manager you used to install it. See [Install MaaCore](#install-maacore) for the separate MaaCore options.

#### Homebrew

On macOS and Linux, install the stable release from the [MAA Homebrew tap][homebrew]:

```bash
brew install MaaAssistantArknights/tap/maa-cli
```

Run `brew upgrade maa-cli` to update. The stable `maa-cli` and prerelease `maa-cli-beta` packages cannot be installed together.

#### WinGet

On Windows, install maa-cli with [WinGet][winget]:

```powershell
winget install maa-cli
```

WinGet installs the command as `maa-cli`. Replace `maa` with `maa-cli` throughout this guide, for example `maa-cli version`.

Use `winget upgrade maa-cli` to update and `winget uninstall maa-cli` to uninstall.

#### Arch Linux (AUR)

On Arch Linux, install maa-cli from the [AUR][aur] with a helper such as `yay`:

```bash
yay -S maa-cli
```

For MaaCore, choose the official binaries with `maa install` or the [maa-assistant-arknights][aur-core] package from the AUR. If you choose the official binaries, `yay -Syu` updates maa-cli and `maa update` updates MaaCore.

#### Nix

On Linux and macOS, [maa-cli in nixpkgs][nix] includes MaaCore and its resources. With `nix-command` and `flakes` enabled, install it in your Nix profile:

```bash
nix profile install nixpkgs#maa-cli
```

Run `nix profile upgrade maa-cli` to update both components.

To try maa-cli without installing it, run `nix run nixpkgs#maa-cli -- version`. In this case, replace `maa` in subsequent commands with `nix run nixpkgs#maa-cli --`.

### Build from source

Install [Rust](https://www.rust-lang.org/tools/install), a C compiler, and a linker. Then build and install the stable release:

```bash
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
```

For the latest development version, omit `--tag stable`.

<details>
<summary>Build features</summary>

Both features below are on by default. Use `--no-default-features` to turn both off, then `--features` to enable just the ones you want:

- `cli_installer`: Adds `maa self update` to update maa-cli itself.
- `core_installer`: Adds `maa install` and `maa update` to install and update MaaCore.

</details>

## Install MaaCore

**Windows** requires the Visual C++ Redistributable. If you don't have it, open PowerShell as administrator and run the following command. On ARM64 devices, replace `x64` with `arm64`:

```powershell
winget install --id Microsoft.VCRedist.2015+.x64 -e
```

Use the install and update commands for your chosen MaaCore source.

| MaaCore source | Install | Update |
| --- | --- | --- |
| Official binaries | `maa install` | `maa update` |
| Official binaries with WinGet’s `maa-cli` | `maa-cli install` | `maa-cli update` |
| AUR | `yay -S maa-assistant-arknights` | With system upgrades (`yay -Syu`) |
| Nix | Included with maa-cli | `nix profile upgrade maa-cli` |

`maa install` also performs the same updates as [`maa hot-update`](08-update.md). Run `maa version` to check that both maa-cli and MaaCore report their versions. If a download stalls or fails, see [Slow downloads](08-update.md#slow-downloads).

## Next steps

[Create a profile](02-quickstart.md#create-a-profile) for your device and game server.

[homebrew]: https://github.com/MaaAssistantArknights/homebrew-tap/
[winget]: https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/
[aur]: https://aur.archlinux.org/packages/maa-cli/
[aur-core]: https://aur.archlinux.org/packages/maa-assistant-arknights/
[nix]: https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix
