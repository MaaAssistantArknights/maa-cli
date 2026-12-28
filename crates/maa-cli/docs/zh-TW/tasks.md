# 自訂任務

自訂任務是 `$MAA_CONFIG_DIR/tasks` 目錄中的檔案，其中 `$MAA_CONFIG_DIR` 是[設定目錄](config.md)。檔名就是任務名，例如 `daily.yaml` 透過 `maa run daily` 執行。修改後可以用 `maa run daily --dry-run` 預覽結果。

## 基本結構

```yaml
version: 2
start_game: true # 執行任務前啟動遊戲並登入，預設為 true
close_game: true # 執行所有任務後關閉遊戲，預設為 true

tasks:
  - type: Fight    # 任務的類型
    name: 刷理智   # 顯示的名字，預設為任務的類型
    params:        # 任務的參數
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [招聘許可, 龍門幣]
  - type: Award
```

`tasks` 中的任務依次執行，類型和參數參見 [MAA 整合文件][task-types]。

- 客戶端和上報由 [profile](config.md#profile) 決定，不能寫在 `params` 中。對應的參數是 `client_type`、`server`、`report_to_penguin`、`penguin_id`、`report_to_yituliu` 和 `yituliu_id`。
- 參數值的類型錯誤時會回報錯誤。參數名未知時只會警告，仍然會傳給 MaaCore。
- 將參數 `enable` 設定為 `false` 可以暫時跳過一個任務。
- 參數 `filename` 可以使用相對路徑。基建計劃相對於 `$MAA_CONFIG_DIR/infrast`，保全派駐的作業相對於 `$MAA_CONFIG_DIR/ssscopilot`，其他任務同理，目錄名是任務類型的小寫形式。這些檔案必須是 JSON 格式。

## 啟動和關閉遊戲

預設情況下，執行第一個任務前會啟動遊戲並登入 profile 中的帳號，執行完所有任務後會關閉遊戲。任務失敗時同樣會關閉遊戲，按 Ctrl-C 中斷時不會。如果當天沒有需要執行的任務，則不會啟動或者關閉遊戲。

需要在結束後保留遊戲時，將 `close_game` 設為 `false`。需要直接操作目前的遊戲時，將 `start_game` 設為 `false`，這時同樣預設在結束後關閉遊戲。

使用 `Generic` 和 [MaaFw 的 Linux 控制單元](config.md#maafw) 時，請手動啟動和關閉遊戲，將 `start_game` 和 `close_game` 都設為 `false`。

`tasks` 中不能使用 `StartUp` 和 `CloseDown`。只需要啟動或者關閉遊戲時，使用 `maa startup` 和 `maa closedown`。

## 條件

`if` 指定執行任務的條件。例如，下面的任務只在每天的 16:00 到 24:00 執行：

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

| 條件 | 例子 |
| --- | --- |
| 一週中的某些天 | `{ weekdays: [Mon, Wed, Fri] }` |
| 一天中的某個時間段 | `{ time_from: "16:00", time_until: "23:00" }` |
| 某個日期範圍 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| [自訂週期](#自訂週期)中的某一天 | `{ divisor: 3, remainder: 1 }` |
| 是否有開放的活動 | `{ on_side_story: true }` |
| 所有條件都成立 | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| 任意一個條件成立 | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| 條件不成立 | `{ not: { weekdays: [Sat, Sun] } }` |

- 一個 `if` 只能使用一種條件，需要多種時使用 `all` 或者 `any` 組合。
- 時間段和日期範圍包括開始的時間，不包括結束的時間，可以省略其中之一。`time_from` 晚於 `time_until` 時，時間段跨越零點。
- 所有條件都根據執行開始的時間判斷，執行過程中不會重新判斷。
- `on_side_story` 使用自動更新的活動資訊，可以透過 `maa activity` 查看。

### 時區

預設使用遊戲時間，即[客戶端](config.md#客戶端)的伺服器所在的時區，並且每天從 04:00 開始。例如，官服星期二的 03:00 仍然屬於星期一。

使用其他時區時，需要在條件中加上 `timezone`，每天從 00:00 開始。它的值是與 UTC 相差的小時數，或者表示本地時區的 `Local`，例如 `{ weekdays: [Tue], timezone: 8 }`。

### 自訂週期

`divisor` 是週期的天數，`remainder` 指定其中的某一天，從 0 開始，預設為 0。例如 `{ divisor: 3, remainder: 1 }` 每三天成立一次。

當天的餘數可以透過 `maa remainder <divisor>` 計算，預設使用 `default` profile 的遊戲時間，`-p <profile>` 使用另一個 profile。條件中設定了 `timezone` 時，加上 `--timezone=<時區>`。

## 根據條件修改參數

`overrides` 列出不同條件下使用的參數。例如，有活動時刷目前或者上次的關卡，沒有活動的週二、週四和週六刷 CE-6，其他時間刷 1-7：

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

預設只使用第一個滿足條件的覆蓋項，將其中的參數合併到任務的參數中。都不滿足時使用任務原來的參數，不會跳過任務。

將 `override_strategy` 設定為 `merge` 後，所有滿足條件的覆蓋項會依次合併，後面的參數覆蓋前面的參數。適合互不相關的條件，例如週末額外使用一天內過期的理智藥：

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

合併時，物件會逐層合併，例如 `drops`。其他類型的值會被替換，包括陣列。

## 執行時輸入參數

`inputs` 列出需要在執行時輸入的參數，鍵是參數名：

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage               # 用於提前回答
        description: 要刷的關卡 # 提示中顯示的描述，預設為參數名
        options:                # 可選的值，可以加上描述
          - "1-7"
          - { value: CE-6, description: 龍門幣 }
        default_index: 1        # 預設選項的序號，從 1 開始
        allow_custom: true      # 允許輸入其他值，預設為 false
      medicine:
        id: medicine
        type: int               # 值的類型：bool、int、float 或者 string
        default: 0              # 預設值
```

- 同一個參數不能同時寫在 `params` 和 `inputs` 中。
- 有 `options` 時，預設值透過 `default_index` 指定，否則透過 `default` 指定。可以根據它們推斷類型時，不需要寫 `type`。
- 直接按 Enter 使用預設值。沒有預設值時會再次提示。
- 使用 `--batch`，或者不在終端中執行時，不會提示輸入，全部使用預設值。沒有預設值時會回報錯誤。

### 提前回答

設定了 `id` 的輸入可以透過 `-S` 提前回答，不再提示：

```bash
maa run daily -S stage=1-7 -S medicine=3
```

如果任務被跳過，或者覆蓋項固定了這個參數，`-S` 不會生效，此時會顯示警告。

### 根據條件修改輸入

覆蓋項的 `params` 會固定一個參數，不再提示輸入。覆蓋項的 `inputs` 可以修改輸入，只需要寫出要修改的欄位：

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # 有活動時不需要選擇關卡
      - if: { on_side_story: true }
        params: { stage: "" }
      # 週日預設使用 5 個理智藥
      - if: { weekdays: [Sun] }
        inputs: { medicine: { default: 5 } }
```

## 多個帳號

`sessions` 列出多個帳號，依次登入並執行任務。例如，兩個帳號都刷理智和購買信用商店的物品，但是刷不同的關卡，第三個帳號只公招：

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
    set: { stage: CE-6 } # 回答 id 為 stage 的輸入
  - account: "9012"
    tasks:               # 代替上面的 tasks
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- `account` 的寫法與 [profile](config.md#帳號) 相同。使用 `sessions` 時，profile 中的 `account` 不會生效。
- `-S` 對所有帳號生效，優先於 `set`。沒有回答的輸入會對每個帳號分別提示。
- 某個帳號登入失敗時，會跳過它的任務，繼續下一個帳號。某個帳號沒有需要執行的任務時，不會登入。
- 切換帳號需要登入，因此 `sessions` 不能與 `start_game: false` 一起使用。
- 國際服和日服不支援切換帳號。官服和 B 服等不同的客戶端，需要使用不同的 profile 分別執行。

## 範例

### 日常

執行時選擇關卡，有活動時自動刷活動關卡。16:00 後再購買信用商店的物品：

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
    params: { shopping: true, buy_first: [招聘許可, 龍門幣], blacklist: [碳, 傢俱] }
  - type: Award
```

### 兩天六班的基建

maa-cli 不會讀取自訂基建計劃中的時間段，需要透過條件選擇 `plan_index`：

```yaml
version: 2
tasks:
  - type: Infrast
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # 位於 $MAA_CONFIG_DIR/infrast
    overrides:
      # 第一天
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 2 }
      # 第二天
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 5 }
```

使用遊戲時間時，每天從 04:00 開始，因此 20:00 到第二天 04:00 的班次屬於同一天。

[task-types]: https://maa.plus/docs/zh-tw/protocol/integration.html#任務類型一覽
