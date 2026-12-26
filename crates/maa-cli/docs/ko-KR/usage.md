# 사용법

작업을 실행하기 전에 [MaaCore를 설치](install.md#maacore-설치)하고 `maa init`으로 [profile](config.md#profile)을 만들어야 합니다.

## 사전 정의 작업

| 명령어 | 동작 |
| --- | --- |
| `maa startup` | 게임을 시작하고 로그인하여 메인 화면까지 진입 |
| `maa closedown` | 게임을 종료. Waydroid에서는 `--runtime`을 추가하면 Waydroid도 함께 중지 |
| `maa fight [스테이지]` | 스테이지를 반복. 예: `maa fight 1-7`. 생략하면 현재 또는 마지막 스테이지를 반복 |
| `maa copilot <파일>...` | [자동지휘 파일](#자동지휘-파일)에 따라 전투. 여러 파일을 차례대로 실행 가능 |
| `maa ssscopilot <파일>` | 자동지휘 파일에 따라 보안 파견을 실행 |
| `maa paradoxcopilot <파일>...` | 자동지휘 파일에 따라 패러독스 시뮬레이션을 실행 |
| `maa roguelike <테마>` | 통합 전략. 테마는 `Phantom`, `Mizuki`, `Sami`, `Sarkaz`, `JieGarden` 중 하나 |
| `maa reclamation <테마>` | 생존 연산. 테마는 `Tales` |

각 작업의 옵션은 `maa <작업> --help`로 확인할 수 있습니다. 예를 들어 게임을 시작하고, 이성 회복제를 최대 3개 사용하여 BB-7을 반복한 다음, 게임을 종료하려면 다음과 같이 입력합니다:

```bash
maa startup && maa fight BB-7 -m 3 && maa closedown
```

클라이언트, 계정, 보고 설정은 profile에서 읽습니다. `maa startup`만 게임을 시작하고 계정을 전환하며, 다른 명령어는 현재 게임을 그대로 조작합니다.

### 자동지휘 파일

자동지휘 파일에는 오퍼레이터를 배치하는 순서가 담겨 있습니다. [prts.plus](https://prts.plus)의 파일이나 로컬 파일을 사용할 수 있습니다:

| 형식 | 의미 |
| --- | --- |
| `prts://12345` | 번호가 12345인 파일 |
| `prts://s12345` | 번호가 12345인 파일 모음. `maa ssscopilot`에는 사용할 수 없음 |
| `./12345.json` | 로컬 파일 |

`maa copilot`을 시작하는 화면과 편성 방법은 파일의 개수에 따라 다릅니다:

- **파일이 하나일 때**: "작전 개시" 버튼이 있는 편성 화면에서 시작합니다. 기본적으로 직접 편성해야 하며, 실행하기 전에 파일에서 사용하는 오퍼레이터를 보여 줍니다. `--formation`을 추가하면 현재 편성을 비우고 자동으로 편성합니다.
- **파일이 여러 개이거나 파일 모음일 때**: 해당 스테이지가 있는 지도 화면에서 시작합니다. 스테이지를 차례대로 찾아 자동으로 편성하므로 모든 스테이지가 같은 지도에 있어야 합니다.

`--raid`는 하드 모드 실행 여부를 지정합니다:

- `normal`: 일반 모드만 실행. 기본값
- `raid`: 하드 모드만 실행
- `both`: 일반 모드와 하드 모드를 한 번씩 실행
- `auto`: 각 파일에 지정된 난이도로 실행. 지정되지 않으면 일반 모드로 실행

`maa ssscopilot`은 처음 준비 단계를 직접 마친 다음, "작전 배치" 버튼이 있는 스테이지 상세 화면에서 시작합니다.

## 사용자 정의 작업

사용자 정의 작업은 여러 작업을 파일 하나에 작성하여 차례대로 실행합니다. 작성 방법은 [사용자 정의 작업](tasks.md)을 참고하세요. `maa run`에 확장자를 제외한 파일 이름을 입력하여 실행합니다:

```bash
maa run daily              # tasks 디렉터리의 daily.yaml 실행
maa run daily --dry-run    # 실행하지 않고 미리보기만 표시
maa run daily -p mumu      # 이름이 mumu인 profile 사용
maa run daily -S stage=1-7 # id가 stage인 입력에 미리 답하기
```

### 미리보기

`--dry-run`은 계정별로 실행할 작업과 최종 매개변수, 또는 작업을 건너뛰는 이유를 보여 줍니다. 기기에는 연결하지 않습니다. 작업 파일을 수정한 뒤 결과를 확인할 때 사용할 수 있습니다:

```text
Account 1**4
- StartUp: {"start_game_enabled":true,"client_type":"Official","account_name":"1**4"}
- Fight: {"stage":"CE-6","client_type":"Official","server":"CN"}
  overrides[0] applies
- Mall: skipped, condition not met: time_from: "16:00:00"
Close the game
```

계정과 보고용 ID는 첫 글자와 마지막 글자만 표시됩니다.

### 예약 실행

cron 같은 도구로 예약 실행할 때는 `--batch`를 추가하여 모든 입력에 기본값을 사용하고, 로그를 파일에 기록합니다. 예를 들어 매일 8:00와 20:00에 `daily`를 실행하려면 다음과 같이 설정합니다:

```text
0 8,20 * * * /path/to/maa run daily --batch -v --log-file
```

예약 작업의 환경 변수는 보통 터미널과 다릅니다. 이 때문에 `adb`나 설정 파일을 찾지 못하면 profile의 `adb_path`에 전체 경로를 입력하고 환경 변수 `MAA_CONFIG_DIR`을 설정하세요.

## 공통 옵션

다음 옵션은 사전 정의 작업과 `maa run`에 사용할 수 있습니다:

| 옵션 | 동작 |
| --- | --- |
| `-p <이름>` | `profiles` 디렉터리의 다른 profile을 사용. 기본값은 `default` |
| `-a <주소>` | profile의 `address` 대신 다른 기기 주소를 사용 |
| `--dry-run` | 실행할 작업을 미리보기만 표시 |
| `--batch` | 입력을 요청하지 않고 모두 기본값을 사용 |
| `--no-auto-reconnect` | 게임 연결이 끊어져도 다시 로그인하지 않음 |
| `--no-summary` | 작업 요약을 출력하지 않음 |

## 작업 중지

`Ctrl+C`를 누르면 현재 작업을 중지하고 종료하며, 게임은 현재 상태로 남습니다. 한 번 더 누르면 작업이 중지되기를 기다리지 않고 즉시 종료합니다.

작업이나 연결이 실패하거나 도중에 중지하면 명령어는 0이 아닌 상태로 종료합니다. 따라서 `&&`로 여러 명령어를 연결할 수 있습니다.

## 작업 요약

실행이 끝나면 각 작업의 시작 시간, 종료 시간, 결과를 출력합니다. 계정이 여러 개이면 계정별로 묶어서 출력합니다:

```text
Summary
----------------------------------------
[Fight] 22:55:25 - 23:00:23 (4m 58s) Completed
Fight AP-5 4 times, drops:
1. 구매증명서 × 41, 용문폐 × 720
2. 구매증명서 × 42, 용문폐 × 720
total drops: 구매증명서 × 83, 용문폐 × 1440
```

다음 작업은 자세한 결과를 출력합니다:

- 이성 사용: 스테이지, 횟수, 사용한 이성 회복제, 드롭
- 기반시설: 제조소와 무역소의 생산품, 각 시설의 오퍼레이터
- 공개모집: 매번의 태그, 레어도, 모집 여부
- 통합 전략: 탐험 횟수와 투자 횟수

## 로그

기본적으로 경고와 오류만 출력합니다. `-v`는 작업의 진행 상황을 출력하며, `-vv`처럼 `v`를 추가할수록 더 자세해집니다. `-q`는 그 반대입니다. 환경 변수 `MAA_LOG`로도 로그 수준을 설정할 수 있으며, 값은 `Error`, `Warn`, `Info`, `Debug`, `Trace` 중 하나입니다.

로그는 기본적으로 터미널에 출력됩니다. `--log-file`은 로그 디렉터리에 현재 시간을 이름으로 하는 파일을 만들어 기록하고, `--log-file=<경로>`는 지정한 파일에 기록합니다. 로그 디렉터리는 `maa dir log`로 확인할 수 있습니다.

각 줄의 앞에는 기본적으로 시간과 수준이 표시됩니다. 환경 변수 `MAA_LOG_PREFIX`를 `Never`로 설정하면 표시하지 않고, `Auto`로 설정하면 파일에 기록할 때만 표시합니다.

### MaaCore의 로그

MaaCore에는 인식과 클릭의 세부 정보를 기록하는 자체 로그가 있습니다. 작업이 예상대로 실행되지 않을 때 확인할 수 있습니다. 로그는 기기별로 로그 디렉터리 옆의 `devices/<기기>/debug/asst.log`에 저장됩니다. 예를 들어 Linux에서는 다음과 같습니다:

```text
~/.local/state/maa/debug/                                  # maa dir log
~/.local/state/maa/devices/127.0.0.1_5555/debug/asst.log   # 주소가 127.0.0.1:5555인 기기
~/.local/state/maa/devices/waydroid/debug/asst.log         # Waydroid
```

## 업데이트

```bash
maa update      # MaaCore와 리소스 업데이트
maa hot-update  # 리소스와 이벤트 정보만 업데이트
maa self update # maa-cli 자체 업데이트
```

- 이벤트 정보는 작업을 실행할 때마다 자동으로 업데이트됩니다. 리소스도 자동으로 업데이트할 수 있습니다. [`resource.auto_update`](cli-config.md#리소스)를 참고하세요.
- 업데이트는 실행 중인 작업에 영향을 주지 않으며, 업데이트에 실패해도 설치된 버전을 계속 사용할 수 있습니다.
- MaaCore와 리소스의 설치 디렉터리에 있는 파일은 여러 버전이 공유하므로 직접 수정하지 마세요. 리소스를 수정하려면 [사용자 정의 리소스](config.md#사용자-정의-리소스)를 사용하세요.
- 패키지 관리자로 설치한 maa-cli와 MaaCore는 패키지 관리자로 업데이트해야 합니다.
- `maa self update`는 더 새로운 버전만 설치합니다. 사전 출시 버전에서 안정 버전으로 돌아가려면 `maa self update stable --force`를 사용하세요.

## 기타 명령어

| 명령어 | 동작 |
| --- | --- |
| `maa list` | 모든 사용자 정의 작업을 나열 |
| `maa activity [클라이언트]` | 현재 열려 있는 이벤트와 스테이지를 표시. 기본값은 중국 공식 서버 |
| `maa remainder <주기>` | [사용자 정의 주기](tasks.md#사용자-정의-주기)에서 오늘의 나머지를 계산. 기본적으로 게임 시간을 사용 |
| `maa dir <디렉터리>` | 디렉터리의 경로를 출력. 예를 들어 `maa dir config`는 설정 디렉터리를 출력 |
| `maa version` | maa-cli와 MaaCore의 버전을 표시 |
| `maa init` | profile 생성 |
| `maa convert <입력> [출력]` | 설정 파일의 형식을 TOML, YAML, JSON 사이에서 변환 |
| `maa import <파일 또는 URL>` | 파일을 설정 디렉터리로 가져오기. 종류는 `-t`로 지정하며 기본값은 작업 파일 |
| `maa migrate` | [이전 설정 마이그레이션](migration.md) |
| `maa cleanup` | 캐시, 로그, 디버그 파일과 0.7이 남긴 사용하지 않는 파일을 삭제. 사용 중인 기기의 파일은 제외. 먼저 파일 목록을 표시하고, Enter를 누르면 삭제 |

다른 옵션은 `maa help <명령어>`로 확인할 수 있습니다.
