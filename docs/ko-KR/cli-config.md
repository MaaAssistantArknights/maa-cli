# CLI 설정

`$MAA_CONFIG_DIR/cli.toml`은 MaaCore, 리소스, maa-cli를 어떻게 설치하고 업데이트할지 지정하며, `$MAA_CONFIG_DIR`은 [설정 디렉터리](config.md)입니다. 모든 필드는 생략할 수 있으며, 이 파일이 없으면 모두 기본값을 사용합니다. 예를 들어 베타 버전의 MaaCore를 사용하고 작업을 실행할 때마다 리소스를 업데이트하려면 다음과 같이 작성합니다:

```toml
[core]
channel = "Beta"

[resource]
auto_update = true
```

주석이 있는 전체 예시는 [예시 설정][example-config]을 참고하세요.

## 다운로드가 느린 경우

GitHub 접속이 느리면 다음 방법을 사용할 수 있습니다:

- **MaaCore와 maa-cli의 패키지**: `github_proxy`로 GitHub 프록시를 설정합니다. 모든 GitHub Release 다운로드 주소 앞에 이 주소를 붙입니다.

  ```toml
  github_proxy = "https://gh-proxy.org/"
  ```

- **리소스**: [MirrorChyan](#mirrorchyan)을 사용하거나 `url`에 미러 저장소를 설정합니다.

  ```toml
  [resource.source]
  type = "git"
  url = "https://example.com/MaaResource.git"
  ```

- **maa-cli의 버전 정보**: `cli.api_url`에 다른 주소를 설정합니다.

## MaaCore

`[core]`는 `maa install`과 `maa update`에 사용됩니다:

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `channel` | `"Stable"` | 업데이트 채널. `"Stable"`, `"Beta"`, `"Alpha"` 중 하나이며, `"Alpha"`는 Windows만 지원 |
| `test_time` | `3` | 다운로드 전에 각 미러의 속도를 측정하는 시간(초). `0`이면 측정하지 않음 |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 최신 버전을 조회하는 주소 |
| `components.library` | `true` | MaaCore의 동적 라이브러리를 설치할지 여부 |
| `components.resource` | `true` | MaaCore에 포함된 리소스를 설치할지 여부 |

`components`는 그중 일부를 직접 관리할 때 사용합니다. 두 버전이 다르면 정상적으로 동작하지 않을 수 있으므로 보통은 수정할 필요가 없습니다.

## maa-cli

`[cli]`는 `maa self update`에 사용됩니다:

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `channel` | `"Stable"` | 업데이트 채널. `"Stable"`, `"Beta"`, `"Nightly"` 중 하나 |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 최신 버전을 조회하는 주소 |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | 패키지를 다운로드하는 주소 |
| `components.binary` | `true` | maa-cli의 실행 파일을 설치할지 여부 |

## 리소스

MaaCore에는 기본 리소스가 포함되어 있습니다. `[resource]`는 게임 업데이트에 맞춘 리소스를 MaaResource에서 어떻게 가져올지 지정하며, `maa hot-update`, `maa install`, `maa update`에 사용됩니다:

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `auto_update` | `false` | 작업을 실행할 때마다 리소스를 업데이트할지 여부 |
| `warn_on_update_failure` | `false` | 업데이트에 실패하면 경고만 표시하고 설치된 리소스를 계속 사용할지 여부 |
| `source` | Git으로 업데이트 | 리소스를 가져올 곳. Git 또는 MirrorChyan |

### Git

```toml
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
ssh_key = "~/.ssh/id_ed25519"
```

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `backend` | `"git"` | `"git"`은 시스템의 `git` 명령어를 사용하며, 설치되어 있지 않으면 내장된 `"gix"`를 사용 |
| `url` | GitHub의 MaaResource | 저장소의 주소. HTTPS와 SSH를 지원 |
| `branch` | 저장소의 기본 브랜치 | 사용할 브랜치 |
| `ssh_key` | `ssh`의 기본 키 | SSH 주소를 사용할 때의 개인 키 |

SSH 주소를 사용하려면 `ssh`가 설치되어 있어야 합니다. 개인 키에 암호가 있으면 `ssh`가 터미널에서 암호를 묻습니다. 무인으로 실행할 때는 ssh-agent를 사용하세요.

### MirrorChyan

[MirrorChyan](https://mirrorchyan.com/en/projects?rid=MAA)은 제3자가 운영하는 다운로드 서비스이며 유효한 CDK가 필요합니다:

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MIRRORCHYAN_CDK" }
check_interval = 600
```

`cdk`는 다음과 같이 쓸 수 있습니다:

| 형식 | 의미 |
| --- | --- |
| `{ env = "MIRRORCHYAN_CDK" }` | 환경 변수에서 읽기. 예약 실행할 때는 해당 환경에도 이 변수를 설정해야 함 |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | 명령어의 출력을 사용. 예를 들어 비밀번호 관리자에서 읽기 |
| `"CDK"` | 설정 파일에 직접 작성 |
| `true` | 매번 터미널에서 입력. `--batch`에는 사용할 수 없음 |

`check_interval`은 작업을 실행할 때 업데이트를 확인하는 최소 간격(초)입니다. 기본값은 `600`이며 `0`이면 매번 확인합니다. `maa hot-update`는 항상 확인합니다.

`source`의 종류, `url`, `branch`를 변경하면 다음 업데이트부터 적용됩니다.

## 이벤트 정보

이벤트 정보와 일부 긴급 업데이트 리소스는 `resource.auto_update`와 관계없이 작업을 실행할 때마다 자동으로 업데이트됩니다. 업데이트에 실패하면 경고만 표시하고 기존 파일을 계속 사용합니다. `[hot_update]`는 다운로드 방식을 지정합니다:

| 필드 | 기본값 | 설명 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | 다운로드 주소 |
| `check_interval` | `600` | 업데이트를 확인하는 최소 간격(초). `0`이면 매번 확인 |

[example-config]: ../../crates/maa-cli/config_examples
