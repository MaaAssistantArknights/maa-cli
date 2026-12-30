# 自訂任務

將任務按執行順序寫入同一個檔案，儲存在[設定目錄](03-profile.md#設定目錄)的 `tasks` 子目錄中。任務名稱就是不含副檔名的檔名。

第一次編寫任務檔案，可以從[快速入門的 `daily.yaml`](02-quickstart.md#自訂任務) 入手。修改後，用 `maa run daily --dry-run` [預覽任務](05-commands.md#自訂任務)。

| 你想做什麼 | 用法 |
| --- | --- |
| 固定刷 1-7 | 在 [`params`](#基本結構) 中設定 `stage` |
| 只在週一作戰 | 用 [`if`](#條件) 限制作戰日期 |
| 週一刷 1-7，其他時間刷另一關 | 用 [`overrides`](#依條件修改參數) 按條件修改關卡 |
| 每次執行前選擇關卡 | 在 [`inputs`](#執行時輸入參數) 中定義 `stage` |
| 在指令列指定這次刷哪一關 | 用 [`-S`](#預先作答) 預先作答 |
| 早晚刷不同的關卡 | 給[不同的排程](07-background.md#傳遞參數給排程)指定不同的關卡 |
| 依序登入多個帳號 | 在 [`sessions`](#多個帳號) 中分別設定 |

## 基本結構

以下範例會先刷 1-7，再到信用商店購物，最後領取獎勵。

```yaml
version: 2
start_game: true # 執行任務前啟動遊戲並登入，預設為 true
close_game: true # 執行所有任務後關閉遊戲，預設為 true

tasks:
  - type: Fight    # 任務的類型
    name: 刷理智 # 顯示的名稱，預設為任務的類型
    params:        # 任務的參數
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [招聘许可, 龙门币]
  - type: Award
```

`tasks` 中的每一項用 `type` 指定任務類型，`name` 指定顯示名稱，`params` 設定參數。`type` 區分大小寫，請依照 [MAA 整合文件][task-types] 的寫法填入任務類型，例如 `Fight`、`SSSCopilot`。

- 任務預設為啟用。若要暫時跳過某項任務，請在該任務的 `params` 中設定 `enable: false`。
- 指定檔案：`filename` 可以只寫檔名。基建排班表放在 `$MAA_CONFIG_DIR/infrast`，保全派駐作業放在 `$MAA_CONFIG_DIR/ssscopilot`，均使用 JSON 格式。
- `Copilot` 的 `copilot_list` 中每個 `filename` 和 `operbox_data_path` 都以 `$MAA_CONFIG_DIR/copilot` 為基準。`ParadoxCopilot` 的 `filename` 和 `list` 中的作業路徑則以 `$MAA_CONFIG_DIR/paradoxcopilot` 為基準。絕對路徑維持不變。
- 設定用戶端和回報：統一在 [profile](03-profile.md#profile) 中設定。任務參數不接受 `client_type`、`server`、`report_to_penguin`、`penguin_id`、`report_to_yituliu` 和 `yituliu_id`。

maa-cli 會檢查參數名稱、型別、取值範圍與清單項目。例如，`formation_index` 用 `0` 表示目前編隊，`1` 到 `4` 指定編隊。`Copilot` 只有用 `filename` 指定單份作業時才能設定 `loop_times`，最小值為 `1`。若同時指定 `copilot_list`，只會執行 `filename` 指定的作業。基建的 `threshold` 介於 `0` 和 `1` 之間。公招的 `recruitment_time` 只接受 3 到 6 星，每項為 60 到 540 分鐘。固定值、條件覆寫、提問的預設值、選項和回答都遵守相同的限制。若 `params`、`inputs` 或 `overrides` 中有該任務不支援的參數，maa-cli 會回報錯誤。

在 YAML 和 JSON 中，選填參數設為 `null` 等同於省略。在 `overrides` 中寫 `times: null` 會保留原本的次數。

套用 `overrides` 並取得回答後，maa-cli 會檢查本次要執行的任務是否符合參數間的限制。例如，`Roguelike` 的 `mode: 5` 僅適用於 `theme: Sami`。用 `maa run daily --dry-run` 可以事先檢查。依賴資源的限制仍由 MaaCore 判斷，例如舊版資源只支援最高 6 倍代理。

## 啟動與關閉遊戲

預設情況下，maa-cli 在任務開始前啟動遊戲並登入，全部任務結束後關閉遊戲。要改變這一行為，修改檔案最外層的以下欄位。在 `tasks` 中新增 `StartUp` 或 `CloseDown` 會顯示錯誤。

| 欄位 | 預設值 | 設為 `false` 時 |
| --- | --- | --- |
| `start_game` | `true` | 不啟動遊戲，直接操作正在執行的遊戲 |
| `close_game` | `true` | 任務結束後保持遊戲開啟 |

如果沒有需要執行的任務（例如所有條件都不符合），maa-cli 不會啟動遊戲。單一任務失敗不影響後續任務，結束後仍按 `close_game` 設定處理。按 `Ctrl+C` 中斷時，遊戲保持開啟。

單獨啟動或關閉遊戲可用 `maa startup` 或 `maa closedown`。

## 條件

在任務上設定 `if`，不符合條件時跳過該任務。所有條件只在啟動任務時判斷一次。例如，以下任務只在每天 16:00 至午夜之間進入信用商店購物：

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

| 條件 | 範例 |
| --- | --- |
| 一週裡的某幾天 | `{ weekdays: [Mon, Wed, Fri] }` |
| 每天的某個時段 | `{ time_from: "16:00", time_until: "23:00" }` |
| 某個日期範圍 | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| [自訂週期](#自訂週期)裡的某一天 | `{ divisor: 3, remainder: 1 }` |
| 是否有開放活動 | `{ on_side_story: true }` |
| 符合所有條件 | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| 任一個件滿足 | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| 不符合條件 | `{ not: { weekdays: [Sat, Sun] } }` |

每個 `if` 只能寫一種條件。組合多個條件時，用 `all` 表示全部滿足，`any` 表示至少滿足一個。

時段和日期範圍都包含起點、不含終點，也可以只指定起點或終點。時段可跨午夜，例如 `{ time_from: "22:00", time_until: "04:00" }` 表示當天 22:00 至次日 04:00。

`on_side_story` 需要活動資訊。maa-cli 執行任務時會自動下載，也可用 `maa hot-update` 手動更新。用 `maa activity` 查看陸服官方版目前開放的活動，繁中服請用 `maa activity txwy`。

### 時區

條件預設使用本機時區，每天從 00:00 開始。用 `timezone` 可以指定其他時間，支援以下取值：

| `timezone` | 使用的時間 | 一天的開始 |
| --- | --- | --- |
| 省略或 `Local` | 本機時區 | 00:00 |
| `Game` | profile 中[用戶端](03-profile.md#用戶端)伺服器的遊戲時間 | 04:00 |
| 整數（-12 到 14） | UTC 小時偏移量，如 `8` 表示 UTC+8 | 00:00 |

例如，按遊戲時間判斷是否為週二（如官服週二 03:00 仍算週一）：

```yaml
if: { weekdays: [Tue], timezone: Game }
```

任務檔案中不能填寫 `Official` 等用戶端名稱。用 `all`、`any`、`not` 組合條件時，要給每個子條件分別設定 `timezone`。

### 自訂週期

每隔幾天執行一次的任務，用 `divisor` 指定週期天數，`remainder` 指定週期中的第幾天（從 0 開始）。例如，`{ divisor: 3, remainder: 1 }` 在每個三天週期的第二天成立。

查看今天在三天週期中對應的 `remainder`（按本機時間）：

```bash
maa remainder 3
```

條件設定了 `timezone` 時，查詢時也要用 `--timezone` 指定相同的時間：`Local` 或整數直接填寫，`Game` 則換成用戶端名稱。例如，玩官服時執行 `maa remainder 3 --timezone Official`。

## 依條件修改參數

用 `overrides` 在指定條件下修改任務參數。每項用 `if` 指定條件，用 `params` 指定要修改的參數。預設只應用第一項符合條件的設定；都不滿足時，仍按原參數執行。

例如，有活動時使用遊戲中目前或上次選中的關卡；沒有活動時，週二、四、六選擇 CE-6，其餘時間選擇 1-7。關卡按遊戲日期開放，所以按星期選擇關卡的 `weekdays` 條件要加 `timezone: Game`。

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

### 多個條件同時生效

將 `override_strategy` 設為 `merge` 後，所有符合條件的設定依序生效。例如，按遊戲日期的週二、四、六選擇 CE-6，按本機日期的週末使用一天內即將到期的理智藥。週六兩項都生效。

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

同一參數出現多次時，`drops` 等物件逐層合併，其他值（包括陣列）以後面的值為準。

## 執行時輸入參數

需要在執行時指定的參數寫在 `inputs` 中，鍵名就是參數名稱。例如，從清單中選擇關卡，再輸入理智藥數量：

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage               # 用於預先作答
        description: 要刷哪一關？ # 提示中顯示的描述，預設為參數名稱
        options:                # 可選的值，可以加上描述
          - "1-7"
          - { value: CE-6, description: 龍門幣 }
        default_index: 1        # 預設選項的編號，從 1 開始
        allow_custom: true      # 允許輸入其他值，預設為 false
      medicine:
        id: medicine
        default: 0              # 預設值
```

如果 `enable` 需要輸入，maa-cli 會先詢問它，再依任務定義中的參數順序詢問其餘參數。調整設定檔中各項的順序不會改變提問順序。按 Enter 鍵可使用預設值。沒有預設值時必須輸入答案。

### 輸入類型和預設值

- 有 `options` 時，用 `default_index` 指定預設選項；沒有 `options` 時，用 `default` 指定預設值。
- 輸入值的類型由任務參數決定。例如，`times: {}` 表示執行前詢問作戰次數，不設預設值。布林參數（如 `enable`）只能回答是或否，不能設定 `options`。
- 任務的 `params` 和 `inputs` 不能包含同名參數。可以[依條件略過提問](#依條件略過提問)。

使用 `--batch` 或在沒有終端機的環境中執行時，maa-cli 不會詢問。未預先作答的輸入使用預設值，沒有預設值時顯示錯誤。

### 預先作答

用 `-S <id>=<值>` 指定答案，執行時不再詢問該項。例如，[快速入門](02-quickstart.md#自訂任務)中的 `daily` 定義了 `id: stage`，可以這樣指定關卡：

```bash
maa run daily -S stage=1-7
```

一個指令可以多次使用 `-S`。把[前面有兩個輸入欄位的範例](#執行時輸入參數)另存為 `tasks/fight.yaml`，就能同時指定關卡和理智藥用量上限：

```bash
maa run fight -S stage=1-7 -S medicine=3
```

如果任務檔案中沒有對應的 `id`，maa-cli 會顯示錯誤。如果答案未使用（例如任務被跳過），則會發出警告。

### 依條件略過提問

`overrides` 的每一項只接受 `if` 和 `params`。符合條件時，固定值會略過對應的提問，預先指定的答案也不會生效。以下範例在活動期間不詢問關卡，週日將理智藥使用上限固定為 5。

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
      # 週日不詢問理智藥數量
      - if: { weekdays: [Sun] }
        params: { medicine: 5 }
```

如果舊設定在 `overrides` 中寫了 `inputs`，請把問題移到任務的 `inputs` 中。若要依條件使用不同的預設值或選項，可拆成多個 `if` 條件互斥的任務。

## 多個帳號

用 `sessions` 列出帳號，maa-cli 會依序登入並執行任務。登入失敗時跳過該帳號，繼續下一個。`account` 的寫法與 [profile 中的帳號](03-profile.md#帳號)相同。設定 `sessions` 後，profile 中的 `account` 不再生效。

切換帳號需要重新登入，不能設定 `start_game: false`。國際服和日服不支援切換帳號。同一任務檔案中的帳號必須在同一伺服器；陸服官方版和 B 服需分別建立 profile，分開執行。

以下範例中，前兩個帳號都會先刷理智，再到信用商店購物。第一個帳號執行時選擇關卡，第二個帳號指定 CE-6，第三個帳號只執行公開招募。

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
    tasks:               # 代替上方的 tasks
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- 預設執行最外層 `tasks`。帳號下的 `tasks` 會替換整份最外層任務清單。
- 用 `set` 按輸入 `id` 為單一帳號預先作答。指令列 `-S` 對所有帳號生效，優先於 `set`。
- 未預先作答的參數會按帳號分別詢問。

## 範例

### 日常

以下是一份比[快速入門](02-quickstart.md#自訂任務)更完整的任務清單。也可以參考儲存庫中的[日常任務範例](../../examples/tasks/daily.yaml)，其中還示範了如何在週日使用即將過期的理智藥。

這份清單依序執行基建換班、刷理智、公開招募、信用商店購物和領取獎勵。沒有活動時，在執行時選擇關卡；有活動時，使用遊戲中目前或上次選中的關卡，需事先在遊戲中選好。信用商店購物僅在本機時間 16:00 至午夜之間執行。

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

### 兩天六班的基建

每天換班三次，兩天輪換六套方案。將六套方案寫入 `$MAA_CONFIG_DIR/infrast/normal.json`，用 `plan_index` 選擇方案，編號從 0 開始。

下表按遊戲時間計算，一天從 04:00 開始，晚班跨過午夜後仍使用同一套方案，所以下面的週期條件和時間條件都寫了 `timezone: Game`。

| 班次 | 第一天（餘數 0） | 第二天（餘數 1） |
| --- | --- | --- |
| 04:00–12:00 | 方案 0 | 方案 3 |
| 12:00–20:00 | 方案 1 | 方案 4 |
| 20:00–次日 04:00 | 方案 2 | 方案 5 |

用 `maa remainder 2 --timezone` 加用戶端名稱查看今天對應哪一列，用戶端名稱用 profile 中的 `client_type`。例如官服用：

```bash
maa remainder 2 --timezone Official
```

maa-cli 不讀取方案檔案中的時段。以下的 `if` 只決定執行時選哪套方案。要自動換班，還需按[本機時間新增排程](07-background.md#排程執行)。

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
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 2 }
      # 第二天
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 5 }
```

[task-types]: https://maa.plus/docs/zh-tw/protocol/integration.html#任務類型一覽
