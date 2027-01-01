# 0.7에서 업그레이드

0.7에서 `maa install`로 MaaCore를 설치했다면 0.8로 업그레이드한 후 `maa install`을 다시 실행해 MaaCore와 리소스를 재설치하세요. 패키지 관리자로 MaaCore를 설치했다면 `maa hot-update`로 리소스만 다운로드하세요.

설정을 바로 변환해야 하는지는 평소 사용하는 명령에 따라 다릅니다.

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

macOS와 Windows의 기본 디렉터리가 변경되었습니다. Linux와 직접 지정한 경로에는 영향이 없습니다. maa-cli가 이전 디렉터리에서 설정을 찾으면 오류 메시지의 안내에 따라 새 디렉터리로 설정을 복사하세요. 복사를 마칠 때까지 예약 작업이 실패합니다.

- **Linux용 사전 빌드 바이너리**는 glibc 2.39 이상이 필요합니다. 이전 시스템에서는 [Homebrew](01-install.md#패키지-관리자)로 설치하거나 [소스에서 빌드](01-install.md#소스에서-빌드)하세요.
- **소스에서 빌드**할 때는 `--features`에서 `git2`를 빼세요. 이제 내장 Git은 항상 활성화됩니다.
- **SSH로 리소스를 업데이트**하려면 시스템에 `ssh`가 설치되어 있어야 합니다. 기존 설정의 `passphrase`를 삭제하고 ssh-agent를 사용하거나 터미널에 암호를 입력하세요.
- **스크립트에서 설치 경로를 참조**할 때는 `maa dir library`, `maa dir resource`, `maa dir hot-update`로 현재 경로를 가져오세요. 업데이트 후 MaaCore와 리소스의 디렉터리가 바뀔 수 있습니다.

0.8에서는 설치 경로가 바뀝니다. 0.7로 돌아갈 필요가 없으면 `maa cleanup`으로 이전 파일을 정리하세요.

## v1 설정 변환

`maa dir config`로 설정 디렉터리를 찾으세요. 원본은 보존하고 새 파일은 다른 이름으로 저장하세요. 프로필과 작업 파일 모두 최상위에 `version: 2`(TOML은 `version = 2`)를 지정하세요。

### [프로필](03-profile.md)로 옮길 설정(`profiles/`)

| v1 설정 | v2 프로필 |
| --- | --- |
| `connection.preset` | `device.type`. 일반 ADB 연결은 `Generic`을 사용하고 나머지는 [기기 유형](04-devices.md)을 선택하세요. |
| `connection.address`, `connection.adb_path` | `device.address`, `device.adb_path`. 주소를 자동으로 찾는 기기에서는 `address`를 생략하세요. |
| `connection.config` | `device.controller.config` |
| `instance_options.touch_mode` | `device.controller.touch_mode`. `MacPlayTools`는 `device.type = "PlayCover"`로 바꾸고 `touch_mode`를 생략하세요. |
| `instance_options.adb_lite_enabled` | `device.controller.adb_lite` |
| `instance_options.kill_adb_on_exit` | v2에 해당 설정이 없으므로 삭제하세요. |
| `instance_options.deployment_with_pause` | `behavior.deployment_with_pause` |
| `resource.global_resource`, `resource.platform_diff_resource` | 둘 다 삭제하세요. `client_type`과 `device.type`에 따라 리소스를 선택합니다. |
| `resource.user_resource` | `advanced.user_resource` |
| `static_options.cpu_ocr`, `static_options.gpu_ocr` | `advanced.inference_engine`. CPU는 `"cpu"`, GPU는 `"webgpu:0"` 같은 문자열로 지정하세요. |
| `behavior.auto_reconnect` | `true`는 `"always"`로, `false`는 `"never"`로 바꾸세요. 기본 동작은 연결이 끊길 때마다 재로그인에서 [계정당 최대 한 번](03-profile.md#연결이-끊겼을-때-다시-로그인하기)으로 바뀝니다. |
| 작업 파일의 `client_type` 또는 `params.client_type` | `client_type`. 클라이언트에 따라 보고 서버가 결정되므로 작업에서 `params.server`를 삭제하세요. |
| `StartUp`의 `params.account_name` | [`account`](03-profile.md#계정). 계정이 여러 개면 작업 파일의 [`sessions`](06-tasks.md#여러-계정-사용하기) 항목마다 `account`를 지정하세요. 로그인하려면 `start_game`을 켜세요. |
| `params.report_to_penguin`, `params.penguin_id` | `report.penguin.enable`, `report.penguin.id` |
| `params.report_to_yituliu`, `params.yituliu_id` | `report.yituliu.enable`, `report.yituliu.id` |

ADB 컨트롤러를 사용하면 `device.controller.type`을 `ADB`로 설정하세요. 클라이언트나 [데이터 전송](03-profile.md#데이터-전송) 여부, 전송 ID가 다르면 프로필을 따로 만들고 `-p`로 선택하세요.

v2에서는 `MaaFwAdb` 터치 모드를 더 이상 지원하지 않습니다. `MaaTouch`로 바꾸세요. 에뮬레이터 화면 캡처를 가속하려고 `MaaFwAdb`를 사용했다면 프로필에서 [해당 에뮬레이터 유형](04-devices.md)을 선택하세요.

### [작업 파일](06-tasks.md)에 쓸 설정(`tasks/`)

| v1 설정 | v2 작업 파일 |
| --- | --- |
| `StartUp`과 `CloseDown` 작업 또는 `startup`과 `closedown` | 두 작업을 삭제하고 최상위에 `start_game`과 `close_game`을 지정하세요. 둘 다 기본값은 `true`입니다. 기존에 실행하지 않던 동작은 `false`로 설정하세요. |
| 작업의 `type` | 작업 이름의 대소문자를 맞추세요. 예를 들어 `fight` 또는 `FIGHT`는 `Fight`로, `ssscopilot`은 `SSSCopilot`으로 변경하세요. |
| `params` | 매개변수 이름의 철자와 대소문자를 확인하고 해당 작업이 지원하지 않는 매개변수를 삭제하세요. 고정값은 `params`에 두고 질문할 항목은 같은 단계의 [`inputs`](06-tasks.md#실행-시-매개변수-입력하기)로 옮기세요. 한 항목은 한 곳에만 작성하세요. |
| `alternatives` | `options`로 바꾸세요. `default_index`는 여전히 1부터 시작합니다. 첫 항목을 기본값으로 유지하려면 `default_index: 1`을 명시하세요. |
| `deps` | `deps`는 삭제하세요. v2에서는 다른 답변에 따라 질문 여부를 결정할 수 없으므로 선택지를 따로 설정하세요. |
| `variants` | 분기가 하나면 조건을 작업의 [`if`](06-tasks.md#조건)에 넣고 매개변수는 `params`에 합치세요. 여러 개면 [`overrides`](06-tasks.md#조건에-따라-매개변수-변경하기) 각 항목에 `if`와 `params`를 지정하세요. |
| `strategy` | `override_strategy` (`first` / `merge`) |

이미 v2를 사용하고 있다면 `inputs`의 각 질문에서 `type`을 삭제하고 작업의 `type`은 유지하세요. 예를 들어 `times: { type: int }`를 `times: {}`로 변경하세요.

**작업을 건너뛰는 조건을 확인하세요.** v1에서는 일치하는 분기가 없으면 작업을 건너뜁니다. v2에서는 일치하는 `overrides`가 없어도 기본 매개변수로 실행합니다. 이전처럼 건너뛰려면 작업의 `if` 안에 `any`로 모든 분기 조건을 나열하세요. 항상 일치하는 분기가 있으면 작업의 `if`는 생략하세요.

분기마다 질문이 다르면 `if` 조건이 서로 겹치지 않는 작업으로 나누세요.

| 조건의 `type` | `if`에 쓸 항목(`type` 삭제) |
| --- | --- |
| `Always` | 작업의 `if`는 생략하세요. `first`에서 마지막 기본 분기는 앞선 조건들을 `any`로 묶고 `not`으로 반전하세요. |
| `Weekday` | `weekdays` |
| `DayMod` | `divisor`, `remainder` |
| `Time` + `start`, `end` | `time_from`, `time_until` |
| `DateTime` + `start`, `end` | `date_from`, `date_until` |
| `OnSideStory` | `on_side_story: true`. `client`를 삭제하세요. 프로필의 `client_type`에 따라 이벤트를 확인합니다. |
| `And` / `Combined` + `conditions` | `all` |
| `Or` + `conditions` | `any` |
| `Not` + `condition` | `not` |

`timezone`에 클라이언트 이름을 썼다면 `Game`으로 바꾸세요. 프로필의 클라이언트를 따릅니다. 정수로 지정했거나 생략했다면 그대로 두세요.

### 미리 보기 결과 비교

0.8에서 변환 전후의 작업과 프로필 조합을 각각 미리 보세요. 아래 명령은 `--batch`로 기본 답변을 선택합니다. 기본값이 없거나 다른 선택지를 확인하려면 `--batch`를 빼고 터미널에서 같은 답변을 입력하세요. 파이프로 답변을 전달하면 v2는 자동으로 배치 모드로 전환하고 파이프 입력을 무시합니다.

```bash
maa run daily -p default --dry-run --batch -vv
maa run daily-v2 -p default-v2 --dry-run --batch
```

v1에서는 MaaCore와 리소스가 설치되어 있어야 합니다. 요약의 `Unstarted`는 작업을 실제로 실행하지 않았다는 뜻입니다. 매개변수는 `-vv`를 지정하면 표준 오류로 출력되는 `Adding task` 로그에서 확인할 수 있습니다. v2에서는 실행 계획을 바로 출력합니다. 출력 내용을 한 줄씩 대조할 필요는 없습니다. 작업 순서와 스테이지, 횟수, 클라이언트, 데이터 전송 설정을 확인하세요. 미리 보기에는 현재 조건만 반영되므로 기본값으로 실행할 때, 값을 덮어쓸 때, 작업을 건너뛸 때를 각각 확인하세요.

`--dry-run`은 기기에 연결하지 않습니다. 터치 모드는 별도로 확인하세요. v2에서는 이번 실행에서 게임을 시작한 경우에만 자동으로 다시 로그인합니다. `start_game: false`이면 `"always"`여도 다시 로그인하지 않습니다. 확인 후 스크립트와 예약 작업의 작업 이름 및 `-p` 인수를 변경하세요.

### AI 에이전트에게 설정 변환 요청

```text
maa --version을 실행하고 <ref>를 해당 버전 태그(Nightly는 nightly)로 바꾸세요. 다음 https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/<ref>/docs/ko-KR/09-migration.md 문서에 따라 v1 설정을 변환해 주세요. 먼저 maa dir config로 설정 디렉터리를 찾아 전체 내용을 읽고, 관련 스크립트와 예약 작업을 확인해 실제로 사용하는 작업과 프로필 조합을 나열해 주세요.
원본 파일은 모두 보존하고 v2 설정은 새 이름으로 저장해 주세요. 계정, 로그인, 데이터 전송이나 이성 회복제, 오리지늄 등 자원 소모에 관련된 설정은 결정하기 전에 저에게 먼저 물어보세요. 답변에는 계정 정보나 데이터 전송용 사용자 ID 전체를 표시하지 마세요.
기존 설정은 --dry-run -vv로, 새 설정은 --dry-run으로 미리 보고 같은 질문에는 같은 답변을 사용해 작업과 매개변수를 하나씩 비교해 주세요. 차이점, 확인하지 못한 조건, 미리 보기로 검증할 수 없는 동작을 나열해 주세요. 작업을 실제로 실행하거나 스크립트와 예약 작업을 수정하지 마세요.
```

## `cli.toml` 리소스 설정 이전

`cli.toml`에서 `[core.components]`와 `[cli.components]`를 삭제하고 설치 및 업데이트 스크립트에서 `--no-resource`를 제거하세요. 두 설정은 더 이상 적용되지 않습니다. MaaCore 동적 라이브러리와 기본 리소스는 함께 업데이트됩니다. `binary = false`를 지정해도 `maa self update`는 실행 파일을 업데이트합니다.

maa-cli는 더 이상 MaaCore 다운로드 미러의 속도를 측정하지 않습니다. 설치 및 업데이트 스크립트에서 `--test-time`(`-t`)을 제거하세요. 그대로 두면 명령이 실패합니다. `cli.toml`의 `core.test_time`은 남겨 두어도 무시됩니다.

MirrorChyan을 사용하면 자동 업데이트를 확인할 때마다 최신 리소스 버전을 조회합니다. 기존 `resource.source.check_interval` 설정은 무시됩니다. 이벤트 정보와 긴급 수정 파일의 확인 간격에는 여전히 `hot_update.check_interval`이 적용됩니다.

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

`backend`를 생략하거나 기존 설정에서 `"libgit2"`를 지정한 경우 내장 `gix`를 사용합니다. 시스템 Git을 계속 사용하려면 `backend = "git"`으로 설정하고 Git 2.41 이상을 설치하세요.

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
