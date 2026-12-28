# 0.7에서 업그레이드

0.8로 업그레이드한 뒤에도 기존 MaaCore와 리소스를 사용할 수 있습니다. 설정을 바로 변환해야 하는지는 평소 사용하는 명령에 따라 다릅니다.

- **`maa run`으로 작업 실행**: 0.8도 0.7의 v1 설정을 읽을 수 있습니다. 기존 프로필과 작업 파일을 함께 사용할 수 있지만 v2 파일과 섞어 쓸 수는 없습니다.
- **`maa fight` 등 기본 작업을 직접 실행**: v2 프로필이 필요합니다. [기존 설정을 변환](#v1-설정-변환)하거나 `maa init <기기 유형>`으로 [새 프로필을 만드세요](02-quickstart.md#프로필-만들기).

v2는 여러 계정에 순서대로 로그인할 수 있으며 작업 실행 전에 설정을 검사합니다. 0.9부터는 v1을 지원하지 않으므로 0.9로 업그레이드하기 전에 변환을 마치세요. 이전 버전 사용법은 [0.7.9 문서][v1-doc]를 참고하세요.

## 이전 버전과 호환되지 않는 변경 사항

### 명령과 스크립트

| 0.7 사용법 | 0.8 변경 사항 |
| --- | --- |
| `maa startup`, `maa closedown`, `maa fight`의 클라이언트, 계정, 데이터 전송 인수 | [프로필](03-profile.md#프로필)에서 설정 |
| `-a` 또는 `--addr` | 두 옵션 모두 v1과 v2에서 삭제되었습니다. v1은 `connection.address`로, v2는 [기기 유형](04-devices.md#연결-주소)에 따라 주소를 지정하세요. 스크립트와 예약 작업에서는 `-p <이름>`으로 프로필을 선택하세요. |
| `overlays/`의 매개변수 파일 | 필요한 매개변수를 명령줄이나 [사용자 지정 작업](06-tasks.md)에 옮기고 원본 파일을 다른 곳으로 이동하세요. 기존 파일이 남아 있으면 해당 기본 작업 실행 시 오류가 발생합니다. |
| `maa init` | `maa init <기기 유형>`으로 TOML 형식의 v2 프로필을 생성합니다. 기존 v1 설정을 유지하려면 `--name`으로 새 이름을 지정하세요. |
| `maa migrate wpf` | 생성되는 작업 파일은 v2 형식이므로 v2 프로필과 함께 사용해야 합니다. |

### 설치 및 업데이트

- **Linux용 사전 빌드 바이너리**는 glibc 2.39 이상이 필요합니다. 이전 시스템에서는 [Homebrew](01-install.md#패키지-관리자)로 설치하거나 [소스에서 빌드](01-install.md#소스에서-빌드)하세요.
- **소스에서 빌드**할 때는 `--features`에서 `git2`, `vendored-openssl`, `vendored-libgit2`를 빼세요. 이제 내장 Git은 항상 활성화됩니다.
- **SSH로 리소스를 업데이트**하려면 시스템에 `ssh`가 설치되어 있어야 합니다. 기존 설정의 `passphrase`를 삭제하고 ssh-agent를 사용하거나 터미널에 암호를 입력하세요.
- **스크립트에서 설치 경로를 참조**할 때는 `maa dir library`, `maa dir resource`, `maa dir hot-update`로 현재 경로를 가져오세요. 업데이트 후 MaaCore와 리소스의 디렉터리가 바뀔 수 있습니다.

0.8에서 처음 업데이트할 때는 MaaCore와 리소스를 새 디렉터리에 설치하고 0.7로 돌아갈 수 있도록 기존 파일을 보존합니다. 이전 버전으로 돌아갈 필요가 없다고 확인한 뒤에 `maa cleanup`으로 기존 파일을 정리하세요.

## v1 설정 변환

0.8.0-beta.2부터 파일을 하나씩 변환하던 `maa migrate v1` 명령이 삭제되었습니다. 먼저 `maa dir config`로 설정 디렉터리를 찾고, 스크립트와 예약 작업, 평소에 사용하는 명령에서 각 작업에 어떤 프로필을 쓰는지 확인하세요. 원본 파일은 보존하고 v2 파일에는 새 이름을 붙이세요. 확장자만 바꾸면 maa-cli가 [두 파일 중 하나만 읽습니다](03-profile.md#파일-형식).

### 기존 프로필 하나를 공유하는 두 작업

아래 예시의 `maa run daily`와 `maa run jp`는 같은 ADB 기기를 사용합니다. `daily`는 중국 공식 서버에서 펭귄 물류로 데이터를 익명 전송하고, `jp`는 일본 서버에서 데이터를 전송하지 않습니다. 두 작업 모두 이미 실행 중인 게임에서 진행하며, 작업이 끝나도 게임을 종료하지 않습니다.

`profiles/default.yaml`

```yaml
connection:
  preset: ADB
  address: "127.0.0.1:5555"
```

`tasks/daily.yaml`

```yaml
client_type: Official
tasks:
  - type: Fight
    params:
      times: { default: 2 }
      report_to_penguin: true
    variants:
      - condition: { type: Weekday, weekdays: [Mon, Wed], timezone: Official }
        params: { stage: "1-7" }
      - condition: { type: Weekday, weekdays: [Tue, Thu], timezone: Official }
        params: { stage: CE-6 }
```

`tasks/jp.yaml`

```yaml
client_type: YoStarJP
tasks:
  - type: Fight
    params:
      stage: { alternatives: ["1-7", "1-8"], default_index: 1 }
      times: 1
```

### 클라이언트와 데이터 전송 설정에 따른 프로필 분리

v2에서는 클라이언트와 데이터 전송 설정을 프로필에 지정합니다. 두 설정 조합에 맞춰 프로필을 각각 만들고 실행할 때 `-p`로 선택하세요. 같은 클라이언트라도 데이터 전송 여부나 사용자 ID가 다르면 프로필을 따로 만들어야 합니다. 기존 설정에서 계정을 지정했다면 [`account`](03-profile.md#계정) 또는 [`sessions`](06-tasks.md#여러-계정-사용하기)를 확인하고 로그인을 활성화하세요.

`profiles/cn.yaml`

```yaml
version: 2
client_type: Official
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
report:
  penguin: { enable: true }
```

`profiles/jp.yaml`

```yaml
version: 2
client_type: YoStarJP
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
```

### 조건과 대화형 입력 변경

`daily`는 게임 날짜 기준으로 월요일부터 목요일까지만 실행합니다. v1에서는 `variants`에 일치하는 조건이 없으면 작업을 건너뛰지만, v2에서는 `overrides`에 일치하는 조건이 없어도 기본 매개변수로 실행합니다. 따라서 먼저 `if`로 실행할 요일을 제한하고 `overrides`로 화요일과 목요일의 스테이지를 CE-6으로 바꿉니다. 횟수 입력은 `params`에서 `inputs`로 옮깁니다. 값을 입력하지 않고 Enter를 누르면 이전과 같이 2회로 설정됩니다.

`tasks/daily-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    if: { weekdays: [Mon, Tue, Wed, Thu], timezone: Game }
    params: { stage: "1-7" }
    inputs:
      times: { default: 2 }
    overrides:
      - if: { weekdays: [Tue, Thu], timezone: Game }
        params: { stage: CE-6 }
```

기존에 `strategy: merge`로 조건에 맞는 여러 항목을 순서대로 적용했다면 순서는 유지하고 `override_strategy: merge`로 바꾸세요. 조건에 따라 질문이 달라지면 `if` 조건이 서로 겹치지 않도록 작업을 나누세요.

`jp`에서는 스테이지 선택지를 `alternatives`에서 `options`로 옮깁니다. `default_index`는 이전처럼 1부터 시작합니다. 고정된 횟수는 `params`에 그대로 둡니다.

`tasks/jp-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    params: { times: 1 }
    inputs:
      stage: { options: ["1-7", "1-8"], default_index: 1 }
```

### 미리 보기 결과 비교

0.8에서 변환 전후의 작업과 프로필 조합을 각각 미리 보세요. 아래 명령은 `--batch`로 기본 답변을 선택합니다. 기본값이 없거나 다른 선택지를 확인하려면 `--batch`를 빼고 터미널에서 같은 답변을 입력하세요. 파이프로 답변을 전달하면 v2는 자동으로 배치 모드로 전환하고 파이프 입력을 무시합니다.

```bash
maa run daily --dry-run --batch -vv
maa run daily-v2 -p cn --dry-run --batch
maa run jp --dry-run --batch -vv
maa run jp-v2 -p jp --dry-run --batch
```

v1에서는 MaaCore와 리소스가 설치되어 있어야 합니다. 요약의 `Unstarted`는 작업을 실제로 실행하지 않았다는 뜻입니다. 매개변수는 `-vv`를 지정하면 표준 오류로 출력되는 `Adding task` 로그에서 확인할 수 있습니다. v2에서는 실행 계획을 바로 출력합니다. 출력 내용을 한 줄씩 대조할 필요는 없습니다. 작업 순서와 스테이지, 횟수, 클라이언트, 데이터 전송 설정을 확인하세요. 미리 보기에는 현재 조건만 반영되므로 기본값으로 실행할 때, 값을 덮어쓸 때, 작업을 건너뛸 때를 각각 확인하세요.

`--dry-run`은 기기에 연결하지 않습니다. 터치 모드와 연결이 끊겼을 때의 재로그인 설정은 별도로 확인하세요. 위의 두 프로필은 기존 ADB 설정의 `MiniTouch`를 유지하고 `auto_reconnect: always`를 명시합니다. v2에서는 이번 실행에서 maa-cli가 게임을 시작한 경우에만 자동으로 다시 로그인합니다. 이 예시에서는 `start_game: false`이므로 `always`로 설정해도 자동으로 다시 로그인하지 않습니다. 확인이 끝나면 스크립트와 예약 작업의 작업 이름 및 `-p` 인수를 변경하세요.

### AI 에이전트에게 설정 변환 요청

```text
maa-cli 0.8의 https://github.com/MaaAssistantArknights/maa-cli/blob/v0.8.0-beta.2/docs/ko-KR/09-migration.md 문서에 따라 v1 설정을 변환해 주세요. 먼저 maa dir config로 설정 디렉터리를 찾아 전체 내용을 읽고, 관련 스크립트와 예약 작업을 확인해 실제로 사용하는 작업과 프로필 조합을 나열해 주세요.
원본 파일은 모두 보존하고 v2 설정은 새 이름으로 저장해 주세요. 계정, 로그인, 데이터 전송이나 이성 회복제, 오리지늄 등 자원 소모에 관련된 설정은 결정하기 전에 저에게 먼저 물어보세요. 답변에는 계정 정보나 데이터 전송용 사용자 ID 전체를 표시하지 마세요.
기존 설정은 --dry-run -vv로, 새 설정은 --dry-run으로 미리 보고 같은 질문에는 같은 답변을 사용해 작업과 매개변수를 하나씩 비교해 주세요. 차이점, 확인하지 못한 조건, 미리 보기로 검증할 수 없는 동작을 나열해 주세요. 작업을 실제로 실행하거나 스크립트와 예약 작업을 수정하지 마세요.
```

### v1과 v2의 차이점

| v1 | v2 |
| --- | --- |
| `variants`로 작업 매개변수를 결정하고 일치하는 항목이 없으면 작업 생략 | [`if`](06-tasks.md#조건)로 실행 여부를 결정하고 [`overrides`](06-tasks.md#조건에-따라-매개변수-변경하기)로 매개변수 변경 |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"], timezone = "Game" }`(클라이언트 이름 지정 불가) |
| `StartUp`과 `CloseDown` 작업 또는 `startup`과 `closedown` | [`start_game`과 `close_game`](06-tasks.md#게임-시작과-종료). 기본적으로 작업 전 게임 실행, 작업 후 게임 종료 |
| 대화형 입력 매개변수를 `params`에 작성 | [`inputs`](06-tasks.md#실행-시-매개변수-입력하기)에 작성 |
| `StartUp`의 `account_name` | 프로필의 [`account`](03-profile.md#계정) 또는 작업 파일의 [`sessions`](06-tasks.md#여러-계정-사용하기) |
| `[connection]`과 `preset` | [`[device]`](04-devices.md)와 `type`. 터치 모드는 `[device.controller]`에서 설정하며 기본값은 기기 유형에 따라 다름 |
| `[resource]`의 `global_resource`와 `platform_diff_resource` | [`client_type`](03-profile.md#클라이언트)과 기기 유형에 따라 결정 |
| 연결이 끊길 때마다 다시 로그인 | [`behavior.auto_reconnect`](03-profile.md#연결이-끊겼을-때-다시-로그인하기)의 기본값은 `"once"`로 계정당 최대 한 번 다시 로그인 |

v2에서는 `MaaFwAdb` 터치 모드를 더 이상 지원하지 않습니다. `MaaTouch`로 바꾸세요. 에뮬레이터 화면 캡처를 가속하려고 `MaaFwAdb`를 사용했다면 프로필에서 [해당 에뮬레이터 유형](04-devices.md)을 선택하세요.

## `cli.toml` 리소스 설정 이전

0.8에서도 `resource.backend`와 `[resource.remote]`를 지원합니다. 새 [`[resource.source]`](08-update.md#리소스)로 전환하려면 기존 설정 두 개를 모두 삭제하세요. 두 방식은 함께 사용할 수 없습니다.

다음은 시스템 Git으로 리소스를 다운로드하는 예입니다.

```toml
[resource]
auto_update = true

[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

`libgit2` 백엔드는 삭제되었습니다. 기존 설정에서 `libgit2`를 지정했다면 maa-cli가 자동으로 내장 `gix`를 사용합니다.

## WPF GUI 작업 가져오기

MAA Windows GUI에서 `gui.json`을 내보낸 뒤 v2 작업 파일로 변환해 가져오세요.

```bash
maa migrate wpf gui.json daily.yaml
maa import daily.yaml
```

`gui.json`에 설정이 여러 개 있으면 변환할 때 선택하라는 메시지가 표시됩니다. `maa migrate wpf` 명령에 `--profile-name Default`를 추가해 이름이 `Default`인 설정을 바로 선택할 수도 있습니다.

아직 실험 단계인 기능입니다. 처음 실행하기 전에 다음 항목을 확인하세요.

- **클라이언트**: 명령의 안내에 따라 v2 프로필의 [`client_type`](03-profile.md#클라이언트)을 GUI와 동일하게 설정하세요.
- **비활성화한 작업**: 비활성화된 게임 시작 작업을 제외한 모든 작업이 유지됩니다. 비활성 상태는 YAML에서 `enable: false`로 표시됩니다.
- **이벤트 스테이지**: 변환 시점에 조회한 이벤트 기간이 파일에 기록되며 이후 자동으로 갱신되지 않습니다.
- **사용자 지정 기반시설 배치 계획**: `filename`을 확인하세요. 상대 경로는 `$MAA_CONFIG_DIR/infrast`를 기준으로 합니다. 변환할 때 `--custom-schedule <파일>`로 계획 파일을 지정할 수도 있습니다.
- **BlackFlow 시작 조건 작업**에는 `blackflow_start_animals`와 `blackflow_start_rewards`가 모두 필요합니다. 동물이나 보상을 선택하지 않아도 변환된 작업에 `[]`와 `0`이 유지됩니다.

마지막으로 가져온 작업을 미리 확인하세요.

```bash
maa run daily --dry-run
```

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/ko-KR/config.md
