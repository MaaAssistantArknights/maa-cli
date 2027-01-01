# 업데이트

게임 업데이트 후 MAA가 새 스테이지나 오퍼레이터를 인식하지 못하면 먼저 `maa hot-update`로 리소스를 업데이트하세요. 새로운 자동화 기능을 사용하려면 MaaCore를 업데이트하세요. 명령줄 도구인 maa-cli는 별도로 업데이트해야 합니다.

```bash
maa hot-update  # 리소스와 이벤트 정보만 업데이트
maa update      # MaaCore와 리소스 업데이트
maa self update # maa-cli 자체 업데이트
```

패키지 관리자로 설치한 MaaCore나 maa-cli는 설치할 때 사용한 패키지 관리자로 업데이트하세요. 리소스는 계속 `maa hot-update`로 업데이트할 수 있습니다.

업데이트 중에도 진행 중인 작업은 중단되지 않습니다. 다운로드에 실패해도 설치된 버전을 계속 사용할 수 있습니다. 리소스를 수정하려면 설치 디렉터리의 파일을 직접 수정하지 말고 [사용자 지정 리소스](03-profile.md#사용자-지정-리소스)를 사용하세요.

백그라운드 서비스를 사용한다면 maa-cli 업데이트 후 모든 작업이 끝날 때까지 기다렸다가 [서비스를 직접 다시 시작하세요](07-background.md#maa-cli-업데이트-후).

## 업데이트 채널

MaaCore와 maa-cli는 기본적으로 안정 버전을 사용합니다. 명령줄에서 지정한 채널은 이번 업데이트에만 적용됩니다. 예를 들어 `maa self update beta`는 Beta 채널에서 maa-cli만 업데이트하며 MaaCore나 `cli.toml`은 변경하지 않습니다.

| 구성 요소 | 선택 가능한 채널 |
| --- | --- |
| MaaCore | `Stable`, `Beta`, `Alpha`(Windows 전용) |
| maa-cli | `Stable`, `Beta`, `Nightly`(매일 빌드) |

기본 채널을 변경하려면 [업데이트 설정](#업데이트-설정)에서 `channel`을 지정하세요.

`maa self update`는 기본적으로 더 높은 버전만 설치합니다. 시험판에서 버전이 낮은 안정 버전으로 돌아가려면 `--force`를 추가하세요.

```bash
maa self update stable --force
```

## 업데이트 설정

[설정 디렉터리](03-profile.md#설정-디렉터리)에 `cli.toml`을 만들고 변경할 옵션만 작성하세요. 전체 설정과 주석은 [설정 예제][example-config]를 참고하세요.

작업 실행 전에 MaaResource를 자동으로 업데이트하려면 다음 설정을 추가하세요.

```toml
[resource]
auto_update = true
```

`resource.auto_update`는 기본적으로 꺼져 있습니다. 꺼져 있어도 maa-cli는 작업 실행 전에 [이벤트 정보](#이벤트-정보)와 일부 긴급 수정 리소스의 업데이트를 확인합니다.

## 다운로드 속도가 느릴 때

maa-cli와 리소스는 기본적으로 GitHub에서 다운로드합니다. MaaCore는 버전 목록에 지정된 다운로드 URL을 사용합니다.

MaaCore나 maa-cli 다운로드가 느리면 `cli.toml` 최상위(모든 `[테이블 이름]` 앞)에 `github_proxy`를 설정하세요. maa-cli가 GitHub 다운로드 주소 앞에 이 값을 붙입니다. 프록시가 다운로드 파일을 변조할 수 있으므로 신뢰할 수 있는 프록시만 사용하세요.

```toml
# github_proxy = "https://proxy.example.com/"
```

- 리소스 다운로드가 느리면 [Git](#git)의 `url`을 미러 저장소 주소로 변경하거나 [MirrorChyan](#mirrorchyan)을 사용하세요.
- maa-cli 최신 버전 번호를 가져올 수 없다면 `[cli]`의 `api_url`을 다른 버전 조회 주소로 변경하세요.

## MaaCore

`[core]`는 `maa install`과 `maa update`에 적용됩니다.

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `channel` | `"Stable"` | 업데이트 채널: `"Stable"`, `"Beta"`, `"Alpha"`(Windows 전용) |
| `test_time` | `3` | 기존 설정과의 호환성을 위해 허용하지만 속도를 측정하지 않습니다. |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 최신 버전 조회 주소 |

maa-cli는 같은 버전의 MaaCore 동적 라이브러리와 기본 리소스를 함께 설치합니다. 추가 리소스만 업데이트하려면 `maa hot-update`를 실행하세요.

`maa update`는 `maa install`로 설치한 MaaCore를 더 높은 버전으로만 업데이트합니다. 설치 파일이 없거나 손상되었다면 MaaCore를 사용하는 모든 작업을 중지한 뒤 `maa install --force`로 선택한 채널의 버전을 다시 설치하세요.

다운로드한 패키지의 크기 검사가 통과되면 기존 설치를 삭제합니다. 그 이후 설치가 중단되면 `maa install`을 다시 실행하세요.

## maa-cli

`[cli]`는 `maa self update`에 적용됩니다.

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `channel` | `"Stable"` | 업데이트 채널: `"Stable"`, `"Beta"`, `"Nightly"` |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 최신 버전 조회 주소 |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | 설치 패키지 다운로드 주소 |

## 리소스

MaaCore 기본 리소스는 버전별로 함께 배포됩니다. 게임 업데이트 후 새 리소스는 [MaaResource][maa-resource] 저장소에 먼저 공개됩니다. maa-cli는 별도로 다운로드한 새 리소스를 우선 사용하므로 새 MaaCore 버전이 나올 때까지 기다리지 않아도 됩니다.

`[resource]`는 작업 실행 전 자동 업데이트를 제어합니다. 리소스 다운로드 출처 설정은 `maa hot-update`, `maa install`, `maa update`에도 적용됩니다.

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `auto_update` | `false` | 작업 실행 전 리소스 자동 업데이트 여부 |
| `warn_on_update_failure` | `false` | 업데이트 실패 시 경고만 표시하고 기존 리소스를 계속 사용할지 여부 |
| `source` | Git | 리소스 출처: [Git](#git) 또는 [MirrorChyan](#mirrorchyan) |

### Git

기본적으로 Git으로 리소스를 다운로드합니다. 저장소나 브랜치를 변경하려면 `[resource.source]`에서 `url` 또는 `branch`를 설정하세요.

```toml
[resource.source]
type = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
# branch = "main"
# ssh_key = "~/.ssh/id_ed25519"
```

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `backend` | `"gix"` | 기본값은 내장 `gix`입니다. `"git"`으로 설정하면 시스템에 Git 2.41 이상이 필요합니다. Git을 찾을 수 없으면 업데이트에 실패합니다. |
| `url` | GitHub의 MaaResource | 저장소 주소. HTTPS 및 SSH 지원 |
| `branch` | 저장소 기본 브랜치 | 브랜치 이름 |
| `ssh_key` | `ssh` 기본 키 | SSH 주소 사용 시 개인 키 경로 |

HTTPS로 다운로드할 때 내장 `gix` 백엔드는 Git의 `http.proxy` 설정을 사용합니다. 빈 문자열로 설정하면 프록시가 비활성화됩니다. 프록시를 거치지 않고 직접 연결할 호스트는 `NO_PROXY` 환경 변수로 지정할 수 있습니다.

SSH 주소를 사용하려면 `ssh`가 설치되어 있어야 합니다. 개인 키에 암호가 있으면 `ssh`가 터미널에서 입력을 요청합니다. 예약 작업은 대화형 입력이 불가능하므로 `ssh-agent`를 미리 설정하세요.

### MirrorChyan

GitHub 대신 외부 다운로드 서비스인 [MirrorChyan](https://mirrorchyan.com/zh/projects?rid=MAA)에서 리소스를 다운로드하려면 유효한 CDK가 필요합니다. CDK를 평문으로 저장하지 않도록 환경 변수나 비밀번호 관리자를 사용하는 것이 좋습니다.

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MAA_MIRRORCHYAN_CDK" }
check_interval = 600
```

| `cdk` 설정 예시 | 출처 |
| --- | --- |
| `{ env = "MAA_MIRRORCHYAN_CDK" }` | 환경 변수. [예약 실행](07-background.md#실행-환경)에서는 변수 이름이 `MAA_`로 시작해야 함 |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | 명령 출력. 예: 비밀번호 관리자에서 읽기 |
| `"CDK"` | 설정 파일에 평문으로 저장 |
| `true` | 매번 터미널에서 입력. `--batch`에서는 사용 불가 |

`check_interval`은 리소스 업데이트를 자동으로 확인하는 최소 간격(초)입니다. 기본값은 `600`이며 `0`이면 매번 확인합니다. `maa hot-update`를 직접 실행하면 항상 즉시 MirrorChyan 리소스를 확인합니다.

## 이벤트 정보

이벤트 정보에는 현재 열린 이벤트와 스테이지가 기록되며 [`on_side_story`](06-tasks.md#조건) 조건을 판단할 때 사용됩니다. `--dry-run` 미리보기와 `maa closedown`은 업데이트를 실행하지 않습니다. 다운로드에 실패하면 maa-cli가 경고를 표시하고 로컬 파일을 계속 사용합니다.

`[hot_update]`는 이벤트 정보와 일부 긴급 수정 리소스의 업데이트를 제어합니다. MirrorChyan 설정과 달리 여기서 지정한 확인 간격은 직접 실행한 `maa hot-update`에도 적용됩니다.

`maa hot-update`는 이 파일들과 MaaResource를 동시에 업데이트합니다. 파일 다운로드에 실패하면 MaaResource 업데이트가 끝날 때까지 기다린 후 오류를 보고합니다. 성공한 업데이트는 그대로 유지됩니다.

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | 다운로드 주소 |
| `check_interval` | `600` | 업데이트 확인 최소 간격(초). `0`이면 매번 확인 |

[example-config]: ../../examples/cli.toml
[maa-resource]: https://github.com/MaaAssistantArknights/MaaResource
