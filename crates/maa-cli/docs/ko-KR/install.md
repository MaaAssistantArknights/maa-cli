# 설치

## maa-cli 설치

### macOS

[Homebrew tap](https://github.com/MaaAssistantArknights/homebrew-tap/)으로 설치합니다:

```bash
brew install MaaAssistantArknights/tap/maa-cli      # 안정 버전
brew install MaaAssistantArknights/tap/maa-cli-beta # 사전 출시 버전
```

### Linux

공식 사전 빌드 바이너리에는 **glibc 2.39 이상**이 필요합니다. 예를 들어 Ubuntu 24.04에서 사용할 수 있습니다. 시스템의 glibc 버전은 `ldd --version`으로 확인할 수 있습니다. 더 오래된 시스템에서는 [소스 코드에서 빌드](#소스-코드에서-빌드)해야 합니다.

- Arch Linux: [AUR 패키지](https://aur.archlinux.org/packages/maa-cli/)를 설치합니다

  ```bash
  yay -S maa-cli
  ```

- Nix: [nixpkgs](https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/by-name/ma/maa-cli/package.nix)의 패키지를 사용합니다

  ```bash
  nix run nixpkgs#maa-cli
  ```

- 기타 배포판: macOS와 같은 명령어로 Homebrew를 사용하거나 [설치 스크립트](#설치-스크립트)를 사용합니다

### Windows

[winget](https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/MaaAssistantArknights/maa-cli/)으로 설치합니다:

```powershell
winget install maa-cli
```

**winget으로 설치하면 명령어 이름이 `maa-cli`입니다.** 문서의 `maa`를 `maa-cli`로 바꾸어 입력하세요. 예를 들면 `maa-cli install`입니다.

업데이트는 `winget update maa-cli`, 제거는 `winget uninstall maa-cli`를 사용합니다.

### 설치 스크립트

Linux와 macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
```

Windows(PowerShell):

```powershell
Invoke-WebRequest -Uri "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.ps1" -OutFile install.ps1; .\install.ps1
```

### 지원 플랫폼

다음 플랫폼용 사전 빌드 바이너리를 제공합니다:

| 플랫폼 | Target | 등급 |
| --- | --- | --- |
| Linux x86_64(glibc ≥ 2.39) | `x86_64-unknown-linux-gnu` | Tier 1 |
| Linux aarch64(glibc ≥ 2.39) | `aarch64-unknown-linux-gnu` | Tier 1 |
| macOS Apple Silicon | `aarch64-apple-darwin` | Tier 1 |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Tier 1 |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Tier 2 |
| macOS Intel | `x86_64-apple-darwin` | Tier 3 |

- Tier 1: 변경할 때마다 MaaCore에 의존하는 테스트를 포함한 모든 테스트를 실행합니다
- Tier 2: 변경할 때마다 테스트를 실행하지만 MaaCore에 의존하는 테스트는 제외합니다
- Tier 3: 릴리스할 때 빌드만 하고 테스트하지 않습니다

### 소스 코드에서 빌드

먼저 [Rust](https://www.rust-lang.org/tools/install)를 설치합니다:

```bash
# 안정 버전
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --tag stable --locked
# 개발 버전
cargo install maa-cli --git https://github.com/MaaAssistantArknights/maa-cli.git --bin maa --locked
```

다음 feature는 기본적으로 활성화됩니다. `--no-default-features`로 모두 비활성화한 다음 필요한 것만 `--features`로 활성화할 수 있습니다:

- `cli_installer`: `maa self update` 명령어
- `core_installer`: `maa install`과 `maa update` 명령어
- `gix`: 내장 Git 구현. `git`을 설치하지 않아도 리소스를 업데이트할 수 있습니다

## MaaCore 설치

maa-cli는 MaaCore로 작업을 실행하며, MaaCore는 따로 설치해야 합니다.

Windows에서는 먼저 다음 명령어를 관리자 권한으로 실행하여 MaaCore에 필요한 Visual C++ 런타임을 설치합니다:

```powershell
winget install "Microsoft.VCRedist.2015+.x64" --override "/repair /passive /norestart" --uninstall-previous --accept-package-agreements --force
```

그런 다음 MaaCore와 리소스를 설치합니다:

```bash
maa install
```

패키지 관리자로 maa-cli를 설치했다면 MaaCore도 같은 패키지 관리자로 설치할 수 있습니다. 이 경우 `maa install`은 필요하지 않습니다:

- Homebrew: `brew install MaaAssistantArknights/tap/maa-core`
- Arch Linux: `yay -S maa-assistant-arknights`
- Nix: maa-cli 패키지에 MaaCore가 포함되어 있습니다

이 버전들은 각 패키지 관리자가 직접 빌드하므로 `maa install`로 다운로드하는 공식 버전과 기능이나 성능이 조금 다를 수 있습니다.

다운로드가 느리거나 실패하면 [다운로드가 느린 경우](cli-config.md#다운로드가-느린-경우)를 참고하세요.

## 첫 작업 실행

1. profile을 만듭니다. 안내에 따라 게임 클라이언트와 연결 방식을 선택합니다:

   ```bash
   maa init
   ```

   기기별 설정 방법은 [기기](config.md#기기)를 참고하세요.

2. 에뮬레이터를 켜거나 기기를 연결한 다음, 게임을 시작하고 로그인합니다:

   ```bash
   maa startup -v
   ```

   `-v`는 작업의 진행 상황을 출력합니다. 연결에 실패하면 [기기에 연결할 수 없음](faq.md#기기에-연결할-수-없음)을 참고하세요.

3. 1-7을 한 번 실행합니다:

   ```bash
   maa fight 1-7 --times 1 -v
   ```

이제 다른 [사전 정의 작업](usage.md#사전-정의-작업)을 살펴보거나 자신만의 [사용자 정의 작업](tasks.md)을 작성할 수 있습니다.

## 명령어 자동 완성

패키지 관리자로 설치했다면 자동 완성 스크립트가 보통 이미 설치되어 있습니다. 그렇지 않으면 사용하는 셸의 스크립트를 생성할 수 있습니다. `<shell>`에는 `bash`, `zsh`, `fish`, `powershell`, `elvish` 중 하나를 입력합니다:

```bash
env MAA_COMPLETE=<shell> maa # 동적 자동 완성, 사용자 정의 작업의 이름도 완성
maa complete <shell>         # 정적 자동 완성
```
