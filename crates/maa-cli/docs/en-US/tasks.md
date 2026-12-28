# Custom Tasks

A custom task is a file in the directory `$MAA_CONFIG_DIR/tasks`, where `$MAA_CONFIG_DIR` is the [configuration directory](config.md). Its name is the file name, so `maa run daily` executes `daily.yaml`. After changing it, preview the result with `maa run daily --dry-run`.

## Basic Structure

```yaml
version: 2
start_game: true # start the game and log in before the tasks, true by default
close_game: true # close the game after all tasks, true by default

tasks:
  - type: Fight    # type of the task
    name: Farm 1-7 # name to display, the type by default
    params:        # parameters of the task
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [Recruitment Permit, LMD] # names shown in the game
  - type: Award
```

The `tasks` are executed one after another. See the [MAA integration documentation][task-types] for their types and parameters.

- The [profile](config.md#profile) decides the client and the reports, so they cannot be in `params`. This concerns `client_type`, `server`, `report_to_penguin`, `penguin_id`, `report_to_yituliu` and `yituliu_id`.
- A value of the wrong type is an error. An unknown parameter only causes a warning and is still passed to MaaCore.
- Set the parameter `enable` to `false` to skip a task for now.
- The parameter `filename` can be a relative path. Infrastructure plans are relative to `$MAA_CONFIG_DIR/infrast`, and jobs for Stationary Security Service to `$MAA_CONFIG_DIR/ssscopilot`. The same applies to other tasks, the name of the directory is the type of the task in lower case. These files must be in JSON format.

## Start and Close the Game

By default, the game starts and logs in to the account of the profile before the first task, and it is closed after all tasks. It is also closed if a task fails, but not if the run is interrupted with Ctrl-C. If there is nothing to execute on this day, the game is neither started nor closed.

To keep the game running afterwards, set `close_game` to `false`. To use the game as it is, set `start_game` to `false`. The game is then still closed by default.

With `Generic` and the [MaaFw Linux control unit](config.md#maafw), start and close the game manually and set both `start_game` and `close_game` to `false`.

`StartUp` and `CloseDown` cannot be in `tasks`. To only start or close the game, use `maa startup` and `maa closedown`.

## Conditions

`if` is the condition for executing a task. For example, this task is only executed from 16:00 to 24:00:

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

| Condition | Example |
| --- | --- |
| Some days of the week | `{ weekdays: [Mon, Wed, Fri] }` |
| A time range of every day | `{ time_from: "16:00", time_until: "23:00" }` |
| A date range | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| A day of a [custom cycle](#custom-cycles) | `{ divisor: 3, remainder: 1 }` |
| Whether a side story is open | `{ on_side_story: true }` |
| All conditions are met | `{ all: [{ weekdays: [Mon] }, { on_side_story: false }] }` |
| Any condition is met | `{ any: [{ weekdays: [Mon] }, { on_side_story: true }] }` |
| A condition is not met | `{ not: { weekdays: [Sat, Sun] } }` |

- An `if` can only contain one kind of condition. Combine several with `all` or `any`.
- Ranges include their start and exclude their end, and one of the two can be omitted. A time range crosses midnight if `time_from` is later than `time_until`.
- All conditions are decided by the time at the start of the run, and do not change during the run.
- `on_side_story` uses the events, which are updated automatically. `maa activity` prints them.

### Time Zones

By default, conditions use the game time. This is the time zone of the server of the [client](config.md#client), and each day starts at 04:00. For example, 03:00 on Tuesday still belongs to Monday for the official Chinese server.

To use another time zone, add `timezone` to the condition. Each day then starts at 00:00. The value is the difference to UTC in hours, or `Local` for the time zone of your computer, such as `{ weekdays: [Tue], timezone: 8 }`.

### Custom Cycles

`divisor` is the length of the cycle in days. `remainder` is one of its days, counted from 0, which is also the default. For example, `{ divisor: 3, remainder: 1 }` is met every third day.

`maa remainder <divisor>` prints the remainder of the current day in the game time of the `default` profile, or of another one with `-p <profile>`. If the condition sets `timezone`, add `--timezone=<timezone>`.

## Change Parameters by Condition

`overrides` lists the parameters for different conditions. For example, fight the current or the last stage during a side story, CE-6 on other Tuesdays, Thursdays and Saturdays, and 1-7 otherwise:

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

By default, only the first override whose condition is met applies. Its parameters are merged into those of the task. If there is none, the task keeps its own parameters and is not skipped.

If `override_strategy` is `merge`, all overrides whose condition is met are merged in order, and later parameters replace earlier ones. This suits independent conditions, such as using the potions that expire within one day on weekends:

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

Objects are merged recursively, such as `drops`. Any other value is replaced, including arrays.

## Inputs

`inputs` lists the parameters to ask for during the run. The keys are the names of the parameters:

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage:
        id: stage                   # to answer it in advance
        description: stage to fight # text of the prompt, the name of the parameter by default
        options:                    # values to choose from, optionally with a description
          - "1-7"
          - { value: CE-6, description: LMD }
        default_index: 1            # number of the default option, starting at 1
        allow_custom: true          # allow other values, false by default
      medicine:
        id: medicine
        type: int                   # type of the value: bool, int, float or string
        default: 0                  # default value
```

- A parameter cannot be in both `params` and `inputs`.
- With `options`, set the default with `default_index`, otherwise with `default`. `type` is not needed if one of them tells the type.
- Press Enter to use the default. Without a default, you are asked again.
- With `--batch` or outside of a terminal, all inputs use their default without asking. Without a default, the run fails.

### Answer in Advance

Answer an input that has an `id` with `-S`, so that you are not asked for it:

```bash
maa run daily -S stage=1-7 -S medicine=3
```

If the task is skipped or an override sets the parameter, `-S` has no effect and a warning is shown.

### Change Inputs by Condition

`params` of an override set a parameter, which is not asked for any more. `inputs` of an override change an input, and only need the fields to change:

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # Do not ask for the stage during a side story
      - if: { on_side_story: true }
        params: { stage: "" }
      # Use 5 potions by default on Sunday
      - if: { weekdays: [Sun] }
        inputs: { medicine: { default: 5 } }
```

## Several Accounts

`sessions` lists several accounts. They log in and execute the tasks one after another. For example, two accounts fight different stages and buy from the credit store, and a third one only recruits:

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
    set: { stage: CE-6 } # answers the input with the id stage
  - account: "9012"
    tasks:               # instead of the tasks above
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- `account` works like the one of a [profile](config.md#account). With `sessions`, the `account` of the profile has no effect.
- `-S` applies to all accounts and takes precedence over `set`. Any other input is asked for each account.
- If an account fails to log in, its tasks are skipped and the next account continues. An account without tasks to execute does not log in.
- Switching accounts needs a login, so `sessions` cannot be used with `start_game: false`.
- `YoStarEN` and `YoStarJP` do not support switching accounts. Different clients, such as `Official` and `Bilibili`, need separate profiles and runs.

## Examples

### Daily Routine

Choose the stage at the start, or fight the current event automatically. Buy from the credit store after 16:00:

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
    params: { shopping: true, buy_first: [Recruitment Permit, LMD], blacklist: [Carbon, Furniture] }
  - type: Award
```

### Six Shifts in Two Days

maa-cli does not read the time ranges in a custom infrastructure plan. Choose `plan_index` with conditions instead:

```yaml
version: 2
tasks:
  - type: Infrast
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # in $MAA_CONFIG_DIR/infrast
    overrides:
      # First day
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 2 }
      # Second day
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 5 }
```

In the game time, each day starts at 04:00. Therefore, the shift from 20:00 to 04:00 belongs to a single day.

[task-types]: https://maa.plus/docs/en-us/protocol/integration.html#list-of-task-types
