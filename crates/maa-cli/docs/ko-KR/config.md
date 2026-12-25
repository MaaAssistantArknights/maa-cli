# 설정

## 설정 경로

maa-cli의 설정 파일은 설정 디렉터리에 있습니다. 경로는 `maa dir config`로 확인할 수 있으며, 환경 변수 `MAA_CONFIG_DIR`로 변경할 수 있습니다. 아래에서는 설정 디렉터리를 `$MAA_CONFIG_DIR`로 표시합니다. 주요 내용은 다음과 같습니다:

| 경로 | 내용 |
| --- | --- |
| `profiles/` | [Profile](#profile): 게임 클라이언트, 연결 방식, 보고 설정 |
| `tasks/` | [사용자 정의 작업](#사용자-정의-작업) |
| `cli.toml` | [CLI 관련 설정](#cli-관련-설정): MaaCore, 리소스, maa-cli의 업데이트 방식 등 |
| `infrast/`, `copilot/`, `ssscopilot/` 등 | 사용자 정의 기반시설 계획이나 작전 파일 등 작업이 사용하는 파일 |
| `resource/` | 사용자 정의 MaaCore 리소스 |

모든 설정 파일은 TOML, YAML 또는 JSON 형식을 사용할 수 있으며, 형식은 확장자로 결정됩니다. 아래 예시에서는 profile에 TOML, 작업 파일에 YAML을 사용합니다. `maa convert`로 파일 형식을 변환할 수 있습니다.

Profile과 작업 파일에는 `version = 2`가 필요합니다. `version`이 없는 파일은 이전 v1 형식이며, 이에 대한 설명은 [0.7.9 문서][v1-doc]를 참고하세요. v1 형식의 파일은 아직 `maa run`으로 실행할 수 있지만 0.9부터는 지원하지 않습니다. 변환 방법은 [v1 설정 마이그레이션](usage.md#v1-설정-마이그레이션)을 참고하세요.

## Profile

Profile은 기기 한 대와 그 안의 게임 클라이언트를 나타내며, `$MAA_CONFIG_DIR/profiles` 디렉터리에 있습니다. `-p` 또는 `--profile` 옵션으로 profile 이름을 지정하며, 지정하지 않으면 `default`를 사용합니다. `maa init`으로 profile을 대화형으로 만들 수 있습니다.

Profile에는 최소한 버전과 연결 방식이 필요합니다:

```toml
version = 2

[connection]
type = "MuMuPro"
```

연결 방식이 `ADB`일 때 모든 필드는 다음과 같습니다:

```toml
version = 2
client_type = "Official" # 게임 클라이언트, 기본값은 "Official"
account = "1234"         # 로그인할 계정, 선택 사항

[connection]
type = "ADB"               # 연결 방식
address = "127.0.0.1:5555" # 기기 주소
adb_path = "adb"           # adb 실행 파일 경로
touch_mode = "MaaTouch"    # 터치 모드, 기본값은 "MaaTouch"
adb_lite = false           # ADB Lite 사용 여부, 기본값은 false
config = "General"         # MaaCore 연결 설정, 보통 필요하지 않음

[behavior]
auto_reconnect = "once"       # 게임 연결이 끊긴 후 다시 로그인할지 여부, 기본값은 "once"
deployment_with_pause = false # 오퍼레이터 배치 중 일시 정지 여부, 기본값은 false

[advanced]
inference_engine = "cpu" # 문자 인식에 사용할 장치, 기본값은 CPU
user_resource = false    # 사용자 정의 리소스를 불러올지 여부, 기본값은 false

[report.penguin] # 펭귄 물류에 보고
enable = true
id = "12345678"  # 사용자 ID, 선택 사항

[report.yituliu] # Yituliu에 보고
enable = true
id = "12345678"  # 사용자 ID, 선택 사항
```

### 클라이언트와 계정

`client_type`은 MaaCore가 불러올 리소스, 보고에 사용할 서버, [조건](#작업-조건)의 게임 시간을 결정합니다:

| `client_type` | 클라이언트 | 서버 시간대 | 계정 전환 | 보고 |
| --- | --- | --- | --- | --- |
| `Official` | 중국 공식 서버 | UTC+8 | 지원 | 지원 |
| `Bilibili` | 중국 Bilibili 서버 | UTC+8 | 지원 | 지원 |
| `txwy` | 중국어 번체 서버 | UTC+8 | 지원 | 미지원 |
| `YoStarEN` | 글로벌 서버 | UTC-7 | 미지원 | 지원 |
| `YoStarJP` | 일본 서버 | UTC+9 | 미지원 | 지원 |
| `YoStarKR` | 한국 서버 | UTC+9 | 지원 | 지원 |

`account`를 설정하면 게임을 시작할 때 해당 계정으로 전환합니다. 설정하지 않으면 게임에 현재 로그인된 계정을 사용합니다. `account`는 전화번호 뒤 네 자리처럼 로그인 이름의 일부이며, 기기에 로그인된 모든 계정 중 정확히 하나와 일치해야 합니다. 기기에서 로그인한 적이 있는 계정으로만 전환할 수 있습니다. 계정은 문자열이므로 숫자로만 이루어져 있어도 따옴표가 필요합니다.

### 연결 방식

`connection.type`으로 연결 방식을 지정합니다:

| `type` | 기기 | `address`의 기본값 |
| --- | --- | --- |
| `ADB` | ADB로 연결할 수 있는 모든 기기 | 유일하게 온라인인 기기 |
| `MuMuPro` | macOS의 MuMu Player Pro | `127.0.0.1:16384` |
| `Androws` | Windows의 Tencent Androws | `127.0.0.1:5555` |
| `Waydroid` | Linux의 Waydroid | 실행할 때 자동으로 가져오며 설정할 수 없음 |
| `PlayCover` | macOS에서 PlayCover로 실행하는 iOS 클라이언트 | `127.0.0.1:1717` |

`PlayCover`를 제외한 연결 방식은 모두 ADB로 기기에 연결하며 다음 필드를 사용할 수 있습니다:

- `address`: `127.0.0.1:5555`나 `emulator-5554` 같은 기기의 주소 또는 일련번호입니다. 자주 쓰는 에뮬레이터의 포트 번호는 [에뮬레이터 포트][emulator-ports]를 참고하세요. 연결 방식이 `ADB`이면 온라인 기기가 정확히 한 대일 때 생략할 수 있습니다. 명령줄 옵션 `-a` 또는 `--addr`가 우선합니다.
- `adb_path`: `adb` 실행 파일의 경로입니다. `MuMuPro`와 `Androws`는 기본적으로 에뮬레이터에 포함된 `adb`를 사용하고, 나머지는 환경 변수 `PATH`의 `adb`를 사용합니다.
- `touch_mode`: `MaaTouch`, `MiniTouch`, `ADB`, `MaaFwAdb` 중 하나입니다. 차이점은 [터치 모드][touch-modes]를 참고하세요. `MaaFwAdb`는 MaaFramework의 ADB 컨트롤러를 사용합니다.
- `adb_lite`: `adb` 실행 파일 대신 MaaCore에 내장된 ADB 클라이언트를 사용할지 여부입니다.
- `config`: MaaCore의 연결 설정으로, MaaCore 리소스의 `config.json`에 있는 `configName`입니다. `Waydroid`와 `Androws`에는 각각의 기본값이 있습니다. 나머지의 기본값은 Linux에서 `CompatPOSIXShell`, macOS에서 `CompatMac`, Windows에서 `General`입니다.

#### Waydroid

maa-cli는 Waydroid 세션을 시작하고 중지할 수 있으며, `lifecycle`로 관리 방식을 지정합니다:

```toml
[connection]
type = "Waydroid"
lifecycle = "auto"
```

| `lifecycle` | Waydroid가 실행 중이 아닐 때 | 작업 파일에 `close_game: true`가 있을 때 |
| --- | --- | --- |
| `auto`(기본값) | 시작 | 이번 실행에서 시작했으면 Waydroid를 중지하고, 아니면 게임만 종료 |
| `managed` | 시작 | Waydroid를 중지 |
| `keep` | 시작 | 게임만 종료 |
| `manual` | 오류 | 게임만 종료 |

`close_game`이 `false`이면 게임과 Waydroid가 모두 계속 실행됩니다. `maa startup`을 제외한 [사전 정의 작업](usage.md#사전-정의-작업)은 Waydroid를 시작하지 않습니다. Waydroid의 설치와 설정은 [Waydroid 문서][waydroid-doc]를 참고하세요.

#### PlayCover

```toml
[connection]
type = "PlayCover"
address = "127.0.0.1:1717" # MaaTools 주소, 게임 창의 제목 표시줄에 표시됨
screencap_mode = "Default" # 스크린샷 방식, 기본값은 "Default"
```

사용자 정의 작업을 실행할 때 게임이 실행 중이 아니면 maa-cli가 자동으로 게임을 엽니다. `screencap_mode`는 `Default`, `BGR`, `SCK` 중 하나이며, `SCK`는 macOS의 ScreenCaptureKit을 사용합니다. PlayCover의 설치와 설정은 [PlayCover 문서][playcover-doc]를 참고하세요.

### 기타 옵션

- `behavior.auto_reconnect`: 게임과 서버의 연결이 끊긴 후 다시 로그인하여 작업을 계속할지 여부입니다. `never`(안 함), `once`(계정마다 최대 한 번), `always`(항상) 중 하나입니다. 이번 실행에서 게임에 로그인한 경우, 즉 `start_game`이 `true`이거나 작업에 `StartUp`이 있는 경우에만 다시 로그인할 수 있습니다. 명령줄 옵션 `--no-auto-reconnect`는 `never`와 같습니다.
- `behavior.deployment_with_pause`: 자동 지휘, 보안 파견, 통합 전략에서 오퍼레이터를 배치하는 동안 게임을 일시 정지할지 여부입니다.
- `advanced.inference_engine`: `cpu` 또는 `webgpu:0` 같은 GPU이며, 숫자는 GPU의 번호입니다. Windows에서는 `"0"`처럼 번호만 쓸 수도 있으며, 이때는 DirectML을 사용합니다.
- `advanced.user_resource`: `$MAA_CONFIG_DIR/resource`의 리소스를 불러올지 여부입니다. 이름이 같은 MaaCore 리소스보다 우선합니다. 명령줄 옵션 `--user-resource`로 일시적으로 켤 수 있습니다.

### 보고

`report.penguin`과 `report.yituliu`는 전투의 드롭과 공개모집 결과를 각각 펭귄 물류(Penguin Statistics)와 Yituliu에 보고합니다. `enable`을 `true`로 설정하지 않으면 보고하지 않습니다. `id`가 없으면 익명으로 보고합니다.

## 사용자 정의 작업

사용자 정의 작업은 `$MAA_CONFIG_DIR/tasks` 디렉터리에 있는 파일입니다. `maa run <task>`로 실행하며, `<task>`는 확장자를 제외한 파일 이름입니다.

### 기본 구조

```yaml
version: 2
start_game: true  # 작업 전에 게임을 시작하고 로그인할지 여부, 기본값은 true
close_game: false # 모든 작업 후에 게임을 종료할지 여부, 기본값은 false

tasks:
  - type: Fight      # 작업 유형
    name: 1-7 반복   # 작업 이름, 선택 사항, 기본값은 작업 유형
    params:          # 작업의 매개변수
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [모집 허가증, 용문폐]
  - type: Award
```

`tasks`의 작업은 순서대로 실행됩니다. 작업 유형과 매개변수는 [MAA 통합 문서][task-types]를 참고하세요. 그 밖의 규칙은 다음과 같습니다:

- 클라이언트, 계정, 보고는 profile이 결정합니다. 따라서 `client_type`, `account_name`, `server`, `report_to_penguin`, `penguin_id`, `report_to_yituliu`, `yituliu_id`는 작업의 매개변수에 쓸 수 없습니다.
- 매개변수 값의 유형이 잘못되면 오류가 발생합니다. 알 수 없는 매개변수는 경고만 표시하고 그대로 MaaCore에 전달합니다.
- 매개변수 `enable`이 `false`인 작업은 건너뜁니다.
- 매개변수 `filename`이 상대 경로이면, `$MAA_CONFIG_DIR`에서 작업 유형을 소문자로 쓴 이름의 하위 디렉터리를 기준으로 합니다. 예를 들어 사용자 정의 기반시설 계획 파일은 `$MAA_CONFIG_DIR/infrast`, 보안 파견 작전 파일은 `$MAA_CONFIG_DIR/ssscopilot`가 기준입니다. 이 파일들은 MaaCore가 읽으므로 JSON 형식이어야 합니다.

### 게임 시작과 종료

`start_game`이 `true`이면 첫 작업 전에 게임을 시작하고 profile의 계정으로 전환합니다. `close_game`이 `true`이면 모든 작업 후에 게임을 종료합니다. 모든 작업을 건너뛰면 게임을 시작하지 않습니다.

게임을 시작하거나 종료할 시점을 직접 정하려면 해당 옵션을 `false`로 설정하고 `tasks`에 `StartUp` 또는 `CloseDown` 작업을 추가하세요. `start_game`이 `false`이고 `StartUp` 작업도 없으면 다른 작업은 현재 게임을 그대로 사용하며 계정을 전환하지 않습니다.

### 작업 조건

작업의 `if` 필드는 그 작업을 실행할 조건입니다. 예를 들어 다음 작업은 매일 16:00부터 24:00까지만 실행됩니다:

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

다음 조건을 사용할 수 있습니다:

| 조건 | 예시 |
| --- | --- |
| 특정 요일 | `weekdays: [Mon, Wed, Fri]` |
| 임의의 주기 중 특정한 날 | `{ divisor: 3, remainder: 1 }` |
| 하루 중 시간대 | `{ time_from: "16:00", time_until: "23:00" }` |
| 날짜 범위 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| 사이드 스토리가 열려 있는지 여부 | `on_side_story: true` |
| 모든 조건을 만족 | `all: [{ weekdays: [Mon] }, { on_side_story: false }]` |
| 하나 이상의 조건을 만족 | `any: [{ weekdays: [Mon] }, { on_side_story: true }]` |
| 조건을 만족하지 않음 | `not: { weekdays: [Sat, Sun] }` |

- 하나의 조건에는 이 중 한 가지만 쓸 수 있습니다. 여러 조건을 조합하려면 `all` 또는 `any`를 사용하세요.
- 시간대와 날짜 범위는 시작 시각을 포함하고 종료 시각은 포함하지 않으며, 둘 중 하나는 생략할 수 있습니다. 시간대는 기본적으로 00:00에 시작하고 24:00에 끝납니다. `time_from`이 `time_until`보다 늦으면 시간대가 자정을 넘깁니다.
- `divisor`는 주기의 일수이고, `remainder`는 그날의 번호를 `divisor`로 나눈 나머지이며 기본값은 0입니다. 0001-01-01의 번호는 1입니다. 그날의 나머지는 `maa remainder <divisor> --timezone=<timezone>`으로 확인할 수 있습니다. 게임 시간을 사용할 때 `<timezone>`은 `Official`, `Bilibili`, `txwy`에서 4, `YoStarJP`, `YoStarKR`에서 5, `YoStarEN`에서 -11입니다.
- `on_side_story`는 리소스 핫 업데이트로 내려받은 이벤트 정보를 사용합니다. 현재 열려 있는 이벤트는 `maa activity`로 확인할 수 있습니다. 이벤트 정보가 없으면 오류가 발생하며, 이때는 `maa hot-update`를 실행해야 합니다.

**시간대**: 기본적으로 게임 시간, 즉 클라이언트에 해당하는 서버의 시간을 사용하며 하루는 04:00에 시작합니다. 예를 들어 화요일 03:00은 아직 월요일에 속합니다. 날짜와 시간 조건에는 `timezone`으로 다른 시간대를 지정할 수 있습니다. 값은 현지 시간대를 나타내는 `Local` 또는 UTC와의 시차이며, `{ weekdays: [Tue], timezone: 8 }`처럼 씁니다. 이때 하루는 00:00에 시작합니다.

모든 조건은 실행을 시작한 시각을 기준으로 판단하며, 작업을 실행하는 동안 다시 판단하지 않습니다.

### 조건에 따른 매개변수 변경

조건에 따라 다른 매개변수를 사용하려면 `overrides`를 사용하세요:

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      # 사이드 스토리가 열려 있으면 현재 또는 마지막 스테이지를 반복
      - if: { on_side_story: true }
        params: { stage: "" }
      # 그 밖의 화요일, 목요일, 토요일에는 CE-6을 반복
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
```

기본적으로 조건을 만족하는 첫 번째 항목만 적용되며, 그 매개변수가 작업의 매개변수에 병합됩니다. `drops` 같은 객체는 재귀적으로 병합되고, 배열을 포함한 다른 값은 교체됩니다. 조건을 만족하는 항목이 없으면 작업은 원래 매개변수로 실행됩니다. 작업을 건너뛰려면 작업의 `if`를 사용하세요.

`override_strategy`를 `merge`(기본값은 `first`)로 설정하면 조건을 만족하는 모든 항목이 순서대로 적용되며, 뒤의 매개변수가 앞의 매개변수를 덮어씁니다. 다음 예시는 주말에 하루 안에 만료되는 이성 회복제를 사용하며, 토요일에는 CE-6, 일요일에는 1-7을 반복합니다:

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
      # medicine은 사용 개수를, medicine_expire_days는 만료까지 남은 일수를 제한
      - if: { weekdays: [Sat, Sun] }
        params: { medicine: 1000, medicine_expire_days: 1 }
```

maa-cli는 사용자 정의 기반시설 계획에 적힌 시간대를 읽지 않으므로 조건으로 `plan_index`를 선택해야 합니다. 다음 예시는 이틀마다 여섯 번 교대합니다:

```yaml
version: 2
tasks:
  - type: Infrast
    name: 기반시설 교대(2일 6교대)
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # `$MAA_CONFIG_DIR/infrast`에 있는 파일
    overrides:
      # 첫째 날 04:00 - 12:00, 12:00 - 20:00, 20:00 - 04:00
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 2 }
      # 둘째 날
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 5 }
```

게임 시간에서는 하루가 04:00에 시작하므로 20:00부터 다음 날 04:00까지의 교대는 같은 날에 속합니다.

### 사용자 입력

스테이지처럼 실행할 때 입력하려는 매개변수는 `inputs`에 씁니다:

```yaml
version: 2
tasks:
  - type: Fight
    params: { series: 0 }
    inputs:
      # 스테이지 선택
      stage:
        id: stage                    # 미리 답할 때 사용하는 ID, 선택 사항
        description: 반복할 스테이지 # 설명, 선택 사항, 기본값은 매개변수 이름
        options:                     # 선택지, 값만 쓰거나 값과 설명을 함께 씀
          - "1-7"
          - { value: CE-6, description: 용문폐 }
        default_index: 1             # 기본 선택지의 번호, 1부터 시작, 선택 사항
        allow_custom: true           # 다른 값의 입력을 허용할지 여부, 기본값은 false
      # 정수 입력
      medicine:
        id: medicine
        type: int                    # 값의 유형: bool, int, float, string
        default: 0                   # 기본값, 선택 사항
```

- 키는 매개변수 이름입니다. 같은 매개변수를 `params`와 `inputs`에 함께 쓸 수 없습니다.
- `default` 또는 `options`에서 유추할 수 있으면 `type`을 생략할 수 있습니다. 배열과 객체는 입력할 수 없습니다.
- 아무것도 입력하지 않고 Enter 키를 누르면 기본값을 사용하며, 기본값이 없으면 다시 입력을 요청합니다. `--batch` 옵션을 사용하거나 터미널에서 실행하지 않으면 입력을 요청하지 않고 기본값을 사용하며, 기본값이 없으면 오류가 발생합니다.
- `id`가 있는 입력에는 `maa run daily -S stage=1-7 -S medicine=3`처럼 미리 답할 수 있습니다.

`overrides`의 항목에도 `inputs`를 쓸 수 있으며, 변경할 필드만 쓰면 됩니다. 항목의 `params`에 쓴 매개변수는 더 이상 입력을 요청하지 않습니다:

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # 사이드 스토리가 열려 있으면 스테이지를 선택하지 않음
      - if: { on_side_story: true }
        params: { stage: "" }
      # 일요일에는 기본적으로 이성 회복제 5개를 사용
      - if: { weekdays: [Sun] }
        inputs: { medicine: { default: 5 } }
```

### 여러 계정

`sessions`에는 여러 계정을 나열하며, 계정은 순서대로 로그인하여 작업을 실행합니다:

```yaml
version: 2
close_game: true

tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }

sessions:
  - account: "1234"
  # id로 입력에 미리 답하기
  - account: "5678"
    set: { stage: CE-6, medicine: 3 }
  # 별도의 작업 사용
  - account: "9012"
    tasks:
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- `tasks`가 있는 계정은 자신의 작업을, 나머지 계정은 최상위 `tasks`를 실행합니다. 모든 계정에 `tasks`가 있으면 최상위 `tasks`를 생략할 수 있습니다.
- 명령줄 옵션 `-S`는 모든 계정에 적용되며 `set`보다 우선합니다. 미리 답하지 않은 입력은 계정마다 따로 요청합니다.
- 모든 계정은 같은 profile을 사용하지만 그 안의 `account`는 사용하지 않습니다. `Official`과 `Bilibili`처럼 클라이언트가 다르면 서로 다른 profile로 따로 실행해야 합니다.
- 모든 작업을 건너뛰는 계정에는 로그인하지 않습니다. 로그인에 실패하면 그 계정의 작업을 건너뛰고 다음 계정으로 넘어갑니다.
- `start_game`이 `false`이면 각 계정에서 처음 실행하는 작업은 `StartUp`이어야 합니다.

## CLI 관련 설정

CLI 관련 설정은 `$MAA_CONFIG_DIR/cli.toml`에 있어야 합니다. 현재 포함된 설정은 다음과 같습니다:

```toml
# MaaCore 설치 및 업데이트 관련 설정
[core]
channel = "Stable" # 업데이트 채널, 가능한 값은 "Alpha", "Beta", "Stable", 기본값은 "Stable"
test_time = 0    # 미러 속도를 테스트할 시간, 0은 테스트하지 않음을 의미, 기본값은 3
# MaaCore 최신 버전을 조회하는 API 주소, 비워두면 기본 주소를 사용
api_url = "https://github.com/MaaAssistantArknights/MaaRelease/raw/main/MaaAssistantArknights/api/version/"

# MaaCore의 관련 구성 요소를 설치할지 여부를 설정, 분리 설치는 버전 불일치 문제를 야기할 수 있어 권장되지 않음. 이 옵션은 미래 버전에서 제거될 수 있음.
[core.components]
library = true  # MaaCore 라이브러리를 설치할지 여부, 기본값은 true
resource = true # MaaCore 리소스를 설치할지 여부, 기본값은 true

# CLI 업데이트 관련 설정
[cli]
channel = "Stable" # 업데이트 채널, 가능한 값은 "Nightly", "Beta", "Stable", 기본값은 "Stable"
# maa-cli 최신 버전을 조회하는 API 주소, 비워두면 기본 주소를 사용
api_url = "https://github.com/MaaAssistantArknights/maa-cli/raw/version/"
# 사전 컴파일된 바이너리 파일의 다운로드 주소, 비워두면 기본 주소를 사용
download_url = "https://github.com/MaaAssistantArknights/maa-cli/releases/download/"

# maa-cli의 관련 구성 요소를 설치할지 여부를 설정
[cli.components]
binary = true # maa-cli 바이너리 파일을 설치할지 여부, 기본값은 true

# 리소스 핫 업데이트 관련 설정
[resource]
auto_update = true  # 각 작업 실행 시 리소스를 자동 업데이트할지 여부, 기본값은 false
warn_on_update_failure = true # 업데이트 실패 시 오류를 바로 보고하지 않고 경고를 발행할지 여부
backend = "git" # 리소스 핫 업데이트 백엔드, 가능한 값은 "git"(설치된 `git` 명령어) 또는 "gix"(내장 구현), 기본값은 "git"

[resource.remote]
branch = "main" # 원격 저장소의 브랜치, 생략하면 원격 저장소의 기본 브랜치를 사용합니다.
# 원격 리소스 저장소의 URL, 기본 URL을 사용하려면 비워 두세요.
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
# url = "git@github.com:MaaAssistantArknights/MaaResource.git"
# SSH를 사용하면 `ssh`가 기본 키와 ssh-agent의 키를 사용합니다. 다른 키를 사용하려면 키의 경로를 설정하세요.
# ssh_key = "~/.ssh/id_ed25519"
# 키가 암호로 보호된 경우 `ssh`가 터미널에서 암호를 묻습니다. 무인 실행에는 ssh-agent를 사용하세요.
```

**주의사항**：

- MaaCore의 업데이트 채널에서 `Alpha`는 Windows에서만 사용할 수 있습니다.
- CLI의 기본 API 링크와 다운로드 링크는 GitHub 링크이므로 국내에서는 문제가 있을 수 있습니다. `api_url`과 `download_url`을 설정하여 미러를 사용할 수 있습니다.
- 리소스 핫 업데이트를 시작해도 MaaCore 리소스를 설치해야 합니다. 리소스 핫 업데이트는 모든 리소스 파일을 포함하지 않고 일부 업데이트 가능한 리소스 파일만 포함합니다. 기본 리소스 파일은 여전히 설치해야 합니다.
- 리소스 핫 업데이트는 Git을 통해 원격 저장소를 가져옵니다. 백엔드를 `git`으로 설정했지만 `git` 명령어 도구가 설치되어 있지 않으면 maa-cli는 내장된 `gix` 백엔드를 사용합니다. 이전 백엔드 `libgit2`는 `gix`로 대체되었으며, 설정의 `libgit2`는 `gix`를 의미합니다.
- SSH 프로토콜을 사용하려면 두 백엔드 모두 `ssh` 명령어가 필요합니다. maa-cli는 설정 파일의 `passphrase`를 `ssh`에 전달할 수 없습니다. 개인 키가 암호로 보호된 경우 ssh-agent를 사용하거나 터미널에서 암호를 입력하세요.
- `cdk = true`(MirrorChyan)는 직접 입력할 때 사용합니다. maa-cli는 제어 터미널에서 입력 내용을 숨기며 파이프나 리디렉션을 통한 표준 입력에서 인증 정보를 읽지 않습니다. `--batch`를 사용하거나 제어 터미널이 없으면 입력에 실패합니다. 자동화에는 `env` 또는 `cmd`를 사용하세요.
- 원격 저장소의 `url` 또는 `branch`를 변경하면 다음 업데이트부터 적용됩니다.
- 업데이트할 때마다 리소스를 새 디렉터리에 저장하므로 실행 중인 작업에 영향을 주지 않습니다. 이전 디렉터리는 이후 업데이트에서 자동으로 삭제됩니다. 현재 리소스의 디렉터리는 `maa dir hot-update` 명령어로 확인할 수 있습니다.
- 0.7 이하 버전에서 설치한 리소스는 다음 업데이트까지 계속 사용됩니다. 업데이트 후에는 데이터 디렉터리(`maa dir data`)의 `MaaResource`와 `MirrorChyan`을 직접 삭제할 수 있습니다.

## 참고 설정

- [예시 설정][example-config]
- [개인 설정][wangl-cc-dotfiles]

## JSON Schema

[`schemas` 디렉터리][schema-dir]에서 maa-cli의 JSON Schema 파일을 찾을 수 있으며, 이 파일을 사용하여 설정 파일을 검증하거나 편집기에서 자동 완성을 사용할 수 있습니다:

- Profile: [`v2/profile.schema.json`][profile-v2-schema]
- 작업 파일: [`v2/task.schema.json`][task-v2-schema]
- CLI 설정: [`cli.schema.json`][cli-schema]
- v1 형식의 profile과 작업 파일: [`asst.schema.json`][asst-schema], [`task.schema.json`][task-schema]

편집기는 파일의 `$schema`로 해당 JSON Schema를 찾으며, 값은 경로 또는 URL입니다. TOML과 JSON 파일에서 `$schema`는 필드입니다. YAML 파일에서는 주석 `# yaml-language-server: $schema=<경로 또는 URL>`을 사용합니다.

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/ko-KR/config.md
[task-types]: https://maa.plus/docs/ko-kr/protocol/integration.html#작업-유형-목록
[emulator-ports]: https://maa.plus/docs/ko-kr/manual/connection.html#포트-번호-입력
[touch-modes]: https://maa.plus/docs/ko-kr/manual/connection.html#터치-모드
[playcover-doc]: https://maa.plus/docs/ko-kr/manual/device/macos.html#✅-playcover-제일-부드럽습니다-🚀
[waydroid-doc]: https://maa.plus/docs/ko-kr/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[wangl-cc-dotfiles]: https://github.com/wangl-cc/dotfiles/tree/main/home/dot_config/maa
[schema-dir]: ../../schemas/
[task-schema]: ../../schemas/task.schema.json
[asst-schema]: ../../schemas/asst.schema.json
[cli-schema]: ../../schemas/cli.schema.json
[profile-v2-schema]: ../../schemas/v2/profile.schema.json
[task-v2-schema]: ../../schemas/v2/task.schema.json
