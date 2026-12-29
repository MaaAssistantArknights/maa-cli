# 설치

먼저 명령줄 도구인 maa-cli를 설치한 다음 [MaaCore](#maacore-설치)와 리소스를 설치하세요. 실제 작업은 MaaCore가 수행합니다.

## maa-cli 설치

### 설치 스크립트

설치 스크립트 사용을 권장합니다. 운영체제와 프로세서 아키텍처에 맞는 최신 안정 버전을 자동으로 다운로드합니다.

#### Linux 및 macOS

Linux에서는 먼저 `ldd --version`으로 glibc 버전을 확인하세요. 미리 빌드된 패키지는 glibc 2.39 이상(예: Ubuntu 24.04)이 필요합니다. 버전이 낮다면 [Homebrew](#패키지-관리자)로 설치하거나 [소스에서 빌드](#소스에서-빌드)하세요.

터미널에서 다음 명령을 실행하세요.

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

기본 설치 경로는 `~/.local/bin`입니다. 이 디렉터리가 `PATH`에 없다면 스크립트가 출력하는 안내에 따라 명령을 실행해 `PATH`에 추가하세요.

#### Windows

PowerShell에서 다음 명령을 실행하세요.

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

스크립트가 `%LOCALAPPDATA%\Programs\maa-cli`에 maa-cli를 설치하고 해당 디렉터리를 `PATH`에 추가합니다. 설치 후 터미널을 다시 여세요.

#### 설치 확인

다음 명령으로 maa-cli 버전을 확인하세요.

```bash
maa --version
```

<details>
<summary>설치 경로 지정 또는 시험판 설치</summary>

Linux와 macOS에서는 `--dir`로 설치 경로를 지정합니다. 예를 들어 `~/bin`에 설치하려면 다음 명령을 실행하세요.

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash -s -- --dir ~/bin
```

Windows에서는 `install.ps1`을 다운로드한 뒤 `-InstallDir`로 설치 경로를 지정합니다.

```powershell
.\install.ps1 -InstallDir "C:\Tools"
```

시험판을 사용하려면 먼저 해당 버전의 [릴리스 노트](https://github.com/MaaAssistantArknights/maa-cli/releases)를 확인하세요. 위 명령 끝에 Linux와 macOS에서는 `--channel beta`를, Windows에서는 `-Channel beta`를 추가하세요. Nightly 버전을 설치하려면 `beta`를 `nightly`로 바꾸세요. 이전 채널 이름인 `alpha`도 계속 사용할 수 있습니다.

</details>

<details>
<summary>사전 빌드 바이너리 지원 플랫폼</summary>

| 플랫폼 | Target | 지원 등급 |
| --- | --- | --- |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64 | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1: 코드가 변경될 때마다 MaaCore 의존 테스트를 포함한 전체 테스트를 실행합니다.
- Tier 2: 코드가 변경될 때마다 테스트를 실행하되 MaaCore 의존 테스트는 건너뜁니다.
- Tier 3: 릴리스 시 빌드만 하고 테스트는 실행하지 않습니다.

</details>

### 패키지 관리자

패키지 관리자에는 GitHub Releases보다 새 버전이 늦게 올라올 수 있습니다. maa-cli는 설치할 때 사용한 패키지 관리자로 업데이트하세요. MaaCore는 [MaaCore 설치](#maacore-설치)를 참고하세요.

#### Homebrew

macOS와 Linux에서는 [MAA의 Homebrew tap][homebrew]에서 안정 버전을 설치할 수 있습니다.

```bash
brew install MaaAssistantArknights/tap/maa-cli
```

`brew upgrade maa-cli`로 업데이트하세요. 안정 버전인 `maa-cli`와 시험판인 `maa-cli-beta`는 동시에 설치할 수 없습니다.

#### WinGet

Windows에서는 [WinGet][winget]으로 설치할 수 있습니다.

```powershell
winget install maa-cli
```

설치된 명령의 이름은 `maa-cli`입니다. 이 안내서의 `maa`를 `maa-cli`로 바꿔 실행하세요. 예를 들어 버전을 확인하려면 `maa-cli version`을 사용합니다.

업데이트하려면 `winget upgrade maa-cli`를, 제거하려면 `winget uninstall maa-cli`를 실행하세요.

#### Arch Linux (AUR)

Arch Linux에서는 [AUR][aur]에서 maa-cli를 설치할 수 있습니다. 다음은 `yay`를 사용하는 예입니다.

```bash
yay -S maa-cli
```

MaaCore는 `maa install`로 공식 빌드를 다운로드하거나 AUR에서 [maa-assistant-arknights][aur-core]를 설치하세요. 공식 빌드를 선택한 경우 maa-cli는 `yay -Syu`로, MaaCore는 `maa update`로 업데이트합니다.

#### Nix

Linux와 macOS에서 사용하는 [nixpkgs의 maa-cli][nix]에는 MaaCore와 리소스가 포함되어 있습니다. `nix-command`와 `flakes`를 활성화한 후 사용자 Nix 프로필에 설치하세요.

```bash
nix profile install nixpkgs#maa-cli
```

`nix profile upgrade maa-cli`로 maa-cli와 MaaCore를 함께 업데이트할 수 있습니다.

설치하지 않고 실행하려면 `nix run nixpkgs#maa-cli -- version`으로 버전을 확인하세요. 이후 명령에서는 `maa`를 `nix run nixpkgs#maa-cli --`로 바꾸세요.

### 소스에서 빌드

[Rust](https://www.rust-lang.org/tools/install), C 컴파일러, 링커를 설치한 뒤 다음 명령으로 안정 버전을 빌드하고 설치하세요.

```bash
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
```

최신 개발 버전을 설치하려면 `--tag stable`을 빼세요.

<details>
<summary>빌드 기능</summary>

다음 기능은 기본으로 활성화됩니다. `--no-default-features`로 기본 기능을 모두 끈 뒤 `--features`로 필요한 기능만 켤 수 있습니다.

- `cli_installer`: maa-cli 자체 업데이트 명령 `maa self update` 제공
- `core_installer`: MaaCore 설치 및 업데이트 명령 `maa install`, `maa update` 제공

</details>

## MaaCore 설치

**Windows**에서는 Visual C++ 런타임이 필요합니다. 설치되어 있지 않다면 관리자 권한으로 PowerShell을 열고 다음 명령을 실행하세요. ARM64 기기에서는 `x64`를 `arm64`로 바꾸세요.

```powershell
winget install --id Microsoft.VCRedist.2015+.x64 -e
```

MaaCore를 어디에서 받는지에 따라 설치 및 업데이트 명령을 선택하세요.

| MaaCore 출처 | 설치 | 업데이트 |
| --- | --- | --- |
| 공식 빌드 | `maa install` | `maa update` |
| 공식 빌드(WinGet 사용자) | `maa-cli install` | `maa-cli update` |
| AUR | `yay -S maa-assistant-arknights` | 시스템 업데이트 시 (`yay -Syu`) |
| Nix | maa-cli에 포함 | `nix profile upgrade maa-cli` |

`maa install`은 [`maa hot-update`](08-update.md)와 같은 업데이트도 수행합니다. 설치 후 `maa version`으로 maa-cli와 MaaCore 버전이 모두 표시되는지 확인하세요. 다운로드가 느리거나 실패하면 [다운로드 속도가 느릴 때](08-update.md#다운로드-속도가-느릴-때)를 참고하세요.

## 다음 단계

[프로필을 만들고](02-quickstart.md#프로필-만들기) 기기와 게임 서버를 설정하세요.

[homebrew]: https://github.com/MaaAssistantArknights/homebrew-tap/
[winget]: https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/
[aur]: https://aur.archlinux.org/packages/maa-cli/
[aur-core]: https://aur.archlinux.org/packages/maa-assistant-arknights/
[nix]: https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix
