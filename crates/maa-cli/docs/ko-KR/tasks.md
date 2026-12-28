# 사용자 정의 작업

사용자 정의 작업은 `$MAA_CONFIG_DIR/tasks` 디렉터리에 있는 파일이며, `$MAA_CONFIG_DIR`은 [설정 디렉터리](config.md)입니다. 파일 이름이 작업 이름이므로 `daily.yaml`은 `maa run daily`로 실행합니다. 수정한 후에는 `maa run daily --dry-run`으로 결과를 미리 볼 수 있습니다.

## 기본 구조

```yaml
version: 2
start_game: true # 작업 전에 게임을 시작하고 로그인. 기본값은 true
close_game: true # 모든 작업 후에 게임을 종료. 기본값은 true

tasks:
  - type: Fight    # 작업의 종류
    name: 1-7 반복 # 표시할 이름. 기본값은 작업의 종류
    params:        # 작업의 매개변수
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [모집 허가증, 용문폐] # 게임에 표시되는 이름
  - type: Award
```

`tasks`의 작업은 차례대로 실행됩니다. 종류와 매개변수는 [MAA 통합 문서][task-types]를 참고하세요.

- 클라이언트와 보고는 [profile](config.md#profile)에서 결정하므로 `params`에 쓸 수 없습니다. 해당하는 매개변수는 `client_type`, `server`, `report_to_penguin`, `penguin_id`, `report_to_yituliu`, `yituliu_id`입니다.
- 매개변수 값의 타입이 잘못되면 오류가 발생합니다. 알 수 없는 매개변수 이름은 경고만 표시하고 그대로 MaaCore에 전달합니다.
- 매개변수 `enable`을 `false`로 설정하면 작업을 일시적으로 건너뛸 수 있습니다.
- 매개변수 `filename`에는 상대 경로를 사용할 수 있습니다. 기반시설 계획은 `$MAA_CONFIG_DIR/infrast`, 보안 파견의 자동지휘 파일은 `$MAA_CONFIG_DIR/ssscopilot`을 기준으로 합니다. 다른 작업도 마찬가지이며, 디렉터리 이름은 작업 종류를 소문자로 쓴 것입니다. 이 파일들은 JSON 형식이어야 합니다.

## 게임 시작과 종료

기본적으로 첫 작업 전에 게임을 시작하고 profile의 계정에 로그인하며, 모든 작업을 실행한 후 게임을 종료합니다. 작업이 실패해도 게임을 종료하지만, Ctrl-C로 중단하면 종료하지 않습니다. 그날 실행할 작업이 없으면 게임을 시작하지도 종료하지도 않습니다.

끝난 후에도 게임을 유지하려면 `close_game`을 `false`로 설정합니다. 현재 게임을 그대로 조작하려면 `start_game`을 `false`로 설정합니다. 이때도 기본적으로 끝난 후 게임을 종료합니다.

`Generic`과 [MaaFw의 Linux 제어 장치](config.md#maafw)를 함께 사용하는 경우 게임을 직접 시작하고 종료하며 `start_game`과 `close_game`을 모두 `false`로 설정하세요.

`tasks`에는 `StartUp`과 `CloseDown`을 사용할 수 없습니다. 게임을 시작하거나 종료하기만 하려면 `maa startup`과 `maa closedown`을 사용합니다.

## 조건

`if`는 작업을 실행하는 조건을 지정합니다. 예를 들어 다음 작업은 매일 16:00부터 24:00까지만 실행됩니다:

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
| 하루 중 특정 시간대 | `{ time_from: "16:00", time_until: "23:00" }` |
| 날짜 범위 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| [사용자 정의 주기](#사용자-정의-주기)의 특정일 | `{ divisor: 3, remainder: 1 }` |
| 이벤트가 열려 있는지 여부 | `{ on_side_story: true }` |
| 모든 조건을 만족 | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| 하나 이상의 조건을 만족 | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| 조건을 만족하지 않음 | `{ not: { weekdays: [Sat, Sun] } }` |

- `if` 하나에는 한 종류의 조건만 사용할 수 있습니다. 여러 조건은 `all` 또는 `any`로 조합합니다.
- 시간대와 날짜 범위는 시작 시간을 포함하고 끝 시간은 포함하지 않으며, 둘 중 하나는 생략할 수 있습니다. `time_from`이 `time_until`보다 늦으면 시간대가 자정을 넘어갑니다.
- 모든 조건은 실행을 시작한 시간을 기준으로 판단하며, 실행 중에 다시 판단하지 않습니다.
- `on_side_story`는 자동으로 업데이트되는 이벤트 정보를 사용합니다. 이벤트 정보는 `maa activity`로 확인할 수 있습니다.

### 시간대

기본적으로 게임 시간을 사용합니다. 즉 [클라이언트](config.md#클라이언트)의 서버가 있는 시간대를 사용하며, 하루는 04:00에 시작합니다. 예를 들어 한국 서버의 화요일 03:00는 아직 월요일에 속합니다.

다른 시간대를 사용하려면 조건에 `timezone`을 추가합니다. 이때 하루는 00:00에 시작합니다. 값은 UTC와의 시차(시간 단위) 또는 컴퓨터의 시간대를 뜻하는 `Local`입니다. 예: `{ weekdays: [Tue], timezone: 9 }`

### 사용자 정의 주기

`divisor`는 주기의 일수이고, `remainder`는 그중 하루를 0부터 세어 지정하며 기본값은 0입니다. 예를 들어 `{ divisor: 3, remainder: 1 }`은 3일에 한 번 만족합니다.

오늘의 나머지는 `maa remainder <divisor>`로 계산할 수 있습니다. 기본적으로 `default` profile의 게임 시간을 사용하며, `-p <profile>`로 다른 profile을 지정할 수 있습니다. 조건에 `timezone`을 설정했다면 `--timezone=<시간대>`를 추가합니다.

## 조건에 따른 매개변수 변경

`overrides`는 조건별로 사용할 매개변수를 나열합니다. 예를 들어 이벤트 기간에는 현재 또는 마지막 스테이지, 이벤트가 없는 화요일, 목요일, 토요일에는 CE-6, 그 외에는 1-7을 반복합니다:

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
```

기본적으로 조건을 만족하는 첫 번째 항목만 사용하며, 그 매개변수를 작업의 매개변수에 병합합니다. 만족하는 항목이 없으면 작업의 원래 매개변수를 사용하고, 작업을 건너뛰지 않습니다.

`override_strategy`를 `merge`로 설정하면 조건을 만족하는 모든 항목을 차례대로 병합하며, 뒤의 매개변수가 앞의 매개변수를 덮어씁니다. 서로 관련 없는 조건에 적합합니다. 예를 들어 주말에는 하루 안에 만료되는 이성 회복제도 사용합니다:

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
      - if: { weekdays: [Sat, Sun] }
        params: { medicine_expire_days: 1 }
```

`drops` 같은 객체는 단계별로 병합합니다. 배열을 포함한 다른 타입의 값은 교체합니다.

## 실행 중 입력

`inputs`는 실행 중에 입력할 매개변수를 나열하며, 키는 매개변수 이름입니다:

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage                    # 미리 답할 때 사용하는 id
        description: 반복할 스테이지 # 입력할 때 표시하는 설명. 기본값은 매개변수 이름
        options:                     # 선택지. 설명을 추가할 수 있음
          - "1-7"
          - { value: CE-6, description: 용문폐 }
        default_index: 1             # 기본 선택지의 번호. 1부터 시작
        allow_custom: true           # 다른 값의 입력을 허용. 기본값은 false
      medicine:
        id: medicine
        type: int                    # 값의 타입: bool, int, float, string
        default: 0                   # 기본값
```

- 같은 매개변수를 `params`와 `inputs`에 함께 쓸 수 없습니다.
- `options`가 있으면 `default_index`로, 없으면 `default`로 기본값을 지정합니다. 이를 통해 타입을 알 수 있으면 `type`은 필요하지 않습니다.
- Enter만 누르면 기본값을 사용합니다. 기본값이 없으면 다시 입력을 요청합니다.
- `--batch`를 사용하거나 터미널이 아닌 곳에서 실행하면 입력을 요청하지 않고 모두 기본값을 사용합니다. 기본값이 없으면 오류가 발생합니다.

### 미리 답하기

`id`를 설정한 입력은 `-S`로 미리 답할 수 있으며, 이때는 입력을 요청하지 않습니다:

```bash
maa run daily -S stage=1-7 -S medicine=3
```

작업을 건너뛰거나 `overrides`에서 이 매개변수를 고정하면 `-S`는 효과가 없으며 경고를 표시합니다.

### 조건에 따른 입력 변경

`overrides`의 `params`는 매개변수를 고정하여 더 이상 입력을 요청하지 않습니다. `overrides`의 `inputs`는 입력을 변경하며, 변경할 필드만 쓰면 됩니다:

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # 이벤트 기간에는 스테이지를 입력하지 않음
      - if: { on_side_story: true }
        params: { stage: "" }
      # 일요일에는 기본적으로 이성 회복제를 5개 사용
      - if: { weekdays: [Sun] }
        inputs: { medicine: { default: 5 } }
```

## 여러 계정

`sessions`에 여러 계정을 나열하면 차례대로 로그인하여 작업을 실행합니다. 예를 들어 두 계정은 서로 다른 스테이지를 반복하고 크레딧 상점에서 구매하며, 세 번째 계정은 공개모집만 합니다:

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
    set: { stage: CE-6 } # id가 stage인 입력에 답하기
  - account: "9012"
    tasks:               # 위의 tasks 대신 실행
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- `account`의 작성 방법은 [profile](config.md#계정)과 같습니다. `sessions`를 사용하면 profile의 `account`는 적용되지 않습니다.
- `-S`는 모든 계정에 적용되며 `set`보다 우선합니다. 답하지 않은 입력은 계정마다 따로 요청합니다.
- 로그인에 실패한 계정의 작업은 건너뛰고 다음 계정으로 넘어갑니다. 실행할 작업이 없는 계정에는 로그인하지 않습니다.
- 계정을 전환하려면 로그인이 필요하므로 `sessions`는 `start_game: false`와 함께 사용할 수 없습니다.
- 글로벌 서버와 일본 서버는 계정 전환을 지원하지 않습니다. 중국 공식 서버와 중국 Bilibili 서버처럼 클라이언트가 다르면 서로 다른 profile로 따로 실행해야 합니다.

## 예시

### 일일 작업

실행할 때 스테이지를 선택하고, 이벤트 기간에는 자동으로 이벤트 스테이지를 반복합니다. 크레딧 상점의 구매는 16:00 이후에 합니다:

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
    params: { shopping: true, buy_first: [모집 허가증, 용문폐], blacklist: [카본, 가구 부품] }
  - type: Award
```

### 이틀 6교대 기반시설

maa-cli는 사용자 정의 기반시설 계획의 시간대를 읽지 않으므로, 조건으로 `plan_index`를 선택해야 합니다:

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

[task-types]: https://maa.plus/docs/ko-kr/protocol/integration.html#작업-유형-목록
