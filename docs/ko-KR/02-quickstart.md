# 빠른 시작

maa-cli로 명일방주를 실행하고 1-7을 돌아보겠습니다. 시작하기 전에 [maa-cli와 MaaCore를 설치](01-install.md)하고 사용할 기기에 게임을 설치한 뒤 직접 한 번 로그인하세요.

## 프로필 만들기

maa-cli는 기기, 게임 클라이언트, 계정 등의 설정을 *프로필(profile)*이라는 파일에 저장합니다.

아래 표에서 사용하는 기기에 해당하는 명령 하나만 실행하세요. `default` 프로필이 생성되고 파일 경로가 표시됩니다. 잠시 후 게임 클라이언트를 선택할 때 필요할 수 있으니 경로를 기록해 두세요.

| 기기 | 생성 명령 | 연결 전 준비 사항 |
| --- | --- | --- |
| Windows · [MuMu 플레이어](04-devices.md#mumu-플레이어) | `maa init MuMu` | 에뮬레이터 설정에서 로컬 ADB 디버깅 활성화 |
| Windows · [LD플레이어](04-devices.md#ld플레이어) | `maa init LDPlayer` | 에뮬레이터 설정에서 로컬 ADB 디버깅 활성화 |
| Windows · [텐센트 앱스토어](04-devices.md#mumu-플레이어-pro와-텐센트-앱스토어) | `maa init Androws` | 에뮬레이터 직접 실행 |
| macOS · [MuMu 플레이어 Pro](04-devices.md#mumu-플레이어-pro와-텐센트-앱스토어) | `maa init MuMuPro` | 에뮬레이터 직접 실행 |
| macOS · [PlayCover](04-devices.md#playcover) | `maa init PlayCover` | PlayCover에서 MaaTools 활성화 |
| Linux · [Waydroid](04-devices.md#waydroid) | `maa init Waydroid` | Waydroid 설치 및 해상도 설정, `adb` 별도 설치 |
| [Android Emulator 또는 ModAVD](04-devices.md#android-emulator) | `maa init AVD` | 프로필에 가상 기기 이름 `avd_name` 입력 또는 에뮬레이터 직접 실행 |
| [Android 실물 기기 및 기타 에뮬레이터](04-devices.md#실물-기기-및-기타-android-에뮬레이터) | `maa init Generic` | `adb` 설치, ADB 디버깅 활성화 후 실물 기기 연결 또는 에뮬레이터 실행 |

### 게임 클라이언트 선택

중국 공식 서버는 바로 [게임을 실행](#게임-실행)해도 됩니다.

한국 서버를 이용한다면 방금 만든 프로필을 열고 `[device]` 앞에 있는 `client_type` 값을 다음과 같이 바꾸세요. 줄 맨 앞에 `#`이 있으면 지우세요.

```toml
client_type = "YoStarKR"
```

다른 서버의 값은 [클라이언트 표](03-profile.md#클라이언트)를 참고하세요. 파일에서 `#`으로 시작하는 나머지 줄은 주석이며 지정하지 않은 옵션에는 기본값이 적용됩니다.

## 게임 실행

```bash
maa startup
```

maa-cli가 기기에 연결해 게임을 실행하고 로그인합니다. Windows의 MuMu와 LD플레이어, Linux의 Waydroid, `avd_name`을 지정한 Android Emulator는 maa-cli가 [자동으로 실행](04-devices.md#에뮬레이터-시작과-종료)할 수 있습니다.

메인 화면이 나타나면 명령이 끝날 때까지 기다리고 게임은 켜 두세요. 연결에 실패하면 [기기에 연결할 수 없을 때](10-faq.md#기기에-연결할-수-없을-때)를 참고하세요.

## 작업 실행

### 기본 작업

먼저 대리 지휘로 1-7을 한 번 돌아보세요. 아직 대리 지휘가 열리지 않았다면 이용 가능한 다른 스테이지로 바꾸세요.

```bash
maa fight 1-7 --times 1
```

`--times 1`은 작전 횟수를 한 번으로 제한합니다. 생략하면 이성이 소진될 때까지 반복합니다. 다른 내장 명령은 [기본 작업](05-commands.md#기본-작업)을 참고하세요.

### 사용자 지정 작업

작전 후 임무 보상까지 자동으로 받으려면 두 작업을 같은 파일에 작성하세요. 먼저 설정 디렉터리 위치를 확인합니다.

```bash
maa dir config
```

이 디렉터리 아래에 `tasks/daily.yaml`을 만드세요. `tasks` 디렉터리가 없다면 먼저 생성하세요.

```yaml
version: 2
tasks:
  - type: Fight
    params:
      times: 1
    inputs:
      stage: { id: stage, default: "1-7" }
  - type: Award
```

확장자를 뺀 파일 이름이 작업 이름입니다. 먼저 `daily`를 미리 실행해 보세요. 스테이지 입력 메시지가 나오면 Enter를 눌러 기본값 `1-7`을 사용하거나 다른 스테이지 이름을 입력하세요.

```bash
maa run daily --dry-run
```

미리보기에서는 기기에 연결하지 않으며 입력값도 저장하지 않습니다. 작업 순서를 확인한 뒤 다음 중 한 가지 방법으로 실행하세요.

- `maa run daily`: 안내에 따라 스테이지를 입력하거나 Enter를 눌러 기본값을 사용합니다.
- `maa run daily -S stage=1-7`: 명령에서 [스테이지를 미리 지정](06-tasks.md#응답-미리-지정하기)해 입력 단계를 건너뜁니다.

두 방법 모두 게임을 실행하고 로그인한 뒤 작전을 한 번 수행하고 임무 보상을 받은 다음 게임을 종료합니다.

## 다음 단계

- [사용자 지정 작업](06-tasks.md): 날짜나 이벤트에 따라 스테이지를 선택하거나 여러 계정에 차례로 로그인합니다.
- [예약 실행](07-background.md#예약-실행): 매일 지정한 시간에 `daily`를 자동 실행합니다.
- [업데이트](08-update.md): 게임 업데이트 후 새 스테이지와 오퍼레이터 인식에 필요한 리소스를 다운로드합니다.
