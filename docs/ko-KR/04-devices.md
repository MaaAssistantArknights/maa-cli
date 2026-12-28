# 기기

게임 화면은 가로세로 비율 16:9, 해상도 1280 × 720 이상으로 설정하세요.

아래 표에서 기기 유형을 찾아 `maa init <기기 유형>`으로 프로필을 만드세요. 예를 들어 Windows용 MuMu 플레이어는 `maa init MuMu`를 사용합니다. 프로필이 이미 있다면 `[device]`의 `type`이 기기 유형과 일치하는지 확인하세요.

| 유형 | 기기 |
| --- | --- |
| [`MuMu`](#mumu-플레이어) | Windows용 MuMu 플레이어 |
| [`LDPlayer`](#ld플레이어) | Windows용 LD플레이어 |
| [`Androws`](#mumu-플레이어-pro와-텐센트-앱스토어) | Windows용 텐센트 앱스토어(应用宝) |
| [`MuMuPro`](#mumu-플레이어-pro와-텐센트-앱스토어) | macOS용 MuMu 플레이어 Pro |
| [`Win32`](#win32) | Windows 네이티브 클라이언트 |
| [`PlayCover`](#playcover) | macOS에서 PlayCover로 실행하는 iOS 클라이언트 |
| [`Waydroid`](#waydroid) | Linux용 Waydroid |
| [`AVD`](#android-emulator) | ModAVD를 포함한 Android Emulator |
| [`Generic`](#실물-기기-및-기타-android-에뮬레이터) | ADB로 연결하는 실물 기기 및 기타 에뮬레이터 |

에뮬레이터 전용 유형이 있으면 우선 선택하세요. maa-cli가 기기를 자동으로 찾으며 일부 유형에서는 자동 실행과 화면 캡처 가속도 지원합니다. `Generic`은 실물 기기나 표에 없는 Android 에뮬레이터에만 사용하세요.

기기별 설정 예시는 아래에 있습니다. 공통 설정은 [연결 주소](#연결-주소), [에뮬레이터 시작과 종료](#에뮬레이터-시작과-종료), [화면 캡처와 터치](#화면-캡처와-터치)를 참고하세요.

## MuMu 플레이어

에뮬레이터 설정에서 로컬 ADB 디버깅을 켜세요. 여러 인스턴스를 사용한다면 멀티 실행 관리자에서 인스턴스 번호를 확인해 `index`에 입력하세요(기본값 `0`).

```toml
version = 2

[device]
type = "MuMu"
index = 0
```

maa-cli가 에뮬레이터를 찾지 못하면 `[device]`에 설치 디렉터리를 지정하세요. 예: `path = 'C:\Program Files\Netease\MuMu'`.

기본 `MuMu` 컨트롤러를 사용한다면 `[device.controller]`에서 `touch_mode = "MuMu"`로 설정해 에뮬레이터 내장 터치 인터페이스를 사용할 수 있습니다.

## LD플레이어

에뮬레이터 설정에서 로컬 ADB 디버깅을 켜고 멀티 플레이어에 표시된 인스턴스 번호를 `index`에 입력하세요(기본값 `0`).

```toml
version = 2

[device]
type = "LDPlayer"
index = 0
```

maa-cli가 에뮬레이터를 찾지 못하면 `[device]`의 `path`를 `ldconsole.exe`가 있는 설치 디렉터리로 설정하세요.

LD플레이어 9와 14에서 번호가 같은 인스턴스는 같은 포트를 사용하므로 동시에 실행할 수 없습니다.

기본 터치 모드인 `MiniTouch`를 권장합니다. `MaaTouch`로 바꾸면 스와이프가 느려질 수 있습니다.

## MuMu 플레이어 Pro와 텐센트 앱스토어

작업을 실행하기 전에 에뮬레이터를 직접 실행하세요. 여러 인스턴스를 사용하면 포트가 각각 다르므로 `address`에 대상 인스턴스의 주소를 지정하세요.

macOS용 MuMu 플레이어 Pro의 기본 주소는 다음과 같습니다.

```toml
version = 2

[device]
type = "MuMuPro"
address = "127.0.0.1:16384"
```

Windows용 텐센트 앱스토어는 `type = "Androws"`를 사용합니다. 기본 주소 `127.0.0.1:5555`를 사용하려면 예시에서 `address`를 삭제하고, 다른 주소를 사용한다면 실제 주소로 수정하세요.

기본적으로 에뮬레이터에 포함된 `adb`를 사용합니다. 텐센트 앱스토어는 설치 디렉터리에서 `adb.exe`를 먼저 찾고 없으면 `PATH`의 `adb`를 사용합니다. 다른 버전을 사용하려면 `[device]`의 `adb_path`로 경로를 지정하세요.

## Win32

`maa init Win32`로 프로필을 생성합니다. 기본적으로 실행 중인 `Arknights.exe`에 연결하며, `window_name`으로 창 제목을 정확히 지정할 수 있습니다. 일치하는 창이 여러 개면 오류가 발생합니다.

```toml
version = 2

[device]
type = "Win32"
# path = 'C:\Program Files\Hypergryph Launcher\games\Arknights\Arknights.exe'
# window_name = "明日方舟"

[device.controller]
type = "Win32"
screencap_method = "FramePool"
mouse_method = "PostMessageWithWindowPos"
keyboard_method = "SendMessage"
```

`path`에 게임 실행 파일의 절대 경로를 지정하면 `maa startup`과 로그인 작업이 게임을 시작할 수 있습니다. `maa screencap`과 `maa click`은 실행 중인 게임에만 연결합니다. 종료하려면 `maa closedown`을 사용하세요. `maa device start/stop`은 지원하지 않습니다. 권한 차이로 입력이나 종료가 차단될 수 있습니다.

## PlayCover

[PlayCover 지원 문서][playcover-doc]에 따라 iOS 클라이언트를 설치하고 MaaTools를 켜세요. 게임 창 제목 표시줄에서 포트를 확인하고 `1717`이 아니라면 예시의 포트를 실제 값으로 바꾸세요.

```toml
version = 2

[device]
type = "PlayCover"
address = "127.0.0.1:1717"
```

`maa startup`과 사용자 지정 작업은 게임을 자동으로 실행할 수 있으므로 클라이언트를 미리 열 필요가 없습니다.

<details>
<summary>화면 캡처 방식</summary>

`[device.controller]`에서 `screencap_mode`를 `"Default"`, `"BGR"`, `"SCK"` 중 하나로 설정하세요. `"SCK"`는 macOS의 ScreenCaptureKit을 사용합니다.

</details>

## Waydroid

[Waydroid 지원 문서][waydroid-doc]에 따라 Waydroid를 설치하고 해상도를 설정하세요. `adb`는 별도로 설치하고 `PATH`에 없다면 `[device]`의 `adb_path`로 경로를 지정하세요.

```toml
version = 2

[device]
type = "Waydroid"
```

maa-cli가 Waydroid를 자동으로 실행하고 연결 주소를 가져옵니다.

예약 작업이나 백그라운드 서비스는 그래픽 데스크톱 환경에서 터미널을 열어 설정하세요. 자세한 내용은 [실행 환경](07-background.md#실행-환경)을 참고하세요.

## Android Emulator

`emulator -list-avds`로 가상 기기 이름을 확인하세요. maa-cli가 에뮬레이터를 자동 실행하도록 하려면 예시의 `demo`를 실제 이름으로 바꾸세요. `avd_name`을 생략하면 이미 실행 중인 에뮬레이터에만 연결할 수 있습니다.

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
window = true
```

자동 실행 시 기본적으로 창이 표시되지 않습니다. 처음 게임에 로그인할 때는 예시처럼 `window = true`로 설정하거나 에뮬레이터를 직접 실행하세요.

여러 인스턴스를 동시에 실행할 때는 각각 다른 `address`를 `emulator-<포트>` 형식(예: `emulator-5556`)으로 지정하세요. `avd_name`을 지정했다면 포트 번호는 짝수여야 합니다.

maa-cli는 `ANDROID_HOME`, Android Studio 기본 디렉터리, `PATH` 순으로 `adb`와 `emulator`를 찾습니다. SDK를 다른 위치에 설치했다면 `sdk_path`로 SDK 디렉터리를 지정하세요. ModAVD는 루트 디렉터리 아래의 `sdk` 디렉터리를 지정합니다.

### ModAVD 컨트롤러

Android Emulator는 기본적으로 `ModAVD` 컨트롤러를 사용하며 [ModAVDExtras][modavd]로 화면 캡처와 터치를 가속합니다. 이 컨트롤러는 MaaCore 6.23.0 이상이 필요합니다. maa-cli가 ModAVDExtras를 자동으로 다운로드하며 실패하면 ADB를 사용합니다.

`GuestAngle`을 켠 상태에서 `ModAVD` 컨트롤러를 사용하면 에뮬레이터가 강제 종료되거나 검은 화면이 나타날 수 있습니다. 이때는 [ADB로 전환](#화면-캡처와-터치)하세요.

<details>
<summary>자동 다운로드 지원 플랫폼</summary>

- macOS Apple Silicon
- Windows x86-64
- Linux x86-64(glibc 2.34 이상)

그 외 플랫폼에서는 SDK 디렉터리와 같은 상위 디렉터리에 `extras` 디렉터리를 만들고 라이브러리 파일을 직접 넣을 수 있습니다.

</details>

<details>
<summary>그래픽 설정</summary>

`[device]`의 `gpu`는 에뮬레이터의 `-gpu` 인수에 해당하며 가상 기기의 렌더링 설정에 우선합니다. 기본값은 `host`(GPU 렌더링)입니다. 그래픽 카드나 드라이버가 지원하지 않으면 `software`로 바꾸세요.

`DISPLAY`가 설정되지 않은 Linux 환경에서는 `gpu`의 기본값이 `auto`입니다. 에뮬레이터가 소프트웨어 렌더링을 사용해 CPU 사용량이 늘 수 있습니다. Xvfb와 Mesa 드라이버를 설치한 뒤 다음 명령으로 GPU 렌더링을 시도해 보세요.

```bash
GALLIUM_DRIVER=zink xvfb-run -a maa startup
```

</details>

## 실물 기기 및 기타 Android 에뮬레이터

`adb`를 설치하고 기기의 ADB 디버깅을 켠 다음 실물 기기를 연결하거나 에뮬레이터를 실행하세요. `adb devices`에서 대상 기기의 상태가 `device`인지 확인하세요.

```toml
version = 2

[device]
type = "Generic"
```

온라인 기기가 하나라면 주소를 지정할 필요가 없습니다. 여러 대라면 [`address`](#연결-주소)로 대상 기기를 지정하세요.

에뮬레이터에 포함된 `adb`도 사용할 수 있습니다. `adb`가 `PATH`에 없다면 `[device]`의 `adb_path`로 경로를 지정하세요.

## 연결 주소

`MuMu`, `LDPlayer`, `Waydroid`는 maa-cli가 자동으로 주소를 가져오므로 `address`를 설정할 수 없습니다. 다른 유형에서 `address`를 생략하면 다음 기본값을 사용합니다.

| 유형 | 기본 주소 |
| --- | --- |
| `Generic` | 온라인 상태인 유일한 ADB 기기 |
| `AVD` | `avd_name`을 지정하면 `emulator-5554`, 아니면 온라인 상태인 유일한 ADB 기기 |
| `MuMuPro` | `127.0.0.1:16384` |
| `Androws` | `127.0.0.1:5555` |
| `PlayCover` | `127.0.0.1:1717` |

온라인 기기가 여러 대이거나 실제 주소가 기본값과 다르면 `[device]`의 `address`에 ADB 일련번호나 네트워크 주소를 입력하세요.

```toml
[device]
type = "Generic"
address = "127.0.0.1:5555"
```

`adb devices`로 연결된 기기의 일련번호를 확인하세요. 주요 에뮬레이터의 포트는 [MAA 연결 문서][emulator-ports]를 참고하세요.

maa-cli는 주소로 기기를 구분합니다. 한 기기에 주소가 여러 개라면 여러 작업이 동시에 같은 기기를 조작하지 않도록 모든 프로필에서 같은 주소를 사용하세요. 예를 들어 실물 기기에 USB와 네트워크 디버깅을 모두 연결했다면 둘 중 하나만 사용하세요.

## 에뮬레이터 시작과 종료

다음 에뮬레이터는 자동 시작과 종료를 지원합니다.

- Windows용 MuMu 플레이어와 LD플레이어
- Linux용 Waydroid
- `avd_name`을 지정한 Android Emulator

기본적으로 `maa startup`과 [사용자 지정 작업](06-tasks.md#게임-시작과-종료)은 게임을 실행하기 전에 에뮬레이터를 시작합니다. `[device]`의 `lifecycle`로 시작과 종료 방식을 조정할 수 있습니다.

| `lifecycle` | 게임 시작 시 에뮬레이터가 꺼져 있으면 | 작업 완료 후 게임을 종료하면 |
| --- | --- | --- |
| `"auto"`(기본값) | 에뮬레이터 시작 | 이번 실행에서 시작한 에뮬레이터만 종료 |
| `"keep"` | 에뮬레이터 시작 | 계속 실행 |
| `"manual"` | 오류 발생 | 계속 실행 |

`maa closedown`은 게임만 종료합니다. 앞서 `maa startup`으로 시작한 에뮬레이터도 종료하지 않습니다.

다음 명령으로 에뮬레이터를 직접 시작하거나 종료할 때는 `lifecycle`의 제한을 받지 않습니다.

```bash
maa device start
maa device stop
```

## 화면 캡처와 터치

`maa init`이 기기 유형에 맞게 화면 캡처 및 터치 방식을 선택하므로 보통 `[device.controller]`를 수정할 필요가 없습니다.

`MuMu`, `LDPlayer`, `AVD`는 기본적으로 ADB보다 화면 캡처가 빠른 전용 컨트롤러를 사용합니다. 화면 캡처나 터치에 문제가 있다면 ADB로 전환해 보세요.

```toml
[device.controller]
type = "ADB"
touch_mode = "MaaTouch"
```

`touch_mode`는 [`MaaTouch`, `MiniTouch`, `ADB`][touch-modes] 중 하나를 선택합니다. 기본값은 LD플레이어에서 `MiniTouch`, 그 외 기기에서 `MaaTouch`입니다.

<details>
<summary>기타 ADB 설정</summary>

- `adb_lite`: 기본값은 `false`입니다. `true`로 설정하면 MaaCore가 내장 ADB 클라이언트를 우선 사용합니다. 기기 검색 등에는 여전히 외부 `adb`가 필요합니다.
- `config`: MaaCore 연결 설정을 지정합니다. 값은 MaaCore 리소스 파일 `config.json`의 `configName`에 해당하며 기본적으로 기기와 운영체제에 따라 선택됩니다. `Generic`, `MuMuPro`, `Androws`, `Waydroid`만 지원합니다.

</details>

[emulator-ports]: https://maa.plus/docs/ko-kr/manual/connection.html#에뮬레이터-관련-문서-및-참조-포트
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/ko-kr/manual/connection.html#터치-모드
[playcover-doc]: https://maa.plus/docs/ko-kr/manual/device/macos.html#✅-playcover-제일-부드럽습니다-🚀
[waydroid-doc]: https://maa.plus/docs/ko-kr/manual/device/linux.html#✅-waydroid
