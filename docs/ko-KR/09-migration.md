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

아래에서는 `profiles/default.toml`과 `tasks/daily.toml`을 각각 `profiles/main.toml`과 `tasks/daily-v2.toml`로 변환합니다. 새 이름으로 먼저 테스트하면 기존 `maa run daily`에서는 계속 이전 설정을 사용할 수 있습니다. 확장자만 바꾸면 maa-cli가 [한 파일만 읽으므로](03-profile.md#파일-형식) 이름도 바꾸세요.

### 파일 변환

`maa dir config`로 확인한 설정 디렉터리로 이동해 다음 명령을 실행하세요.

```bash
maa migrate v1 profile profiles/default.toml profiles/main.toml
maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
```

변환 명령은 원본 파일을 수정하지 않으며 새 파일에는 기존 주석이 남지 않습니다. 실행 시 클라이언트를 선택하는 등 자동 변환할 수 없는 설정이 있으면 해당 위치를 표시하고 그 파일은 생성하지 않습니다. 안내에 따라 수정한 뒤 다시 변환하세요.

### 클라이언트와 데이터 전송 설정 확인

v1에서는 작업 파일에 클라이언트와 데이터 전송 옵션을 지정할 수 있었지만 v2에서는 프로필에 모아 설정합니다. 변환 명령의 안내에 따라 `profiles/main.toml`을 확인하고 빠진 설정을 추가하세요.

예를 들어 중국 공식 서버에서 펭귄 물류로 데이터를 전송한다면 첫 테이블 헤더 앞에 `client_type = "Official"`이 있는지 확인하고 다음 전송 설정을 확인하세요. 한국 서버라면 `client_type = "YoStarKR"`를 사용합니다.

```toml
[report.penguin]
enable = true
id = "12345678"
```

예시의 `id`를 본인의 사용자 ID로 바꾸거나 익명으로 전송하려면 해당 줄을 생략하세요.

### 시험 실행 및 설정 전환

먼저 새 작업을 미리 보고 스테이지, 횟수, 실행 순서를 확인하세요.

```bash
maa run daily-v2 -p main --dry-run
```

문제가 없으면 실제로 한 번 실행하세요.

```bash
maa run daily-v2 -p main
```

같은 프로필을 사용하는 다른 v1 작업이 있다면 먼저 해당 작업도 변환하세요. 모두 검증한 뒤 기존 파일을 설정 디렉터리 밖으로 옮기고 `main.toml`을 `default.toml`로, `daily-v2.toml`을 `daily.toml`로 바꾸세요. 이제 기존 명령인 `maa run daily`로 새 설정을 사용하게 됩니다.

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

v2에서는 `MaaFwAdb` 터치 모드를 더 이상 지원하지 않습니다. 변환 시 자동으로 `MaaTouch`로 바뀝니다. 에뮬레이터 화면 캡처를 가속하려고 `MaaFwAdb`를 사용했다면 프로필에서 [해당 에뮬레이터 유형](04-devices.md)을 선택하세요.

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
