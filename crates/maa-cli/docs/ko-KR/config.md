# 설정

maa-cli의 설정은 세 부분으로 나뉩니다:

- **Profile**: 어떤 기기에서 실행할지. 게임 클라이언트, 연결 방식, 계정, 보고 설정을 포함합니다.
- **사용자 정의 작업**: 어떤 작업을 실행할지. 작업의 매개변수와 조건을 포함합니다.
- **`cli.toml`**: MaaCore, 리소스, maa-cli를 어떻게 설치하고 업데이트할지. 보통은 수정할 필요가 없습니다.

모두 설정 디렉터리에 있습니다. 경로는 `maa dir config`로 확인하고 환경 변수 `MAA_CONFIG_DIR`로 변경할 수 있습니다. 아래에서는 설정 디렉터리를 `$MAA_CONFIG_DIR`로 표시합니다:

| 경로 | 내용 |
| --- | --- |
| `profiles/` | [Profile](#profile). 기본적으로 `default`를 사용 |
| `tasks/` | [사용자 정의 작업](tasks.md). 파일 하나가 작업 하나 |
| `cli.toml` | [CLI 설정](cli-config.md) |
| `infrast/`, `copilot/`, `ssscopilot/` 등 | 사용자 정의 기반시설 계획, 자동지휘 파일 등 작업에서 사용하는 파일 |
| `resource/` | [사용자 정의 리소스](#사용자-정의-리소스) |

## 최소 설정

사용자 정의 작업을 실행하는 데는 파일 두 개만 있으면 됩니다. `profiles/default.toml`은 기기를 지정합니다:

```toml
version = 2

[device]
type = "MuMuPro"
```

`tasks/daily.yaml`은 실행할 작업을 나열합니다:

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
  - type: Mall
    params: { shopping: true }
  - type: Award
```

먼저 미리보기로 확인한 다음 실행합니다:

```bash
maa run daily --dry-run
maa run daily
```

## 파일 형식

모든 설정 파일은 TOML, YAML, JSON 형식으로 작성할 수 있으며 형식은 확장자로 결정됩니다. `daily.yaml`과 `daily.toml`처럼 확장자만 다른 파일을 함께 두지 마세요. maa-cli는 그중 하나만 읽습니다. 형식은 `maa convert`로 변환할 수 있습니다.

Profile과 작업 파일에는 `version = 2`가 있어야 합니다. `version`이 없는 파일은 이전 v1 형식이며 [마이그레이션](migration.md#v1-설정-마이그레이션)해야 합니다.

편집기는 [JSON Schema][schema-dir]로 설정 파일을 검사하고 자동 완성을 제공할 수 있습니다. TOML과 JSON 파일에서는 `$schema` 필드에 JSON Schema의 경로나 URL을 지정합니다. YAML 파일에서는 첫 줄에 주석 `# yaml-language-server: $schema=<경로 또는 URL>`을 작성합니다:

| 파일 | JSON Schema |
| --- | --- |
| Profile | [`v2/profile.schema.json`][profile-schema] |
| 작업 파일 | [`v2/task.schema.json`][task-schema] |
| `cli.toml` | [`cli.schema.json`][cli-schema] |

주석이 있는 전체 예시는 [예시 설정][example-config]을 참고하세요.

## Profile

Profile은 `$MAA_CONFIG_DIR/profiles` 디렉터리에 있습니다. 기본적으로 `default`를 사용하며, `-p <이름>`으로 다른 profile을 선택할 수 있습니다. 예를 들어 에뮬레이터마다 하나씩 만들 수 있습니다. `maa init`은 질문을 통해 profile을 만들고, `maa init --name <이름>`은 다른 이름의 profile을 만듭니다.

`version`과 `device` 외의 필드는 모두 생략할 수 있습니다.

### 기기

`[device]`의 `type`은 필수이며 조작할 기기를 지정합니다. `[device.controller]`에서 화면 캡처와 입력 방식을 선택합니다. 기본 설정을 사용하면 이 테이블 전체를 생략할 수 있습니다. 테이블을 작성할 때는 `type`이 필수입니다.

| `device.type` | 기기 | 기본 컨트롤러 | 추가로 선택 가능한 컨트롤러 |
| --- | --- | --- | --- |
| `Generic` | Android 에뮬레이터, 실제 기기 또는 전용 Wayland 디스플레이 | `ADB` | [`MaaFw`](#maafw) |
| `MuMuPro` | macOS의 MuMu Player Pro | `ADB` | — |
| `Androws` | Windows의 Tencent Androws | `ADB` | — |
| `MuMu` | MuMu (Windows) | `MuMu` | `ADB` |
| `LDPlayer` | LDPlayer (Windows) | `LDPlayer` | `ADB` |
| `AVD` | Android Emulator 또는 ModAVD | `ModAVD` | `ADB` |
| `PlayCover` | macOS의 PlayCover에서 실행하는 iOS 클라이언트 | `PlayTools` | — |
| `Waydroid` | Linux의 Waydroid | `ADB` | [`MaaFw`](#maafw) |

#### 에뮬레이터와 실제 기기

주소나 시리얼 번호로 ADB 기기에 연결하려면 `Generic`을 선택하세요. 온라인 기기가 하나뿐이면 `[device.controller]` 전체를 생략할 수 있습니다.

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "ADB"
address = "127.0.0.1:5555"
```

`MuMuPro`와 `Androws`는 에뮬레이터에 포함된 `adb`를 찾습니다. 기본 주소는 각각 `127.0.0.1:16384`와 `127.0.0.1:5555`입니다. 이 두 프리셋과 `Generic`의 ADB 설정은 `[device.controller]`에 작성합니다.

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `address` | 위 설명 참고 | [에뮬레이터 주소와 포트][emulator-ports] 또는 `emulator-5554`처럼 `adb devices`에 표시되는 시리얼 번호 |
| `adb_path` | `PATH`에 있거나 에뮬레이터에 포함된 `adb` | `adb` 실행 파일의 경로 |
| `touch_mode` | `MaaTouch` | [터치 모드][touch-modes]. `MiniTouch` 또는 `ADB`도 선택 가능 |
| `adb_lite` | `false` | 가능한 경우 MaaCore에 내장된 ADB 클라이언트 사용 |
| `config` | 기기와 시스템에 따라 자동 선택 | MaaCore 리소스의 `config.json`에 있는 `configName`. 보통 설정할 필요가 없음 |

#### MuMu / LDPlayer (Windows)

`maa init`은 Windows 레지스트리에서 설치 경로를 찾습니다. Enter 키를 눌러 감지된 경로를 사용하거나 다른 경로를 입력하세요.

```toml
version = 2

[device]
type = "MuMu"
path = 'C:\Program Files\Netease\MuMu'
index = 0
lifecycle = "auto"
```

`path`는 설치 폴더이고 `index`는 인스턴스 번호입니다(기본값 0). LDPlayer에서는 `type = "LDPlayer"`로 설정하고 `ldconsole.exe`가 있는 폴더를 `path`로 지정하세요. 로컬 ADB 디버깅을 켜세요.

MuMu와 LDPlayer에서는 `address`를 지정할 수 없습니다. MuMu의 ADB 주소는 MuMuManager에서 가져옵니다. LDPlayer는 `emulator-` 뒤에 `5554 + 2 × index`를 붙입니다. 예를 들어 1번 인스턴스는 `emulator-5556`을 사용합니다. LDPlayer 9와 14에서 번호가 같은 인스턴스는 같은 포트를 사용하므로 동시에 실행하지 마세요.

기본적으로 에뮬레이터와 이름이 같은 컨트롤러를 사용합니다. MaaCore는 에뮬레이터의 고속 캡처와 ADB를 비교해 더 빠른 방식을 선택합니다. 고속 캡처를 끄려면 `[device.controller]`에서 `type = "ADB"`로 설정하세요. 두 방식 모두 [Waydroid](#waydroid)와 같은 `lifecycle` 규칙에 따라 에뮬레이터를 시작하고 중지합니다.

두 컨트롤러 모두 `touch_mode`와 `adb_lite`만 옵션으로 설정할 수 있습니다. 기본 터치 모드는 LDPlayer가 `MiniTouch`, MuMu가 `MaaTouch`입니다. `MuMu` 컨트롤러에서만 `touch_mode = "MuMu"`로 네이티브 터치 입력을 사용할 수 있습니다. 다른 터치 모드에서도 고속 캡처를 사용할 수 있습니다.

#### Android Emulator

```toml
version = 2

[device]
type = "AVD"
avd_name = "demo"
```

다음 필드는 `[device]`에 작성합니다.

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `avd_name` | | 시작할 가상 기기. 이름은 `emulator -list-avds`로 확인할 수 있습니다. 생략하면 이미 실행 중인 에뮬레이터에 연결만 합니다 |
| `address` | `avd_name` 지정 시 `emulator-5554`, 생략 시 유일한 온라인 기기 | `emulator-` 뒤에 콘솔 포트. `avd_name`을 지정하면 이 포트로 시작합니다 |
| `lifecycle` | `auto` | 에뮬레이터를 시작하고 중지할지 여부. 값은 [Waydroid](#waydroid)와 같습니다. `avd_name`이 필요합니다 |
| `window` | `false` | maa-cli가 시작할 때 에뮬레이터 창을 표시할지 여부 |
| `gpu` | `host` | maa-cli가 시작할 때의 렌더링 방식으로, 에뮬레이터의 `-gpu` 옵션에 전달됩니다. `host`는 그래픽 카드를 사용합니다. 그래픽 카드나 드라이버가 지원하지 않으면 `software`를 사용하세요. `DISPLAY`가 없는 Linux에서는 기본값이 `auto`입니다. 가상 기기 자체의 설정보다 우선합니다 |
| `sdk_path` | 자동 감지 | Android SDK 디렉터리. 기본적으로 `ANDROID_HOME`, Android Studio의 기본 디렉터리, `PATH`의 `adb`와 `emulator` 순으로 사용합니다. ModAVD에서는 루트 디렉터리의 `sdk`를 지정합니다 |

`maa device start`와 `maa device stop`으로도 `avd_name`을 지정한 에뮬레이터를 시작하고 중지할 수 있습니다.

`window`와 `gpu`에도 `avd_name`이 필요합니다. 에뮬레이터가 이미 실행 중이면 maa-cli는 그대로 사용합니다. 게임에 처음 로그인할 때처럼 창이 필요하면 먼저 직접 에뮬레이터를 시작하세요.

데스크톱 환경이 없는 Linux에서 `auto`는 소프트웨어 렌더링을 사용하므로 CPU 사용량이 높습니다. 그래픽 카드를 사용하려면 `GALLIUM_DRIVER=zink xvfb-run -a`로 maa를 실행하세요. Xvfb와 그래픽 카드용 Mesa 드라이버가 필요합니다.

기본 컨트롤러인 `ModAVD`는 `adb_lite`만 옵션으로 받으며 터치 입력은 자동으로 처리합니다. maa-cli는 먼저 Android SDK 상위 디렉터리의 `extras/`에서 ModAVD에 포함된 [ModAVDExtras][modavd]를 찾습니다. MaaCore(v6.23.0 이상)는 이 라이브러리로 에뮬레이터 화면을 직접 읽고 콘솔을 통해 터치합니다.

Apple Silicon Mac, Windows x86-64, Linux x86-64(glibc 2.34 이상)에서는 내장 라이브러리를 찾지 못하면 maa-cli가 데이터 디렉터리(`maa dir data`) 아래의 `modavd/v1.0.2/extras/`를 사용합니다. 처음 필요할 때 라이브러리를 다운로드하고 SHA-256을 검증합니다. 다운로드나 검증에 실패하면 경고를 표시하고 더 느린 ADB 방식으로 화면을 캡처하며 다음 실행 시 다시 시도합니다. 다른 플랫폼이나 `--dry-run`에서는 다운로드하지 않습니다.

`GuestAngle`이 켜져 있으면 이 라이브러리 때문에 에뮬레이터가 비정상 종료되거나 스크린샷이 검게 나올 수 있습니다. profile에 다음 설정을 추가하면 라이브러리 검색과 다운로드를 모두 건너뛰고 일반 ADB를 사용합니다. 이때는 컨트롤러 옵션으로 `touch_mode`와 `adb_lite`만 설정할 수 있습니다.

```toml
[device.controller]
type = "ADB"
```

#### PlayCover

먼저 [PlayCover 문서][playcover-doc]에 따라 게임을 설치하고 MaaTools를 활성화해야 합니다. 포트는 게임 창의 제목 표시줄에 표시됩니다.

```toml
version = 2

[device]
type = "PlayCover"

[device.controller]
type = "PlayTools"
address = "127.0.0.1:1717" # 기본값
screencap_mode = "Default" # 스크린샷 방식. "Default", "BGR", "SCK" 중 하나
```

`SCK`는 macOS의 ScreenCaptureKit을 사용합니다. `maa startup`과 [게임을 시작하는](tasks.md#게임-시작과-종료) 사용자 정의 작업은 게임을 자동으로 엽니다. 다른 작업은 게임이 이미 열려 있어야 합니다.

#### Waydroid

먼저 [Waydroid 문서][waydroid-doc]에 따라 설치하고 해상도를 설정해야 합니다.

```toml
version = 2

[device]
type = "Waydroid"
lifecycle = "auto"
```

Waydroid는 주소를 자동으로 가져오므로 `address`를 지정할 수 없습니다. `adb_path`가 필요하면 `[device]`에 작성하세요. 기본 컨트롤러인 `ADB`는 `[device.controller]`에서 `config`, `touch_mode`, `adb_lite`를 설정할 수 있습니다.

`maa startup`과 [게임을 시작하는](tasks.md#게임-시작과-종료) 사용자 정의 작업은 Waydroid를 자동으로 시작할 수 있습니다. 다른 작업은 Waydroid가 이미 실행 중이어야 합니다. `lifecycle`은 시작하고 중지할지를 지정합니다:

| `lifecycle` | Waydroid가 실행 중이 아닐 때 | 작업 파일이 게임을 종료할 때 |
| --- | --- | --- |
| `auto`(기본값) | 시작 | 이번 실행에서 시작했으면 Waydroid를 중지하고, 그렇지 않으면 게임만 종료 |
| `keep` | 시작 | 게임만 종료 |
| `manual` | 오류 | 게임만 종료 |

`maa device start`와 `maa device stop`으로 `lifecycle`과 관계없이 Waydroid를 직접 시작하고 중지할 수 있습니다. Waydroid를 중지하면 게임도 종료됩니다.

#### MaaFw

##### Linux

화면 캡처와 입력은 기본적으로 `Wlr`를 사용합니다. 화면 출력 전체를 조작하므로 호스트 데스크톱에 의도치 않은 입력을 보낼 수 있습니다. **`Wlr`는 격리된 전용 디스플레이에서만 사용하세요.**

`Generic`은 `WAYLAND_DISPLAY`를 사용하며 `wayland_display`로 Wayland 소켓을 직접 지정할 수도 있습니다. `target_is_pc`의 기본값은 `false`입니다. 게임을 직접 시작하고 종료하며 [작업 파일](tasks.md#게임-시작과-종료)에서 `start_game`과 `close_game`을 모두 `false`로 설정하세요.

`Waydroid`에서는 Waydroid 세션과 같은 소켓을 사용해야 합니다. `target_is_pc`는 `false`로 고정되며 게임 시작과 종료에는 계속 `adb`를 사용합니다.

다음 예시에서는 화면 캡처에 `PipeWire`를, 입력에 `UInput`을 사용합니다. 소켓 이름, 노드 ID, 해상도를 실제 값으로 바꾸세요.

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "MaaFw"
control_unit = "Linux"
wayland_display = "wayland-maa"

[device.controller.screencap]
type = "PipeWire"
node_id = 42

[device.controller.input]
type = "UInput"
width = 1280
height = 720
```

`PipeWire`의 `node_id`와 `UInput`의 `width`, `height`는 모두 양의 정수여야 합니다. `UInput`의 `device_path` 기본값은 `/dev/uinput`입니다. `Libei`를 사용하려면 `[device.controller.input]`의 내용을 `type = "Libei"`와 `socket_path`로 바꾸고 입력 소켓의 경로를 지정하세요.

##### AndroidNative

`AndroidNative`는 `Generic`에서만 선택할 수 있으며 Android 실행 환경이 필요합니다. `library_path`와 `screen_resolution`은 필수입니다. `display_id`의 기본값은 `0`이고 `force_stop`의 기본값은 `false`입니다.

```toml
version = 2

[device]
type = "Generic"

[device.controller]
type = "MaaFw"
control_unit = "AndroidNative"
library_path = "/path/to/library"
screen_resolution = { width = 1280, height = 720 }
```

### 클라이언트

`client_type`은 게임 클라이언트를 지정하며 기본값은 중국 공식 서버입니다:

```toml
version = 2
client_type = "YoStarKR"

[device]
type = "Generic"
```

| `client_type` | 클라이언트 | 시간대 | 계정 전환 | 보고 |
| --- | --- | --- | --- | --- |
| `Official` | 중국 공식 서버 | UTC+8 | 지원 | 지원 |
| `Bilibili` | 중국 Bilibili 서버 | UTC+8 | 지원 | 지원 |
| `txwy` | 중국어 번체 서버 | UTC+8 | 지원 | 지원하지 않음 |
| `YoStarEN` | 글로벌 서버 | UTC-7 | 지원하지 않음 | 지원 |
| `YoStarJP` | 일본 서버 | UTC+9 | 지원하지 않음 | 지원 |
| `YoStarKR` | 한국 서버 | UTC+9 | 지원 | 지원 |

### 계정

`account`는 게임을 시작할 때 로그인할 계정을 지정합니다. 설정하지 않으면 게임에 현재 로그인된 계정을 사용합니다:

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

기기에서 로그인한 적이 있는 계정으로만 전환할 수 있습니다. `account`는 전화번호의 마지막 네 자리처럼 계정 이름의 일부이며, 여러 계정과 일치하면 안 됩니다. 숫자만 있어도 따옴표가 필요합니다.

여러 계정에 차례대로 로그인하려면 작업 파일에서 [`sessions`](tasks.md#여러-계정)를 사용하세요.

### 보고

전투의 드롭과 공개모집 결과를 [펭귄 물류(Penguin Statistics)](https://penguin-stats.io)와 [Yituliu](https://ark.yituliu.cn)에 보고합니다. 기본적으로는 보고하지 않습니다:

```toml
version = 2

[device]
type = "MuMuPro"

[report.penguin]
enable = true
id = "12345678" # 사용자 ID. 생략하면 익명으로 보고

[report.yituliu]
enable = true
```

### 기타 옵션

```toml
version = 2

[device]
type = "MuMuPro"

[behavior]
auto_reconnect = "once"
deployment_with_pause = false

[advanced]
inference_engine = "cpu"
user_resource = false
```

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `behavior.auto_reconnect` | `"once"` | 게임 연결이 끊어진 후 다시 로그인하여 작업을 계속할지 여부. `"never"`(안 함), `"once"`(계정마다 최대 한 번), `"always"`(항상) 중 하나 |
| `behavior.deployment_with_pause` | `false` | 자동지휘, 보안 파견, 통합 전략에서 오퍼레이터를 배치할 때 게임을 일시 정지할지 여부 |
| `advanced.inference_engine` | `"cpu"` | 문자 인식에 사용할 장치. `"cpu"` 또는 `"webgpu:0"` 같은 GPU이며, 숫자는 GPU의 번호. Windows에서는 `"0"`처럼 번호만 쓸 수도 있으며, 이때 DirectML을 사용 |
| `advanced.user_resource` | `false` | [사용자 정의 리소스](#사용자-정의-리소스)를 불러올지 여부 |

이번 실행에서 게임에 로그인한 경우에만 연결이 끊어진 후 다시 로그인할 수 있습니다. 따라서 `maa startup`을 제외한 사전 정의 작업과 `start_game: false`인 사용자 정의 작업은 다시 로그인하지 않습니다.

### 사용자 정의 리소스

`$MAA_CONFIG_DIR/resource`의 파일은 MaaCore에 포함된 같은 이름의 리소스를 덮어씁니다. 인식과 클릭 동작을 수정할 때 사용할 수 있습니다. 사용하려면 `advanced.user_resource`를 `true`로 설정하거나 명령줄 옵션 `--user-resource`를 추가합니다.

[emulator-ports]: https://maa.plus/docs/ko-kr/manual/connection.html#포트-번호-입력
[modavd]: https://github.com/ModAVD/ModAVDExtras/releases
[touch-modes]: https://maa.plus/docs/ko-kr/manual/connection.html#터치-모드
[playcover-doc]: https://maa.plus/docs/ko-kr/manual/device/macos.html#✅-playcover-제일-부드럽습니다-🚀
[waydroid-doc]: https://maa.plus/docs/ko-kr/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[schema-dir]: ../../schemas/
[profile-schema]: ../../schemas/v2/profile.schema.json
[task-schema]: ../../schemas/v2/task.schema.json
[cli-schema]: ../../schemas/cli.schema.json
