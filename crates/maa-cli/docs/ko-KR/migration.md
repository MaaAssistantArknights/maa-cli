# 0.7에서 업그레이드

0.8은 새로운 v2 설정 형식을 사용합니다. 여러 계정을 지원하고 실행 전에 설정의 오류를 검사합니다. 이전 v1 형식은 0.8에서도 `maa run`으로 실행할 수 있지만 0.9에서는 지원하지 않습니다. v1의 작성 방법은 [0.7.9 문서][v1-doc]를 참고하세요.

## 호환되지 않는 변경 사항

| 변경 사항 | 필요한 조치 |
| --- | --- |
| Linux 사전 빌드 바이너리에 glibc 2.39 이상이 필요 | 더 오래된 시스템에서는 [소스 코드에서 빌드](install.md#소스-코드에서-빌드) |
| `maa fight` 등의 [사전 정의 작업](usage.md#사전-정의-작업)에 v2 profile이 필요 | `maa init`으로 만들거나 기존 profile을 [마이그레이션](#v1-설정-마이그레이션) |
| `maa startup`, `maa closedown`, `maa fight`에서 클라이언트, 계정, 보고 옵션이 제거됨 | [profile](config.md#profile)에 작성 |
| v1과 v2 모두 `-a`와 `--addr`을 지원하지 않음 | profile에서 v1은 `connection.address`, v2는 `device.controller.address`(AVD는 `device.address`)에 주소를 설정하고 스크립트와 예약 작업에서 `-p <이름>`으로 profile을 선택 |
| `overlays/`의 파일을 더 이상 읽지 않으며, 사전 정의 작업에 해당하는 파일이 있으면 오류가 발생 | 필요한 매개변수를 명령줄이나 [사용자 정의 작업](tasks.md)에 작성한 다음 파일을 삭제 |
| `maa init`은 v2 profile을 만들며 기본 형식은 TOML | v1 작업 파일이 있으면 `--name`으로 다른 이름을 지정하거나 먼저 작업 파일을 마이그레이션 |
| `maa migrate wpf`는 v2 작업 파일을 생성 | v2 profile과 함께 사용 |
| SSH로 리소스를 업데이트하려면 `ssh`가 설치되어 있어야 하며, `passphrase`를 더 이상 읽지 않음 | ssh-agent를 사용하거나 터미널에서 암호를 입력 |
| MaaCore와 리소스의 설치 디렉터리가 업데이트할 때마다 바뀜 | 스크립트에서는 `maa dir library`, `maa dir resource`, `maa dir hot-update`로 확인 |
| `maa remainder`가 기본적으로 로컬 시간 대신 v2 profile의 게임 시간을 사용 | 로컬 시간이 필요하면 `--timezone=Local`을 추가 |
| Cargo feature `git2`, `vendored-openssl`, `vendored-libgit2`가 제거되고 내장 Git 구현이 항상 활성화됨 | 소스 코드에서 빌드할 때 `--features`를 수정 |

0.7에서 설치한 MaaCore와 리소스는 다음 업데이트까지 계속 사용할 수 있습니다. 업데이트는 새 디렉터리에 설치되고 0.7의 파일은 변경하지 않으므로 0.7로 되돌아갈 수도 있습니다. 더 이상 필요하지 않으면 `maa cleanup`을 실행하여 이 파일들을 삭제합니다.

## v1 설정 마이그레이션

한 번의 실행에서 profile과 작업 파일의 버전이 같아야 하므로 함께 마이그레이션해야 합니다. `profiles/default.toml`과 `tasks/daily.toml`을 예로 들면 다음과 같습니다:

1. 새 파일로 변환합니다. 원본 파일은 바뀌지 않으며, 주석은 옮겨지지 않습니다:

   ```bash
   cd "$(maa dir config)"
   maa migrate v1 profile profiles/default.toml profiles/main.toml
   maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
   ```

2. 명령어의 안내에 따라 profile을 확인합니다. 이전 작업 파일에 있던 클라이언트와 보고 설정은 새 profile에 작성해야 합니다:

   ```toml
   client_type = "Official"

   [report.penguin]
   enable = true
   id = "12345678"
   ```

3. 변환한 작업을 미리보기로 확인한 다음 실행합니다:

   ```bash
   maa run daily-v2 -p main --dry-run
   maa run daily-v2 -p main
   ```

모두 마이그레이션한 후에는 이전 파일을 삭제하고 새 파일의 이름을 원래대로 바꿀 수 있습니다. maa-cli는 확장자만 다른 파일 중 하나만 읽으므로, 이전 파일과 새 파일의 이름이 확장자만 달라서는 안 됩니다.

실행 중에 클라이언트를 선택하는 등 v2로 표현할 수 없는 내용이 작업 파일에 있으면, 명령어는 해당 위치를 알려 주고 파일을 생성하지 않습니다.

### v1과 v2의 차이

| v1 | v2 |
| --- | --- |
| 작업의 `variants`가 매개변수를 결정하고, 일치하는 항목이 없으면 작업을 건너뜀 | [`overrides`](tasks.md#조건에-따른-매개변수-변경)가 매개변수를 변경하고 [`if`](tasks.md#조건)가 실행 여부를 결정 |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"] }`. 기본적으로 게임 시간을 사용 |
| `StartUp`과 `CloseDown` 작업, 또는 `startup`과 `closedown` | [`start_game`과 `close_game`](tasks.md#게임-시작과-종료). 기본적으로 모든 작업 전에 게임을 시작하고 후에 종료 |
| 입력할 매개변수를 `params`에 작성 | [`inputs`](tasks.md#실행-중-입력)에 작성 |
| `StartUp`의 `account_name` | profile의 [`account`](config.md#계정) 또는 작업 파일의 [`sessions`](tasks.md#여러-계정) |
| `[connection]`과 그 안의 `preset` | [`[device]`](config.md#기기)의 `type`으로 기기를 지정. 일반 ADB 연결에는 `Generic`을 선택하고 연결 설정은 `[device.controller]`에 작성 |
| `[instance_options]`의 `touch_mode` | `device.controller.touch_mode` 기본값이 `MiniTouch`에서 `MaaTouch`로 변경. `MaaFwAdb`를 마이그레이션하면 안내 메시지를 표시하고 `MaaTouch`로 변경 |
| `[resource]`의 `global_resource`와 `platform_diff_resource` | [`client_type`](config.md#클라이언트)과 기기 종류로 결정 |
| 연결이 끊어지면 항상 다시 로그인 | [`behavior.auto_reconnect`](config.md#기타-옵션)의 기본값은 `"once"`이며 계정마다 최대 한 번 |

## `cli.toml`의 리소스 설정 마이그레이션

`cli.toml`은 마이그레이션하지 않아도 됩니다. `resource.backend`와 `[resource.remote]`는 계속 사용할 수 있으며, 백엔드 `libgit2`는 `gix`와 같습니다. [`[resource.source]`](cli-config.md#리소스)로 바꾸려면 이전 방식과 새 방식을 함께 사용할 수 없으므로 이 두 항목을 삭제해야 합니다:

```toml
[resource]
auto_update = true

# 이전에는 resource.backend와 [resource.remote]
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

## WPF GUI 작업 마이그레이션

`maa migrate wpf`는 MAA의 Windows GUI에서 내보낸 설정을 작업 파일로 변환합니다. 실험적인 기능이므로 실행하기 전에 생성된 파일을 자세히 확인하세요:

```bash
maa migrate wpf gui.json daily.yaml
maa migrate wpf gui.json daily.yaml --profile-name Default # 그중 특정 설정을 선택
```

- 기본적으로 GUI의 현재 설정을 사용합니다. 출력 파일을 생략하면 `gui.json` 옆에 `gui.toml`을 생성합니다. 같은 이름의 파일이 이미 있으면 오류가 발생합니다.
- 명령어는 GUI에서 사용하는 클라이언트를 알려 줍니다. profile의 `client_type`을 똑같이 설정해야 합니다.
- 꺼져 있는 작업은 `enable = false`로 설정하여 유지합니다.
- 이벤트 스테이지의 개방 시간은 마이그레이션할 때의 이벤트 정보를 따르며, 이후 자동으로 업데이트되지 않습니다.
- 기반시설 계획 파일의 경로는 바뀌지 않으므로 현재 컴퓨터에서 접근할 수 있는지 확인해야 합니다.

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/ko-KR/config.md
