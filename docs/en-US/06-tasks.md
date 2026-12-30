# Custom tasks

List tasks in execution order in a single file under `tasks` in your [configuration directory](03-profile.md#configuration-directory). The filename without its extension is the task name.

For your first task file, start with [`daily.yaml` from the quick start](02-quickstart.md#custom-tasks). After editing, [preview your tasks](05-commands.md#custom-tasks) with `maa run daily --dry-run`.

| Goal | How to do it |
| --- | --- |
| Always farm 1-7 | Set `stage` in [`params`](#basic-structure). |
| Fight only on Mondays | Limit the days with [`if`](#conditions). |
| Farm 1-7 on Mondays and another stage otherwise | Change the stage with [`overrides`](#conditional-overrides). |
| Pick a stage before each run | Define `stage` in [`inputs`](#runtime-inputs). |
| Choose a stage on the command line | Answer in advance with [`-S`](#answer-prompts-in-advance). |
| Farm different stages in the morning and evening | Pass different stages to [separate schedules](07-background.md#pass-arguments-to-a-schedule). |
| Log in to several accounts in sequence | Configure each account in [`sessions`](#multiple-accounts). |

## Basic structure

This routine farms 1-7, shops in the Credit Store, then claims rewards.

```yaml
version: 2
start_game: true # Launch the game and log in first (default: true)
close_game: true # Close the game after all tasks finish (default: true)

tasks:
  - type: Fight    # Task type
    name: Farming  # Display name (defaults to the task type)
    params:        # Task parameters
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [招聘许可, 龙门币]
  - type: Award
```

Each entry in `tasks` has a `type`, an optional display `name`, and parameters in `params`. Task types are case-sensitive. Use the spelling in the [MAA integration guide][task-types], such as `Fight` or `SSSCopilot`.

- Tasks are enabled by default. To skip a task temporarily, set `enable: false` in its `params`.
- For `filename`, you can use just the filename. Put base plans in `$MAA_CONFIG_DIR/infrast` and Stationary Security Service plans in `$MAA_CONFIG_DIR/ssscopilot`. Both use JSON.
- For `Copilot`, relative paths in `filename`, `copilot_list` and `operbox_data_path` start at `$MAA_CONFIG_DIR/copilot`. For `ParadoxCopilot`, paths in `filename` and `list` start at `$MAA_CONFIG_DIR/paradoxcopilot`. Absolute paths stay unchanged.
- Set the client and reporting options in your [profile](03-profile.md#profile). Task parameters don't accept `client_type`, `server`, `report_to_penguin`, `penguin_id`, `report_to_yituliu`, or `yituliu_id`.

maa-cli checks parameter names, types, ranges and list entries. For example, `formation_index` keeps the current squad at `0` or selects squad `1` through `4`. For `Copilot`, you can set `loop_times` to `1` or more only when you specify a single plan with `filename`. If you also set `copilot_list`, MaaCore runs only the plan in `filename`. The base morale `threshold` ranges from `0` to `1`. Recruitment times in `recruitment_time` range from 60 to 540 minutes for rarities 3 through 6. The same limits apply to fixed values, overrides, input defaults, choices and answers. If `params`, `inputs` or `overrides` contains a parameter the task does not support, maa-cli reports an error.

In YAML and JSON, setting an optional parameter to `null` has the same effect as omitting it. For example, `times: null` in `overrides` keeps the previous battle count.

After applying `overrides` and resolving inputs, maa-cli checks parameter combinations for the tasks that will run. For example, `Roguelike` allows `mode: 5` only with `theme: Sami`. Preview the result with `maa run daily --dry-run`. MaaCore still checks resource-dependent limits, such as the maximum of 6 auto-deploy repetitions with older resources.

## Starting and closing the game

By default, maa-cli starts the game and logs in before the first task, then closes the game after the last one. Change the top-level fields below to adjust this behavior. Adding `StartUp` or `CloseDown` to `tasks` is an error.

| Field | Default | When `false` |
| --- | --- | --- |
| `start_game` | `true` | Use the running game without launching it. |
| `close_game` | `true` | Leave the game open after the run. |

If nothing needs to run (for example, no conditions match), maa-cli won't launch the game. A failed task doesn't stop later tasks, and `close_game` still applies at the end. Interrupting with `Ctrl+C` leaves the game open.

To start or close the game separately, use `maa startup` or `maa closedown`.

## Conditions

Add `if` to skip a task unless its condition matches. maa-cli checks all conditions just once, at the start of the run. This task shops in the Credit Store only between 16:00 and midnight in local time:

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

| Condition | Example |
| --- | --- |
| Days of the week | `{ weekdays: [Mon, Wed, Fri] }` |
| Daily time window | `{ time_from: "16:00", time_until: "23:00" }` |
| Date range | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| Day in a [custom cycle](#custom-cycles) | `{ divisor: 3, remainder: 1 }` |
| An event is open | `{ on_side_story: true }` |
| All conditions match | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| At least one matches | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| Condition doesn't match | `{ not: { weekdays: [Sat, Sun] } }` |

Each `if` takes one condition. Combine conditions with `all` to require every match or `any` to require at least one.

Time windows and date ranges include the start but exclude the end. You can omit either boundary. Time windows can cross midnight: `{ time_from: "22:00", time_until: "04:00" }` runs from 22:00 to 04:00 the next day.

`on_side_story` needs event data. maa-cli downloads it automatically when running tasks. Refresh it manually with `maa hot-update` or check open events with `maa activity`.

### Time zones

By default, conditions use your computer's time zone, where days start at 00:00. Set `timezone` to choose another time:

| `timezone` | Time used | Day starts at |
| --- | --- | --- |
| Omitted or `Local` | Your computer's time zone | 00:00 |
| `Game` | Game server time of the profile's [client](03-profile.md#game-clients) | 04:00 |
| Integer (-12 to 14) | UTC offset in hours, such as `8` for UTC+8 | 00:00 |

For example, to check for Tuesday in game time (Tuesday at 03:00 on the official mainland China server still counts as Monday):

```yaml
if: { weekdays: [Tue], timezone: Game }
```

Task files do not accept client names such as `Official` for `timezone`. When combining conditions with `all`, `any`, or `not`, set `timezone` on each subcondition separately.

### Custom cycles

To run every few days, set `divisor` to the cycle length in days and `remainder` to the day within the cycle, counting from zero. For example, `{ divisor: 3, remainder: 1 }` matches the second day of each three-day cycle.

Find today's `remainder` for a three-day cycle in local time:

```bash
maa remainder 3
```

When a condition sets `timezone`, pass the same time with `--timezone` when querying: `Local` or an integer directly, and a client name instead of `Game`. For example, on the official mainland China server, run `maa remainder 3 --timezone Official`.

## Conditional overrides

Use `overrides` to change parameters when a condition matches. Each entry has an `if` condition and `params` to change. By default, only the first match applies. With no matches, the original parameters stand.

During an event, this example uses the current or last selected stage. Otherwise, it farms CE-6 on Tuesdays, Thursdays, and Saturdays and 1-7 on other days. Stages open by game date, so `weekdays` conditions that select a stage need `timezone: Game`.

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

### Apply multiple matches

Set `override_strategy` to `merge` to apply every match in order. This example farms CE-6 on Tuesdays, Thursdays, and Saturdays in game dates and uses Sanity potions expiring within a day on weekends in local dates. Both apply on Saturdays.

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

For repeated parameters, maa-cli merges objects such as `drops` recursively. For everything else, including arrays, the last value wins.

## Runtime inputs

List parameters you want to choose at run time under `inputs`, keyed by parameter name. Here you pick a stage from a list, then enter a potion limit:

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage               # For answers supplied in advance
        description: Stage to farm # Prompt text (defaults to the parameter name)
        options:                # Choices with optional descriptions
          - "1-7"
          - { value: CE-6, description: LMD }
        default_index: 1        # Default choice, counting from 1
        allow_custom: true      # Allow other values (default: false)
      medicine:
        id: medicine
        default: 0              # Default value
```

If `enable` needs an answer, maa-cli asks for it first. It then asks for the remaining parameters in the order defined by the task. Reordering entries in the file does not change the prompts. Press Enter to accept the default. If there's no default, you'll need to enter a value.

### Input types and defaults

- With `options`, choose the default using `default_index`. Without `options`, use `default`.
- The task parameter determines the answer type. For example, `times: {}` asks how many battles to run, with no default. Boolean parameters such as `enable` take yes or no answers and do not accept `options`.
- A task can't list the same parameter in both `params` and `inputs`. You can [skip prompts conditionally](#skipping-prompts-conditionally).

With `--batch` or without a terminal, maa-cli skips prompts. Unanswered inputs use their defaults. A missing default causes an error.

### Answer prompts in advance

Use `-S <id>=<value>` to supply an answer and skip that prompt. For example, `daily` in the [quick start](02-quickstart.md#custom-tasks) defines `id: stage`, so you can choose a stage like this:

```bash
maa run daily -S stage=1-7
```

You can repeat `-S`. Save the [two-input example](#runtime-inputs) as `tasks/fight.yaml` to set both the stage and potion limit:

```bash
maa run fight -S stage=1-7 -S medicine=3
```

An unknown `id` causes an error. If an answer goes unused (for example, because the task was skipped), maa-cli prints a warning.

### Skipping prompts conditionally

Each entry in `overrides` accepts only `if` and `params`. When the condition matches, the fixed value skips the prompt and takes precedence over preset answers. This example skips stage selection during events and fixes the potion limit at five on Sundays.

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # Skip stage selection during events
      - if: { on_side_story: true }
        params: { stage: "" }
      # Skip the potion prompt on Sundays
      - if: { weekdays: [Sun] }
        params: { medicine: 5 }
```

If an older configuration uses `inputs` inside `overrides`, move the questions to the task’s `inputs`. To vary defaults or options by condition, split the task into separate tasks with mutually exclusive `if` conditions.

## Multiple accounts

List accounts in `sessions`. maa-cli logs in and runs tasks for each account in order. If login fails, it moves on to the next account. Use the same `account` format as in [profiles](03-profile.md#accounts). With `sessions` set, maa-cli ignores the profile's `account`.

Switching accounts requires logging in again, so you can't use `start_game: false`. The Global and Japanese clients don't support account switching. All accounts in one file must use the same server. Run the official mainland China and Bilibili clients separately with different profiles.

Here the first two accounts farm and shop in the Credit Store. You choose a stage for the first account at run time. The second farms CE-6. The third only recruits.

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
    set: { stage: CE-6 } # Answer the input with ID stage
  - account: "9012"
    tasks:               # Replace the top-level tasks
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- Accounts use the top-level `tasks` by default. An account's own `tasks` replaces the entire list.
- Use `set` to answer inputs by `id` for one account. Command-line `-S` answers apply to all accounts and take precedence over `set`.
- maa-cli prompts separately for each account's unanswered inputs.

## Examples

### Daily routine

This routine builds on the [quick start](02-quickstart.md#custom-tasks). The repository's [daily task example](../../examples/tasks/daily.yaml) also shows how to use expiring Sanity potions on Sundays.

This routine rotates base staff, farms, recruits, shops in the Credit Store, then claims rewards. Outside events, you pick a stage at run time. During events, it uses the current or last selected stage, so select it in the game beforehand. Shopping runs only between 16:00 and midnight in local time.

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

### Six base shifts over two days

Rotate staff three times a day through six plans over two days. Put all six plans in `$MAA_CONFIG_DIR/infrast/normal.json` and select one with `plan_index`, counting from zero.

The table uses game time. Each day starts at 04:00, so the night shift keeps the same plan past midnight, and both the cycle and time conditions below set `timezone: Game`.

| Shift | Day 1 (remainder 0) | Day 2 (remainder 1) |
| --- | --- | --- |
| 04:00–12:00 | Plan 0 | Plan 3 |
| 12:00–20:00 | Plan 1 | Plan 4 |
| 20:00–04:00 next day | Plan 2 | Plan 5 |

Run `maa remainder 2 --timezone` with the client name, which is the `client_type` of your profile, to find today's column. For the official mainland China server:

```bash
maa remainder 2 --timezone Official
```

maa-cli ignores time windows in the plan file. The `if` conditions below only select a plan when the task runs. To rotate automatically, [add schedules in local time](07-background.md#schedules) too.

```yaml
version: 2
tasks:
  - type: Infrast
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # In $MAA_CONFIG_DIR/infrast
    overrides:
      # Day 1
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 2 }
      # Day 2
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "04:00", time_until: "12:00", timezone: Game }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "12:00", time_until: "20:00", timezone: Game }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1, timezone: Game }, { time_from: "20:00", time_until: "04:00", timezone: Game }] }
        params: { plan_index: 5 }
```

[task-types]: https://maa.plus/docs/en-us/protocol/integration.html#list-of-task-types
