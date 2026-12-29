# 설정

프로필은 연결할 기기와 로그인할 계정을, 작업 파일은 수행할 작업을 결정합니다. 다른 기기에서 같은 일일 작업을 실행하려면 프로필만 바꾸면 됩니다.

## 설정 디렉터리

터미널에서 `maa dir config`를 실행하면 설정 디렉터리의 전체 경로가 표시됩니다. 이 문서에서는 이 디렉터리를 `$MAA_CONFIG_DIR`로 표기합니다. 다른 디렉터리에서 설정을 읽으려면 환경 변수 `MAA_CONFIG_DIR`을 설정하세요.

| 경로 | 내용 |
| --- | --- |
| `profiles/` | [프로필](#프로필): 연결할 기기, 실행할 클라이언트, 로그인할 계정 |
| `tasks/` | [작업 파일](06-tasks.md): 수행할 작업과 순서. 파일 하나가 사용자 지정 작업 하나에 해당합니다. |
| `cli.toml` | [업데이트 설정](08-update.md#업데이트-설정) |
| `infrast/`, `copilot/`, `ssscopilot/` 등 | 사용자 지정 기반시설 배치 계획, 공략 등 작업에 필요한 파일 |
| `resource/` | [사용자 지정 리소스](#사용자-지정-리소스) |

## 프로필

`maa init <기기 유형>`을 실행하면 maa-cli가 `profiles/`에 `default`라는 설정 파일을 만듭니다. 기기별 명령은 [프로필 만들기](02-quickstart.md#프로필-만들기)를 참고하세요. 같은 이름의 파일이 있으면 `maa init`은 오류를 출력하고 기존 파일을 덮어쓰지 않습니다.

### 다른 기기에서 같은 작업 실행하기

평소에는 에뮬레이터에서 `daily`를 실행하지만 오늘은 Android 휴대폰을 사용한다고 가정해 보겠습니다. 기존 `default`는 그대로 두고 `--name`으로 휴대폰용 프로필을 따로 만드세요.

```bash
maa init Generic --name phone
```

[휴대폰을 연결](04-devices.md#실물-기기-및-기타-android-에뮬레이터)한 뒤 `-p`로 프로필 이름(확장자를 뺀 파일 이름)을 지정하세요.

```bash
maa run daily -p phone
```

다음에 `maa run daily`를 실행할 때 `-p`를 생략하면 다시 `default`를 사용합니다. 한 기기에 여러 서버의 클라이언트를 설치했다면 서버별로 프로필을 만들어도 됩니다.

### 클라이언트

프로필의 필수 항목은 `version`과 `[device]`뿐입니다. 기본값은 중국 공식 서버입니다. 다른 클라이언트를 실행하려면 `client_type`으로 서버를 지정하세요. 다음은 Android 기기에서 일본 서버를 실행하는 예입니다.

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "Generic"
```

TOML에서는 `client_type`과 `account`를 모두 첫 번째 테이블 헤더(예: `[device]`) 앞에 작성하세요. `[device]` 아래에 작성하면 기기 설정으로 처리됩니다.

서버에 따라 계정 전환과 데이터 전송 지원 여부, 그리고 `timezone: Game`일 때 [게임 시각](06-tasks.md#시간대)에 적용할 시간대가 결정됩니다. 작업 파일의 시간 조건은 기본적으로 클라이언트와 무관하게 현지 시각을 사용합니다.

| `client_type` | 클라이언트 | 시간대 | 계정 전환 | 데이터 전송 |
| --- | --- | --- | --- | --- |
| `Official` | 중국 공식 | UTC+8 | 지원 | 지원 |
| `Bilibili` | 중국 Bilibili | UTC+8 | 지원 | 지원 |
| `txwy` | 대만 | UTC+8 | 지원 | 미지원 |
| `YoStarEN` | 글로벌 | UTC-7 | 미지원 | 지원 |
| `YoStarJP` | 일본 | UTC+9 | 미지원 | 지원 |
| `YoStarKR` | 한국 | UTC+9 | 지원 | 지원 |

### 계정

기본적으로 게임에 로그인된 계정을 그대로 사용합니다. 실행 시 계정을 전환하려면 해당 기기에서 원하는 계정으로 먼저 한 번 직접 로그인하세요. maa-cli는 로그인 화면에 있는 계정만 선택할 수 있으며 비밀번호를 대신 입력하지 않습니다.

`account`에는 계정을 구별할 수 있는 부분만 입력해도 됩니다. 예를 들어 로그인 화면에서 끝자리가 `1234`인 전화번호가 하나뿐이라면 다음과 같이 작성합니다.

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

계정 이름이 숫자로만 되어 있어도 따옴표로 감싸세요. `1234`가 포함된 계정이 여러 개라면 서로 구분되는 부분을 사용하세요.

한 번 실행할 때 여러 계정에 차례로 로그인하려면 [여러 계정 사용하기](06-tasks.md#여러-계정-사용하기)를 참고하세요.

### 데이터 전송

기본적으로 작전 전리품과 공개모집 결과를 외부 사이트에 전송하지 않습니다. [펭귄 물류](https://penguin-stats.cn)와 [一图流](https://ark.yituliu.cn)의 전송 여부는 각각 설정합니다.

아래 설정은 두 사이트 모두에 데이터를 전송하되 펭귄 물류에는 지정한 사용자 ID로, 一图流에는 익명으로 전송합니다.

```toml
version = 2

[device]
type = "MuMuPro"

[report.penguin]
enable = true
id = "12345678"

[report.yituliu]
enable = true
```

`id`에는 해당 사이트의 사용자 ID를 입력합니다. 익명으로 전송하려면 해당 사이트의 `id`를 생략하세요.

### 기타 설정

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
| `behavior.auto_reconnect` | `"once"` | 게임 연결이 끊기면 [다시 로그인](#연결이-끊겼을-때-다시-로그인하기)하고 작업을 계속할지 여부 |
| `behavior.deployment_with_pause` | `false` | 자동 전투, 보안 파견, 통합 전략에서 오퍼레이터를 배치할 때 게임을 일시 정지할지 여부 |
| `advanced.inference_engine` | MaaCore가 선택 | 문자 인식에 사용할 장치. `"cpu"`는 CPU, `"webgpu:0"`은 WebGPU를 통해 0번 GPU 사용 |
| `advanced.user_resource` | `false` | [사용자 지정 리소스](#사용자-지정-리소스)를 불러올지 여부 |

Windows에서는 `inference_engine`을 `"0"`으로 설정해 DirectML을 통해 0번 GPU를 사용할 수도 있습니다. 다른 GPU를 선택하려면 번호를 바꾸세요.

### 연결이 끊겼을 때 다시 로그인하기

이번 실행에서 maa-cli가 게임을 시작한 경우에만 자동으로 다시 로그인합니다. `maa fight` 등 기본 작업을 단독으로 실행하거나 사용자 지정 작업에 `start_game: false`를 설정하면 자동으로 다시 로그인하지 않습니다.

`[behavior]`의 `auto_reconnect`로 재시도 횟수를 제한하세요.

| 값 | 연결이 끊겼을 때 동작 |
| --- | --- |
| `"once"`(기본값) | 계정당 최대 한 번 다시 로그인 |
| `"always"` | 연결이 끊길 때마다 다시 로그인 |
| `"never"` | 다시 로그인하지 않음 |

다시 로그인하면 maa-cli가 중단된 작업을 이어서 실행합니다. 이성 소모 작전, 공개모집, 통합 전략은 남은 횟수만큼만 실행합니다. 연결이 끊길 때 진행 중이던 전투도 한 번으로 계산합니다. 기반시설 순환 교대, 복각 이벤트 연속 작전 등 이어서 실행할 수 없는 작업은 실패로 기록합니다.

**이성 회복제 사용량이나 투자 횟수가 설정한 한도를 초과할 수 있습니다.** 회복제 사용이나 투자를 확정하는 순간 연결이 끊기면 maa-cli가 성공 여부를 판단할 수 없기 때문입니다.

## 사용자 지정 리소스

> [!WARNING]
> 해당 파일이 MaaCore의 동작을 어떻게 바꾸는지 정확히 알지 못한다면 사용자 지정 리소스를 활성화하지 마세요.
>
> MaaCore 리소스에는 화면 인식용 이미지 외에도 여러 작업의 실행 절차가 MaaCore 전용 도메인 특화 언어(DSL)로 작성되어 있습니다. 파일을 교체하면 MaaCore가 인식하는 화면, 터치 위치, 다음에 수행하는 동작이 달라질 수 있습니다.

사용자 지정 리소스는 기본적으로 비활성화되어 있습니다. 리소스 파일을 교체하려면 MaaCore에 포함된 파일을 수정하지 말고 수정본을 `$MAA_CONFIG_DIR/resource` 아래에 두세요. 활성화하면 MaaCore가 이름이 같은 사용자 파일을 우선 사용합니다.

- 이번에만 사용: 명령 끝에 `--user-resource`를 추가합니다.
- 특정 프로필을 사용할 때마다 적용: 해당 프로필의 `[advanced]` 아래에 `user_resource = true`를 설정합니다.

[백그라운드 서비스](07-background.md#백그라운드-서비스)를 사용하는 경우, 리소스 변경 사항을 바로 적용하려면 서비스를 다시 시작하세요. 설치한 서비스는 `maa daemon restart`를 실행하고, 직접 시작한 서비스는 `Ctrl+C`로 중지한 뒤 `maa daemon serve`를 다시 실행합니다.

## 파일 형식

이 가이드에서는 프로필에 TOML, 작업 파일에 YAML을 사용합니다. 둘 다 TOML, YAML, JSON 중 원하는 형식으로 작성할 수 있으며 maa-cli는 확장자로 형식을 구분합니다. 전체 작성법은 [주석이 달린 설정 예제][example-config]를 참고하세요.

프로필이나 작업 파일을 새로 만들 때는 형식 버전을 명시하세요. TOML은 `version = 2`, YAML은 `version: 2`로 작성합니다. 버전이 없으면 0.7에서 사용하던 v1 형식으로 처리합니다. [v1 설정 변환](09-migration.md#v1-설정-변환)을 참고하세요.

같은 디렉터리에 이름이 같고 확장자만 다른 설정 파일이 있으면 `.json`, `.yaml`, `.yml`, `.toml` 순으로 찾아 첫 번째 파일만 읽습니다. 예를 들어 `daily.json`과 `daily.yaml`이 모두 있으면 `maa run daily`는 `daily.json`만 읽습니다. `maa convert`로 형식을 변환한 뒤에는 원본을 다른 디렉터리로 옮기세요.

작업 이름과 프로필 이름에는 마침표를 사용할 수 있습니다. 예를 들어 `daily.alt.yaml`의 작업 이름은 `daily.alt`입니다. 특정 파일을 선택하려면 `maa run daily.yaml`처럼 확장자까지 입력하세요.

### 편집기 자동 완성

[JSON Schema](https://json-schema.org/)를 지원하는 편집기에서는 설정 항목을 자동 완성하고 이름과 값을 검사할 수 있습니다. `maa init`으로 만든 프로필에는 스키마 주소가 이미 들어 있어 바로 자동 완성을 사용할 수 있습니다.

다른 프로필에는 파일 맨 앞에 `"$schema"` 필드를 추가하세요.

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/profile.schema.json"
```

작업 파일은 YAML 첫 줄에 주석으로 스키마를 지정하세요.

```yaml
# yaml-language-server: $schema=https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/task.schema.json
```

`cli.toml`은 최상위(첫 번째 테이블 헤더 앞)에 `"$schema"` 필드를 추가하세요.

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/cli.schema.json"
```

[example-config]: ../../examples
