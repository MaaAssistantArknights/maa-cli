# 설치

먼저 명령줄 도구인 maa-cli를 설치한 다음 [MaaCore](#maacore-설치)와 게임 리소스를 설치하세요. 실제 작업은 MaaCore가 수행합니다.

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

시험판을 사용하려면 먼저 해당 버전의 [릴리스 노트](https://github.com/MaaAssistantArknights/maa-cli/releases)를 확인하세요. 위 명령 끝에 Linux와 macOS에서는 `--channel beta`를, Windows에서는 `-Channel beta`를 추가하세요.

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

패키지 관리자에는 GitHub Releases보다 새 버전이 늦게 올라올 수 있습니다.

| 패키지 관리자 | 운영체제 | 명령 |
| --- | --- | --- |
| [Homebrew][homebrew] | macOS 및 Linux | `brew install MaaAssistantArknights/tap/maa-cli` |
| [winget][winget] | Windows | `winget install maa-cli` |
| [AUR][aur] | Arch Linux | `yay -S maa-cli` |
| [Nix][nix] | Linux 및 macOS | `nix run nixpkgs#maa-cli -- --help` |

- Homebrew: 시험판 `maa-cli-beta`와 안정 버전은 동시에 설치할 수 없습니다.
- winget: 문서의 `maa`를 `maa-cli`로 바꿔 실행하세요. 예: `maa-cli install`.
- Nix: `nix run`은 프로그램을 설치하지 않고 임시로 실행합니다. 문서의 `maa`를 `nix run nixpkgs#maa-cli --`로 바꾸세요.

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

AUR 또는 Nix로 maa-cli를 사용하는 경우 `maa install`을 실행할 필요가 없습니다.

- **Arch Linux(AUR)**: `yay -S maa-assistant-arknights`로 MaaCore를 설치하세요.
- **Nix**: maa-cli 패키지에 MaaCore가 포함되어 있습니다.

그 외의 경우 아래 절차를 따르세요.

**Windows**에서는 Visual C++ 런타임이 필요합니다. 설치되어 있지 않다면 관리자 권한으로 PowerShell을 열고 다음 명령을 실행하세요. ARM64 기기에서는 `x64`를 `arm64`로 바꾸세요.

```powershell
winget install --id Microsoft.VCRedist.2015+.x64 -e
```

다음 명령으로 MaaCore와 리소스를 설치하세요.

```bash
maa install
```

다운로드가 느리거나 실패하면 [다운로드 속도가 느릴 때](08-update.md#다운로드-속도가-느릴-때)를 참고하세요.

## 다음 단계

[프로필을 만들고](02-quickstart.md#프로필-만들기) 기기와 게임 서버를 설정하세요.

[homebrew]: https://github.com/MaaAssistantArknights/homebrew-tap/
[winget]: https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/
[aur]: https://aur.archlinux.org/packages/maa-cli/
[nix]: https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix
