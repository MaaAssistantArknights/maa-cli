# 사용자 지정 작업

실행할 순서대로 작업을 한 파일에 작성하고 [설정 디렉터리](03-profile.md#설정-디렉터리)의 `tasks` 하위 디렉터리에 저장하세요. 확장자를 뺀 파일 이름이 작업 이름입니다.

작업 파일을 처음 작성한다면 [빠른 시작의 `daily.yaml`](02-quickstart.md#사용자-지정-작업)부터 시작하세요. 수정한 뒤 `maa run daily --dry-run`으로 [작업을 미리 확인](05-commands.md#사용자-지정-작업)하세요.

| 하려는 일 | 방법 |
| --- | --- |
| 항상 1-7 반복 | [`params`](#기본-구조)에 `stage` 설정 |
| 월요일에만 작전 수행 | [`if`](#조건)로 작전 요일 제한 |
| 월요일에는 1-7, 그 외에는 다른 스테이지 반복 | [`overrides`](#조건에-따라-매개변수-변경하기)로 조건에 따라 스테이지 변경 |
| 실행할 때마다 스테이지 선택 | [`inputs`](#실행-시-매개변수-입력하기)에 `stage` 정의 |
| 이번에 돌 스테이지를 명령줄에서 지정 | [`-S`](#응답-미리-지정하기)로 미리 응답 |
| 아침과 저녁에 서로 다른 스테이지 반복 | [예약 일정별로](07-background.md#예약-일정에-매개변수-전달하기) 다른 스테이지 지정 |
| 여러 계정에 순서대로 로그인 | [`sessions`](#여러-계정-사용하기)에서 계정별로 설정 |

## 기본 구조

아래 예시는 1-7 작전, 크레딧 상점 구매, 보상 수령을 차례로 수행합니다.

```yaml
version: 2
start_game: true # 작업 전 게임 실행 및 로그인. 기본값 true
close_game: true # 모든 작업이 끝나면 게임 종료. 기본값 true

tasks:
  - type: Fight    # 작업 유형
    name: 이성 소모 작전 # 표시 이름. 기본값은 작업 유형
    params:        # 작업 매개변수
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [招聘许可, 龙门币]
  - type: Award
```

`tasks`의 각 항목에서 `type`으로 작업 유형을, `name`으로 표시 이름을, `params`로 매개변수를 지정합니다. `type`은 대소문자를 구분합니다. `Fight`, `SSSCopilot`처럼 [MAA 연동 문서][task-types]에 나온 표기대로 입력하세요.

- 작업은 기본적으로 활성화됩니다. 작업을 잠시 건너뛰려면 해당 작업의 `params`에 `enable: false`를 설정하세요.
- `filename`에는 파일 이름만 입력해도 됩니다. 기반시설 배치 계획은 `$MAA_CONFIG_DIR/infrast`에, 보안 파견 공략은 `$MAA_CONFIG_DIR/ssscopilot`에 넣으세요. 둘 다 JSON 형식입니다.
- `Copilot`의 `filename`, `copilot_list`, `operbox_data_path`에 지정한 상대 경로는 `$MAA_CONFIG_DIR/copilot`을 기준으로 합니다. `ParadoxCopilot`의 `filename`과 `list`는 `$MAA_CONFIG_DIR/paradoxcopilot`을 기준으로 합니다. 절대 경로는 그대로 사용합니다.
- 클라이언트와 데이터 전송은 [프로필](03-profile.md#프로필)에서 일괄 설정합니다. 작업 매개변수에는 `client_type`, `server`, `report_to_penguin`, `penguin_id`, `report_to_yituliu`, `yituliu_id`를 사용할 수 없습니다.

maa-cli는 매개변수 이름, 자료형, 범위, 목록 항목을 검사합니다. 예를 들어 `formation_index`가 `0`이면 현재 편성을 유지하고 `1`부터 `4`까지는 해당 편성을 선택합니다. `Copilot`에서 `filename`으로 작전 하나를 지정한 경우에만 `loop_times`를 `1` 이상으로 설정할 수 있습니다. `copilot_list`도 함께 지정하면 `filename`의 작전만 실행합니다. 기반시설의 `threshold`는 `0`부터 `1`까지입니다. 공개모집의 `recruitment_time`에는 3~6성별로 60~540분을 지정합니다. 고정값, 조건별 덮어쓰기, 질문의 기본값과 선택지, 답변에 같은 제한이 적용됩니다. `params`, `inputs`, `overrides`에 해당 작업이 지원하지 않는 매개변수를 지정하면 오류가 발생합니다.

YAML과 JSON에서 선택 매개변수의 값을 `null`로 지정하면 해당 매개변수를 생략한 것과 같습니다. 예를 들어 `overrides`에 `times: null`을 지정하면 기존 전투 횟수가 유지됩니다.

`overrides`를 적용하고 답변을 처리한 후 maa-cli는 실행할 작업의 매개변수 조합을 검사합니다. 예를 들어 `Roguelike`의 `mode: 5`는 `theme: Sami`에서만 사용할 수 있습니다. `maa run daily --dry-run`으로 미리 확인할 수 있습니다. 구버전 리소스에서 자동 전투가 최대 6회로 제한되는 등 리소스에 따른 제한은 MaaCore가 검사합니다.

## 게임 시작과 종료

기본적으로 maa-cli는 작업을 시작하기 전에 게임을 실행하고 로그인하며 모든 작업이 끝나면 게임을 종료합니다. 이 동작을 바꾸려면 파일 최상위의 다음 필드를 수정하세요. `tasks`에 `StartUp`이나 `CloseDown`을 추가하면 오류가 발생합니다.

| 필드 | 기본값 | `false`로 설정한 경우 |
| --- | --- | --- |
| `start_game` | `true` | 게임을 새로 실행하지 않고 실행 중인 게임을 바로 조작 |
| `close_game` | `true` | 작업이 끝나도 게임을 계속 실행 |

모든 조건이 맞지 않는 등 실행할 작업이 없으면 게임을 시작하지 않습니다. 개별 작업이 실패해도 다음 작업은 계속 진행하며 마지막에는 `close_game` 설정을 따릅니다. `Ctrl+C`로 중단하면 게임은 켜진 상태로 남습니다.

게임만 시작하거나 종료하려면 `maa startup` 또는 `maa closedown`을 사용하세요.

## 조건

작업에 `if`를 지정하면 조건을 충족하지 않을 때 해당 작업을 건너뜁니다. 모든 조건은 실행을 시작할 때 한 번만 판단합니다. 다음 예시는 현지 시각으로 매일 16:00부터 자정 사이에만 크레딧 상점에서 상품을 구매합니다.

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

| 조건 | 예시 |
| --- | --- |
| 특정 요일 | `{ weekdays: [Mon, Wed, Fri] }` |
| 매일 특정 시간대 | `{ time_from: "16:00", time_until: "23:00" }` |
| 특정 기간 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| [사용자 지정 주기](#사용자-지정-주기)의 특정 날짜 | `{ divisor: 3, remainder: 1 }` |
| 진행 중인 이벤트가 있는지 여부 | `{ on_side_story: true }` |
| 모든 조건 충족 | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| 하나 이상 충족 | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| 조건 불충족 | `{ not: { weekdays: [Sat, Sun] } }` |

각 `if`에는 한 종류의 조건만 작성할 수 있습니다. 여러 조건을 조합할 때 모두 충족해야 한다면 `all`, 하나 이상 충족하면 된다면 `any`를 사용하세요.

시간과 날짜 범위는 시작 시점은 포함하고 종료 시점은 제외합니다. 시작이나 종료만 지정할 수도 있습니다. 시간 범위는 자정을 넘길 수 있습니다. 예를 들어 `{ time_from: "22:00", time_until: "04:00" }`은 당일 22:00부터 다음 날 04:00까지입니다.

`on_side_story`는 이벤트 정보를 사용합니다. maa-cli가 작업 실행 시 자동으로 다운로드하며 `maa hot-update`로 직접 업데이트할 수도 있습니다. 진행 중인 이벤트는 `maa activity`로 확인하세요(한국 서버: `maa activity YoStarKR`).

### 시간대

조건은 기본적으로 PC의 시간대를 사용하며 하루는 00:00에 시작합니다. `timezone`으로 다음 값을 지정할 수 있습니다.

| `timezone` | 사용하는 시각 | 하루의 시작 |
| --- | --- | --- |
| 생략 또는 `Local` | PC의 시간대 | 00:00 |
| `Game` | 프로필 [클라이언트](03-profile.md#클라이언트) 서버의 게임 시각 | 04:00 |
| 정수(-12~14) | UTC 시차(시간), 예: `8`은 UTC+8 | 00:00 |

게임 시각으로 화요일인지 판단하는 예입니다(중국 공식 서버에서는 화요일 03:00도 아직 월요일로 계산합니다).

```yaml
if: { weekdays: [Tue], timezone: Game }
```

작업 파일의 `timezone`에는 `Official` 같은 클라이언트 이름을 지정할 수 없습니다. `all`, `any`, `not`으로 조건을 조합할 때는 각 하위 조건에 `timezone`을 따로 설정하세요.

### 사용자 지정 주기

며칠마다 반복하는 작업은 `divisor`로 주기 일수를, `remainder`로 주기 내 날짜를 지정합니다(0부터 시작). 예를 들어 `{ divisor: 3, remainder: 1 }`은 3일 주기의 두 번째 날마다 참입니다.

현지 시각 기준으로 3일 주기에서 오늘의 `remainder`를 확인합니다.

```bash
maa remainder 3
```

조건에 `timezone`을 설정했다면 조회할 때도 `--timezone`으로 같은 시각을 지정하세요. `Local`이나 정수는 그대로 쓰고 `Game`은 클라이언트 이름으로 바꿉니다. 예를 들어 중국 공식 서버는 `maa remainder 3 --timezone Official`을 실행합니다.

## 조건에 따라 매개변수 변경하기

`overrides`로 특정 조건에서 작업 매개변수를 변경할 수 있습니다. 각 항목의 `if`에 조건을, `params`에 변경할 매개변수를 지정하세요. 기본적으로 조건에 맞는 첫 항목만 적용하며 일치하는 항목이 없으면 원래 매개변수로 실행합니다.

이벤트 기간에는 게임에서 현재 또는 마지막으로 선택한 스테이지를 사용하고, 이벤트가 없을 때는 화·목·토요일에 CE-6, 나머지 요일에 1-7을 선택하는 예입니다. 스테이지는 게임 날짜로 열리므로 요일로 스테이지를 고르는 `weekdays` 조건에는 `timezone: Game`을 추가하세요.

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
      - if: { weekdays: [Tue, Thu, Sat], timezone: Game }
        params: { stage: CE-6 }
```

### 여러 조건을 동시에 적용하기

`override_strategy`를 `merge`로 설정하면 조건에 맞는 모든 설정을 순서대로 적용합니다. 다음 예시에서는 게임 날짜 기준 화·목·토요일에 CE-6을 선택하고 현지 날짜 기준 주말에는 하루 안에 만료되는 이성 회복제를 사용합니다. 토요일에는 두 설정이 모두 적용됩니다.

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat], timezone: Game }
        params: { stage: CE-6 }
      - if: { weekdays: [Sat, Sun] }
        params: { medicine_expire_days: 1 }
```

같은 매개변수가 여러 번 나오면 `drops` 같은 객체는 하위 항목까지 단계별로 병합하고 배열을 포함한 나머지 값은 뒤에 나온 값을 사용합니다.

## 실행 시 매개변수 입력하기

실행할 때 지정할 매개변수는 `inputs`에 작성합니다. 키는 매개변수 이름입니다. 다음은 목록에서 스테이지를 선택한 뒤 이성 회복제 수량을 입력하는 예입니다.

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage               # 미리 응답할 때 사용할 ID
        description: 작전 스테이지 # 입력 안내 문구. 기본값은 매개변수 이름
        options:                # 선택 가능한 값. 설명 추가 가능
          - "1-7"
          - { value: CE-6, description: 용문폐 }
        default_index: 1        # 기본 선택지 번호. 1부터 시작
        allow_custom: true      # 목록에 없는 값 입력 허용. 기본값 false
      medicine:
        id: medicine
        default: 0              # 기본값
```

`enable`에 입력이 필요하면 maa-cli가 먼저 값을 묻습니다. 그다음 나머지 매개변수는 작업에 정의된 순서로 묻습니다. 설정 파일에서 항목의 순서를 바꿔도 질문 순서는 바뀌지 않습니다. Enter를 누르면 기본값이 적용되며 기본값이 없으면 값을 입력해야 합니다.

### 입력 자료형과 기본값

- `options`가 있으면 `default_index`로 기본 선택지를 지정하고, 없으면 `default`로 기본값을 지정합니다.
- 입력값의 자료형은 작업 매개변수에 따라 정해집니다. 예를 들어 `times: {}`로 설정하면 기본값 없이 전투 횟수를 묻습니다. `enable`과 같은 불리언 매개변수는 예 또는 아니요로만 답할 수 있으며 `options`를 지정할 수 없습니다.
- 작업의 `params`와 `inputs`에 같은 매개변수를 지정할 수 없습니다. [조건에 따라 입력을 건너뛸 수 있습니다](#조건에-따라-입력-건너뛰기).

`--batch`를 사용하거나 터미널이 없는 환경에서 실행하면 입력을 요청하지 않습니다. 미리 응답하지 않은 항목은 기본값을 사용하며 기본값이 없으면 오류가 발생합니다.

### 응답 미리 지정하기

`-S <id>=<값>`으로 응답을 지정하면 실행할 때 해당 항목을 묻지 않습니다. 예를 들어 [빠른 시작](02-quickstart.md#사용자-지정-작업)의 `daily`에는 `id: stage`가 정의되어 있으므로 다음과 같이 스테이지를 지정할 수 있습니다.

```bash
maa run daily -S stage=1-7
```

한 명령에서 `-S`를 여러 번 사용할 수 있습니다. [위의 입력 항목 두 개가 있는 예시](#실행-시-매개변수-입력하기)를 `tasks/fight.yaml`로 저장하면 스테이지와 이성 회복제 사용 한도를 동시에 지정할 수 있습니다.

```bash
maa run fight -S stage=1-7 -S medicine=3
```

작업 파일에 해당 `id`가 없으면 오류가 발생합니다. 작업을 건너뛰는 등의 이유로 응답이 사용되지 않으면 경고가 표시됩니다.

### 조건에 따라 입력 건너뛰기

`overrides`의 각 항목에는 `if`와 `params`만 지정할 수 있습니다. 조건이 맞으면 해당 질문을 건너뛰고 미리 지정한 답변보다 고정값을 우선합니다. 다음 예시에서는 이벤트 기간에 스테이지를 묻지 않고 일요일에는 이성 회복제 사용 한도를 5개로 고정합니다.

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # 이벤트 기간에는 스테이지 선택 생략
      - if: { on_side_story: true }
        params: { stage: "" }
      # 일요일에는 이성 회복제 수량을 묻지 않음
      - if: { weekdays: [Sun] }
        params: { medicine: 5 }
```

이전 설정에서 `overrides` 안에 `inputs`를 사용했다면 질문을 작업의 `inputs`로 옮기세요. 조건에 따라 기본값이나 선택지를 달리하려면 `if` 조건이 서로 겹치지 않도록 작업을 나누세요.

## 여러 계정 사용하기

`sessions`에 계정을 나열하면 maa-cli가 순서대로 로그인해 작업을 수행합니다. 로그인에 실패하면 해당 계정을 건너뛰고 다음 계정으로 넘어갑니다. `account`는 [프로필의 계정](03-profile.md#계정)과 같은 방식으로 작성합니다. `sessions`를 설정하면 프로필의 `account`는 무시됩니다.

계정을 전환하려면 다시 로그인해야 하므로 `start_game: false`를 설정할 수 없습니다. 한국 서버는 계정 전환을 지원하지만 글로벌 서버와 일본 서버는 지원하지 않습니다. 한 작업 파일의 계정은 모두 같은 서버에 있어야 합니다. 중국 공식 서버와 Bilibili 서버는 프로필을 따로 만들고 각각 실행하세요.

다음 예시에서 처음 두 계정은 이성 소모 작전과 크레딧 상점 구매를 모두 수행합니다. 첫 번째 계정은 실행 시 스테이지를 선택하고 두 번째 계정은 CE-6으로 고정합니다. 세 번째 계정은 공개모집만 수행합니다.

```yaml
version: 2

tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
  - type: Mall
    params: { shopping: true }

sessions:
  - account: "1234"
  - account: "5678"
    set: { stage: CE-6 } # ID가 stage인 입력 항목에 응답
  - account: "9012"
    tasks:               # 위의 tasks 전체를 대체
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- 기본적으로 최상위 `tasks`를 실행합니다. 계정에 `tasks`를 작성하면 최상위 작업 목록 전체를 대체합니다.
- `set`으로 입력 `id`별 응답을 해당 계정에 미리 지정합니다. 명령줄의 `-S`는 모든 계정에 적용되며 `set`보다 우선합니다.
- 미리 응답하지 않은 매개변수는 계정마다 따로 묻습니다.

## 예시

### 일일 작업

[빠른 시작](02-quickstart.md#사용자-지정-작업)보다 다양한 작업을 구성한 예입니다. 저장소의 [일일 작업 예제](../../examples/tasks/daily.yaml)에서는 일요일에 만료가 임박한 이성 회복제를 사용하는 방법도 확인할 수 있습니다.

기반시설 교대, 이성 소모 작전, 공개모집, 크레딧 상점 구매, 보상 수령을 차례로 수행합니다. 이벤트가 없으면 실행 시 스테이지를 선택합니다. 이벤트 기간에는 게임에서 현재 또는 마지막으로 선택한 스테이지를 사용하므로 미리 게임에서 선택해 두세요. 크레딧 상점 구매는 현지 시각 16:00부터 자정 사이에만 진행합니다.

```yaml
version: 2

tasks:
  - type: Infrast
    params:
      facility: [Mfg, Trade, Control, Power, Reception, Office, Dorm]
      drones: Money
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6, AP-5], default_index: 1, allow_custom: true }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
  - type: Recruit
    params: { refresh: true, select: [4, 5], confirm: [3, 4, 5], times: 4 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true, buy_first: [招聘许可, 龙门币], blacklist: [碳, 家具] }
  - type: Award
```

### 이틀에 여섯 번 기반시설 교대하기

하루 세 번씩 이틀 동안 여섯 가지 배치 계획을 순환합니다. `$MAA_CONFIG_DIR/infrast/normal.json`에 여섯 가지 계획을 작성하고 `plan_index`로 사용할 계획을 선택합니다. 번호는 0부터 시작합니다.

아래 표는 게임 시각 기준이며 하루는 04:00에 시작하므로 야간 근무는 자정이 지나도 같은 계획을 사용합니다. 따라서 아래 주기 조건과 시간 조건 모두에 `timezone: Game`을 지정했습니다.

| 근무 시간 | 첫째 날(나머지 0) | 둘째 날(나머지 1) |
| --- | --- | --- |
| 04:00–12:00 | 계획 0 | 계획 3 |
| 12:00–20:00 | 계획 1 | 계획 4 |
| 20:00–다음 날 04:00 | 계획 2 | 계획 5 |

`maa remainder 2 --timezone`에 클라이언트 이름(프로필의 `client_type`)을 붙여 실행하면 오늘이 어느 열에 해당하는지 확인할 수 있습니다. 중국 공식 서버의 경우:

```bash
maa remainder 2 --timezone Official
```

maa-cli는 배치 계획 파일의 시간 구간을 읽지 않습니다. 아래 `if`는 실행 시 어떤 계획을 선택할지만 결정합니다. 자동으로 교대하려면 [컴퓨터의 현지 시각에 맞춰 예약 일정도 추가](07-background.md#예약-실행)하세요.

```yaml
version: 2
tasks:
  - type: Infrast
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # $MAA_CONFIG_DIR/infrast에 있는 파일
    overrides:
      # 첫째 날
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 2 }
      # 둘째 날
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 5 }
```

[task-types]: https://maa.plus/docs/ko-kr/protocol/integration.html#작업-유형-목록
