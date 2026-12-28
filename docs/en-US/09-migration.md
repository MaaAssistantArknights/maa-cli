# Upgrading from 0.7

Your installed MaaCore and resources still work after upgrading to 0.8. Whether you need to migrate immediately depends on the commands you use:

- **Running tasks with `maa run`**: 0.8 still reads v1 files from 0.7. You can keep using old profiles with old task files, but you can't mix v1 and v2 files.
- **Running built-in tasks such as `maa fight` directly**: You need a v2 profile. Either [migrate your existing files](#migrate-v1-files) or [create a new profile](02-quickstart.md#create-a-profile) with `maa init <device-type>`.

v2 supports multiple accounts in sequence and checks your configuration before running tasks. Migrate before upgrading to 0.9, which will drop v1 support. For the old syntax, see the [0.7.9 guide][v1-doc].

## Breaking changes

### Commands and scripts

| In 0.7 | What changed in 0.8 |
| --- | --- |
| Client, account, or reporting options for `maa startup`, `maa closedown`, or `maa fight` | Set these in your [profile](03-profile.md#profile). |
| `-a` or `--addr` | Both options are gone in v1 and v2. Use `connection.address` in v1 or follow the [device-specific instructions](04-devices.md#connection-addresses) in v2. Select a profile with `-p <name>` in scripts and schedules. |
| Parameter files in `overlays/` | Move the settings you still need to the command line or a [custom task](06-tasks.md), then move the old file out of the directory. The corresponding built-in task fails if the file is still there. |
| `maa init` | Use `maa init <device-type>` to generate a v2 TOML profile. Choose a new name with `--name` to keep your v1 profile. |
| `maa migrate wpf` | Generates v2 task files that require a v2 profile. |

### Installation and updates

- **Prebuilt Linux binaries** require glibc 2.39 or later. On older systems, use [Homebrew](01-install.md#package-managers) or [build from source](01-install.md#build-from-source).
- **Building from source**: Remove `git2`, `vendored-openssl`, and `vendored-libgit2` from `--features`. Built-in Git support is always enabled.
- **Resource updates over SSH**: Install `ssh`. Remove `passphrase` from your old settings and use `ssh-agent` or enter the passphrase in the terminal.
- **Installation paths in scripts**: Get current paths with `maa dir library`, `maa dir resource`, and `maa dir hot-update`. Updates may change where MaaCore and resources live.

On the first update, 0.8 installs MaaCore and resources in new directories and keeps the old files so you can roll back to 0.7. Run `maa cleanup` only when you're sure you won't need to roll back.

## Migrate v1 files

Version 0.8.0-beta.2 removed `maa migrate v1`, which converted one file at a time. Run `maa dir config` to find your configuration directory. Check your scripts, schedules, and usual commands to see which profile each task uses. Keep the originals and give the v2 files new names. Changing just the extension won't work because maa-cli [reads only one file](03-profile.md#file-formats) per name.

### Two tasks sharing a v1 profile

In this example, `maa run daily` and `maa run jp` use the same ADB device. The first runs on the official mainland China server and reports anonymously to Penguin Statistics. The second runs on the Japanese server with reporting disabled. Both expect the game to be running and leave it open when they finish.

`profiles/default.yaml`

```yaml
connection:
  preset: ADB
  address: "127.0.0.1:5555"
```

`tasks/daily.yaml`

```yaml
client_type: Official
tasks:
  - type: Fight
    params:
      times: { default: 2 }
      report_to_penguin: true
    variants:
      - condition: { type: Weekday, weekdays: [Mon, Wed], timezone: Official }
        params: { stage: "1-7" }
      - condition: { type: Weekday, weekdays: [Tue, Thu], timezone: Official }
        params: { stage: CE-6 }
```

`tasks/jp.yaml`

```yaml
client_type: YoStarJP
tasks:
  - type: Fight
    params:
      stage: { alternatives: ["1-7", "1-8"], default_index: 1 }
      times: 1
```

### Separate profiles for different clients and reporting settings

In v2, the profile specifies the game client and reporting settings. Create a profile for each combination and select it with `-p`. Even if two tasks use the same client, they need separate profiles if only one reports results or they use different reporting IDs. If you specified an account in v1, check [`account`](03-profile.md#accounts) or [`sessions`](06-tasks.md#multiple-accounts) and enable login with `start_game: true`.

`profiles/cn.yaml`

```yaml
version: 2
client_type: Official
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
report:
  penguin: { enable: true }
```

`profiles/jp.yaml`

```yaml
version: 2
client_type: YoStarJP
device:
  type: Generic
  address: "127.0.0.1:5555"
  controller: { type: ADB, touch_mode: MiniTouch }
behavior: { auto_reconnect: always }
```

### Conditions and prompts

`daily` runs Monday through Thursday by the in-game calendar. In v1, maa-cli skips the task if none of the `variants` match. In v2, it runs the task with the base parameters if none of the `overrides` match. Use `if` to limit the days the task runs, then use `overrides` to switch to CE-6 on Tuesdays and Thursdays. Move `times` from `params` to `inputs` so pressing Enter still selects two runs.

`tasks/daily-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    if: { weekdays: [Mon, Tue, Wed, Thu], timezone: Game }
    params: { stage: "1-7" }
    inputs:
      times: { default: 2 }
    overrides:
      - if: { weekdays: [Tue, Thu], timezone: Game }
        params: { stage: CE-6 }
```

If you used `strategy: merge` to combine multiple matches, use `override_strategy: merge` and keep the original order. If different conditions call for different prompts, split the task into separate tasks with mutually exclusive `if` conditions.

For `jp`, move the stage choices from `alternatives` to `options`. The first choice still has `default_index: 1`. Keep the fixed run count in `params`.

`tasks/jp-v2.yaml`

```yaml
version: 2
start_game: false
close_game: false
tasks:
  - type: Fight
    params: { times: 1 }
    inputs:
      stage: { options: ["1-7", "1-8"], default_index: 1 }
```

### Comparing dry runs

Use maa-cli 0.8 to preview each task with its old and new profiles. These commands use `--batch` to select the default answers. If a prompt has no default or you want to check other choices, omit `--batch` and enter the same answers in a terminal for both versions. Piping answers into v2 automatically enables batch mode and ignores the piped input.

```bash
maa run daily --dry-run --batch -vv
maa run daily-v2 -p cn --dry-run --batch
maa run jp --dry-run --batch -vv
maa run jp-v2 -p jp --dry-run --batch
```

v1 requires MaaCore and its resources to be installed. `Unstarted` in the summary means the task didn't run. Look for the parameters in the `Adding task` messages that `-vv` writes to standard error. v2 prints the plan directly. Compare the task order, stages, run counts, clients, and reporting settings. The output formats differ, and each preview only covers the current conditions. Check cases where the task runs with its base parameters, uses an override, or gets skipped.

`--dry-run` doesn't connect to the device. Check the touch mode and reconnection policy separately. Both new profiles explicitly set `MiniTouch` and `auto_reconnect: always`. Automatic login after a disconnect only works when maa-cli starts the game, so it won't apply to these tasks with `start_game: false`. Once you've verified the new files, update the task names and `-p` arguments in your scripts and schedules.

### Migration with an AI agent

```text
Read https://github.com/MaaAssistantArknights/maa-cli/blob/v0.8.0-beta.2/docs/en-US/09-migration.md and help me migrate my maa-cli configuration from v1 to v2. Run maa dir config, read the entire configuration directory, and check related scripts and scheduled tasks. List the actual task and profile combinations.
Keep all original files and give the v2 files new names. Ask me before deciding how to handle accounts, login, reporting, or settings that spend resources such as Sanity potions or Originite Prime. Don't include full account or reporting IDs in your reply.
Preview the old files with --dry-run -vv and the new files with --dry-run. Use the same answers and compare each task and its parameters. List differences, conditions you didn't cover, and behavior the previews can't verify. Don't run tasks for real or change any scripts or schedules.
```

### Differences between v1 and v2

| v1 | v2 |
| --- | --- |
| `variants` sets parameters and skips the task if nothing matches | [`if`](06-tasks.md#conditions) decides whether to run; [`overrides`](06-tasks.md#conditional-overrides) changes parameters. |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"], timezone = "Game" }` (client names are not accepted). |
| `StartUp` and `CloseDown` tasks, or `startup` and `closedown` | [`start_game` and `close_game`](06-tasks.md#starting-and-closing-the-game) launch the game before tasks and close it afterward by default. |
| Interactive parameters in `params` | Move these to [`inputs`](06-tasks.md#runtime-inputs). |
| `account_name` in `StartUp` | [`account`](03-profile.md#accounts) in the profile or [`sessions`](06-tasks.md#multiple-accounts) in the task file |
| `[connection]` and `preset` | [`[device]`](04-devices.md) and `type`. Set touch mode in `[device.controller]`. Its default depends on device type. |
| `global_resource` and `platform_diff_resource` in `[resource]` | Determined by [`client_type`](03-profile.md#game-clients) and device type |
| Log back in after every disconnect | [`behavior.auto_reconnect`](03-profile.md#reconnecting-after-a-disconnect) defaults to `"once"`, at most one retry per account. |

v2 no longer supports `MaaFwAdb` touch mode. Use `MaaTouch` instead. If you used `MaaFwAdb` for faster screenshots, choose the [matching emulator type](04-devices.md) in your profile.

## Migrate resource settings in `cli.toml`

0.8 still supports `resource.backend` and `[resource.remote]`. If you switch to the new [`[resource.source]`](08-update.md#resources) format, remove both old settings. You can't mix the two formats.

For example, to download resources with the system Git executable:

```toml
[resource]
auto_update = true

[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

The `libgit2` backend is gone. If your old configuration specifies `libgit2`, maa-cli automatically uses the built-in `gix` instead.

## Import tasks from the WPF GUI

Export `gui.json` from the MAA Windows GUI, then convert it to a v2 task file and import it:

```bash
maa migrate wpf gui.json daily.yaml
maa import daily.yaml
```

If `gui.json` contains several profiles, the converter prompts you to pick one. To choose `Default` directly, add `--profile-name Default` to `maa migrate wpf`.

This feature is experimental. Before the first run, check the following:

- **Client**: Follow the prompts to set [`client_type`](03-profile.md#game-clients) in your v2 profile to match the GUI.
- **Disabled tasks**: The converter keeps all tasks except a disabled startup task. Disabled tasks appear in YAML with `enable: false`.
- **Event stages**: The file records event dates available at conversion time. They won't update automatically.
- **Custom base plans**: Check `filename`. Relative paths start at `$MAA_CONFIG_DIR/infrast`. You can also specify the plan during conversion with `--custom-schedule <file>`.
- **BlackFlow start runs** require both `blackflow_start_animals` and `blackflow_start_rewards`. If you selected no animals or rewards, the converted task keeps `[]` and `0`.

Finally, preview the imported task:

```bash
maa run daily --dry-run
```

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/en-US/config.md
