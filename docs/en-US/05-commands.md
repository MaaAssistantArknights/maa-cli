# Commands

Run `maa --help` to list commands or `maa <command> --help` for all options, for example `maa fight --help`.

## Built-in tasks

Only `maa startup` launches the game and switches accounts. Before running other built-in tasks, run `maa startup` or open the game yourself. Set the client, account, and reporting options in your [profile](03-profile.md#profile), not on the command line.

For example, start the game, clear 1-7 once, then close the game:

```bash
maa startup && maa fight 1-7 --times 1 && maa closedown
```

`&&` runs the next command only if the previous one succeeds. If your shell doesn't support `&&`, run each command separately.

Without a stage name, `maa fight` uses the current or last selected stage. `--times` limits battles, while `-m` limits Sanity potions. For example, `-m 3` means up to three potions, not three battles.

| Command | Action |
| --- | --- |
| `maa startup` | Launch the game and log in to the home screen |
| `maa closedown` | Close the game |
| `maa fight [stage]` | Spend Sanity farming a stage, e.g., `maa fight 1-7` |
| `maa copilot <plan>...` | Run one or more [battle plans](#battle-plans) automatically |
| `maa ssscopilot <plan>` | Run a Stationary Security Service plan |
| `maa paradoxcopilot <plan>...` | Run Paradox Simulation plans |
| `maa roguelike <theme>` | Play Integrated Strategies with `Phantom`, `Mizuki`, `Sami`, `Sarkaz`, `JieGarden`, or `BlackFlow`. For `BlackFlow`, this command only supports farming points (default) or investing ingots (`--mode 1`) |
| `maa reclamation <theme>` | Play Reclamation Algorithm: `Tales` |

## Custom tasks

Run `maa list` to see all [custom tasks](06-tasks.md). Use the filename without its extension to run one. For example, for `tasks/daily.yaml`:

```bash
maa run daily
```

Use `maa run daily --dry-run` to preview tasks and parameters for each account without connecting to a device. The [quick start](02-quickstart.md#custom-tasks) version of `daily` only farms and claims rewards. If you add conditions and overrides, the preview shows which settings apply and which tasks it skips. For example:

```text
Account 1234
- StartUp
- Fight: {"stage":"CE-6","client_type":"Official","server":"CN"}
  overrides[0] applies
- Mall: skipped, condition not met: time_from: "16:00:00"
Close the game
```

Remove account details and reporting IDs before sharing a preview.

## Common options

These options work with built-in tasks and `maa run`:

| Option | Effect |
| --- | --- |
| `-p <name>` | Select a profile (default: `default`). |
| `--dry-run` | Preview tasks without running them. |
| `--batch` | Skip prompts. Inputs you haven't [answered in advance](06-tasks.md#answer-prompts-in-advance) use their defaults or fail if there's no default. |
| `--no-auto-reconnect` | Don't log back in after a disconnect. |
| `--user-resource` | Load [custom resources](03-profile.md#custom-resources). |
| `--no-summary` | Omit the task summary. |
| `-d`, `--detach` | Run in the background. Start the [background service](07-background.md#background-service) first. |

## Battle plans

A battle plan lists the Operators and actions needed for a stage. Use a plan or collection from [PRTS+](https://prts.plus), or a local file:

| Argument | Meaning |
| --- | --- |
| `prts://12345` | Plan 12345 |
| `prts://s12345` | Collection 12345 (not supported by `maa ssscopilot`) |
| `./12345.json` | Local plan file |

### Copilot battles

Before running `maa copilot`, open the right screen for the number of battles. For multiple battles, all stages must be in the same area.

| Plans | Starting screen | Squad selection |
| --- | --- | --- |
| One plan or a single-stage collection (default) | Squad screen with the Start button | Manual unless you add `--formation` |
| Multiple plans or a collection that expands to multiple battles | Area map containing the stages | Always automatic |
| Collection with `--raid auto`, even for one stage | Area map containing the stage | Always automatic |
| One plan with `--raid both` | Area map containing the stage | Manual unless you add `--formation` |

For manual selection, maa-cli lists the required Operators and waits for you to assemble the squad. **Automatic selection clears your current squad** before adding the Operators in the plan.

Run one battle with automatic squad selection:

```bash
maa copilot prts://12345 --formation
```

Run two plans in sequence:

```bash
maa copilot prts://12345 prts://12346
```

### Challenge Mode

Use `--raid` to choose the difficulty. For a single Challenge Mode battle, switch to Challenge Mode in the game first.

| Option | Effect |
| --- | --- |
| `--raid normal` (default) | Normal only |
| `--raid raid` | Challenge Mode only |
| `--raid both` | Normal and Challenge Mode once each |
| `--raid auto` | Use the difficulty in the plan, or Normal if unspecified |

### Stationary Security Service

Before running `maa ssscopilot`, finish preparations in the game and stay on the stage details screen with the Start Deployment button.

## Stop a task

Press `Ctrl+C` to stop the task and exit, leaving the game on the current screen. If the command still hasn't exited after a short wait, press `Ctrl+C` again to force it to quit.

Failed or interrupted tasks return a nonzero exit code. Scripts can use it to check for success.

## Task summary

When a run ends, maa-cli lists start and end times and results for each task, grouped by account if you used more than one.

```text
Summary
----------------------------------------
[Fight] 22:55:25 - 23:00:23 (4m 58s) Completed
Fight AP-5 2 times, drops:
1. 采购凭证 × 41, 龙门币 × 720
2. 采购凭证 × 42, 龙门币 × 720
total drops: 采购凭证 × 83, 龙门币 × 1440
```

These tasks also include detailed stats:

- Farming: stage, battle count, Sanity potions used, and drops
- Base rotations: Factory and Trading Post products and Operators in each facility
- Recruitment: tags, rarity, and whether recruitment started for each slot
- Integrated Strategies: exploration and investment counts

Operator recognition shows only the number of recognized Operators by default. Add `-v` to log the full catalog and the progression of recognized Operators when the run ends. For a finished background run, use its ID, for example `maa watch 3 -v`. An incomplete scan cannot tell you which Operators you do not own.

## Logs

By default, the terminal shows progress, drops, and other updates. Logs go to standard error and the task summary goes to standard output, so you can redirect them separately.

| Option | Level | Output |
| --- | --- | --- |
| `-vv` | `Trace` | Everything, including subtasks and unrecognized messages |
| `-v` | `Debug` | Debug details such as resolution and capture time |
| None | `Info` | Progress, warnings, and errors |
| `-q` | `Warn` | Warnings and errors |
| `-qq` | `Error` | Errors only |
| `-qqq` | Off | No logs |

Set the `MAA_LOG` environment variable to change the default level, for example `MAA_LOG=Warn`. `-v` and `-q` adjust verbosity relative to that level.

`--log-file` sends logs only to a file. By default, maa-cli names it after the run time and saves it in the directory shown by `maa dir log`. You can also name the file, for example `--log-file=run.log`.

<details>
<summary>Log prefixes</summary>

Each line starts with the time and level by default. Set `MAA_LOG_PREFIX` to `Never` to remove the prefix or `Auto` to keep it only in files.

</details>

### MaaCore logs

For recognition or tap issues, check the device's MaaCore log. Each device has its own `devices/<device>/debug/asst.log` under the parent of the log directory.

For example, on Linux the log for `127.0.0.1:5555` is at:

```text
~/.local/state/maa/devices/127.0.0.1_5555/debug/asst.log
```

## Screenshots and taps

You can control the device directly to test a connection or write scripts. Neither command starts the emulator or game. Both fail if the device is busy running a task.

| Command | Action |
| --- | --- |
| `maa screencap <file>` | Save a 1280 × 720 PNG screenshot. Use `-` for standard output. |
| `maa click <x> <y>` | Tap a pixel (`0 ≤ x < 1280`, `0 ≤ y < 720`), e.g., `maa click 640 360`. |

If disconnected, `maa click` reconnects and retries. The device may receive two taps.

## Shell completion

Package managers usually include completions. For other installations, enable dynamic completion in your shell configuration to complete custom task names too. For Bash:

```bash
source <(MAA_COMPLETE=bash maa)
```

`maa complete <shell>` generates static completion scripts for `bash`, `zsh`, `fish`, `powershell`, and `elvish`. Static scripts can't complete custom task names.

## Other commands

| Command | Action |
| --- | --- |
| `maa init <device-type>` | [Create a profile](02-quickstart.md#create-a-profile) |
| `maa device start`, `maa device stop` | [Start or stop an emulator](04-devices.md#starting-and-stopping-emulators) |
| `maa schedule` | Manage [schedules](07-background.md#schedules) |
| `maa daemon`, `maa ps`, `maa watch`, `maa cancel` | Manage the [background service](07-background.md#background-service) and its tasks |
| `maa install` | [Install MaaCore and resources](01-install.md#install-maacore) |
| `maa update` | [Update MaaCore and resources](08-update.md) |
| `maa hot-update` | Update resources and activity data without changing the MaaCore version |
| `maa self update` | Update the maa-cli command-line tool |
| `maa activity [client]` | List open events and stages (default: official mainland China server) |
| `maa remainder <period>` | Find today's remainder in a [custom cycle](06-tasks.md#custom-cycles), and use `--timezone` to choose a time zone or client |
| `maa dir <directory>` | Print a path, e.g., `maa dir config` for the configuration directory |
| `maa version` | Show maa-cli and MaaCore versions |
| `maa convert <input> [output]` | Convert between TOML, YAML, and JSON |
| `maa import <file-or-URL>` | Import a file into the configuration directory. Defaults to a task file; use `-t` for other types. |
| `maa migrate` | [Migrate old settings](09-migration.md) |
| `maa cleanup` | Press Enter to confirm cleanup of caches, logs, debug files, and leftovers from 0.7. Downloads in use are skipped. The MaaResource repository is kept. If Git is installed, maa tries to run `git gc --auto` on it. |
| `maa mangen --path <directory>` | Generate man pages |
