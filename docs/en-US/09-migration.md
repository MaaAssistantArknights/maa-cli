# Upgrading from 0.7

If you installed MaaCore with `maa install`, run `maa install` again after upgrading to 0.8 to reinstall MaaCore and its resources. If a package manager installed MaaCore, just run `maa hot-update` to download the resources.

Whether you need to migrate your configuration immediately depends on the commands you use.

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

The default directories have changed on macOS and Windows. Linux and custom paths are unaffected. If maa-cli finds your configuration in the old directory, follow the instructions in the error message to copy it to the new one. Scheduled tasks will fail until you do.

- **Prebuilt Linux binaries** require glibc 2.39 or later. On older systems, use [Homebrew](01-install.md#package-managers) or [build from source](01-install.md#build-from-source).
- **Building from source**: Remove `git2` from `--features`. Built-in Git support is always enabled.
- **Resource updates over SSH**: Install `ssh`. Remove `passphrase` from your old settings and use `ssh-agent` or enter the passphrase in the terminal.
- **Installation paths in scripts**: Get current paths with `maa dir library`, `maa dir resource`, and `maa dir hot-update`. Updates may change where MaaCore and resources live.

Version 0.8 uses new installation directories. Run `maa cleanup` to remove the old files once you no longer need to roll back to 0.7.

## Migrate v1 files

Run `maa dir config` to locate your files. Keep the originals and use different names for the new files. Set `version: 2` at the top level of both the profile and the task file (`version = 2` in TOML).

### [Profile](03-profile.md) settings (`profiles/`)

| Where to find it in v1 | v2 profile |
| --- | --- |
| `connection.preset` | `device.type`. Use `Generic` for standard ADB or the appropriate [device type](04-devices.md). |
| `connection.address`, `connection.adb_path` | `device.address`, `device.adb_path`. Omit `address` for devices that detect it automatically. |
| `connection.config` | `device.controller.config` |
| `instance_options.touch_mode` | `device.controller.touch_mode`. For `MacPlayTools`, set `device.type = "PlayCover"` and omit `touch_mode`. |
| `instance_options.adb_lite_enabled` | `device.controller.adb_lite` |
| `instance_options.kill_adb_on_exit` | Remove this field. v2 has no equivalent. |
| `instance_options.deployment_with_pause` | `behavior.deployment_with_pause` |
| `resource.global_resource`, `resource.platform_diff_resource` | Remove both. `client_type` and `device.type` select the resources. |
| `resource.user_resource` | `advanced.user_resource` |
| `static_options.cpu_ocr`, `static_options.gpu_ocr` | `advanced.inference_engine`. Use `"cpu"` for CPU or a GPU selector string such as `"webgpu:0"`. |
| `behavior.auto_reconnect` | Change `true` to `"always"` and `false` to `"never"`. The default changes from every disconnect to [once per account](03-profile.md#reconnecting-after-a-disconnect). |
| `client_type` or `params.client_type` in a task file | `client_type`. Remove `params.server` from tasks. The client determines the reporting server. |
| `params.account_name` in `StartUp` | [`account`](03-profile.md#accounts). For multiple accounts, set `account` in each entry of [`sessions`](06-tasks.md#multiple-accounts) in the task file. Enable `start_game` to log in. |
| `params.report_to_penguin`, `params.penguin_id` | `report.penguin.enable`, `report.penguin.id` |
| `params.report_to_yituliu`, `params.yituliu_id` | `report.yituliu.enable`, `report.yituliu.id` |

For an ADB controller, set `device.controller.type` to `ADB`. If the client, [reporting](03-profile.md#reporting) settings or IDs differ, create separate profiles and select one with `-p`.

v2 no longer supports `MaaFwAdb` touch mode. Use `MaaTouch` instead. If you used `MaaFwAdb` for faster screenshots, choose the [matching emulator type](04-devices.md) in your profile.

### [Task file](06-tasks.md) settings (`tasks/`)

| Where to find it in v1 | v2 task file |
| --- | --- |
| `StartUp` and `CloseDown` tasks, or `startup` and `closedown` | Remove these tasks and set `start_game` and `close_game` at the top level. Both default to `true`. Set each action you previously skipped to `false`. |
| Task `type` | Match the capitalization of the task name. Change `fight` or `FIGHT` to `Fight` and `ssscopilot` to `SSSCopilot`. |
| `params` | Check the spelling and capitalization of parameter names. Remove parameters the task does not support. Keep fixed values in `params`. Move prompts to [`inputs`](06-tasks.md#runtime-inputs) alongside `params`. Each parameter belongs in only one of the two. |
| `alternatives` | Rename to `options`. `default_index` still starts at 1. Set `default_index: 1` to keep the implicit first choice from v1. |
| `deps` | Remove `deps`. v2 cannot make a prompt depend on another answer. Configure the alternatives separately. |
| `variants` | For one variant, put the condition in the task's [`if`](06-tasks.md#conditions) and merge its parameters into `params`. For multiple variants, use [`overrides`](06-tasks.md#conditional-overrides) with `if` and `params` in each entry. |
| `strategy` | `override_strategy` (`first` / `merge`) |

If you already use v2, remove `type` from each prompt under `inputs`. Keep the task’s own `type`. For example, change `times: { type: int }` to `times: {}`.

**Check when tasks should be skipped.** v1 skips a task when no variant matches. v2 runs it with the base parameters when no override matches. To preserve the skip, list all branch conditions under `any` in the task's `if`. Omit the task's `if` if a variant always matches.

`overrides` only sets fixed values. For different prompts per branch, use separate tasks with mutually exclusive `if` conditions.

| Condition `type` | Fields in `if` (remove `type`) |
| --- | --- |
| `Always` | Omit the task's `if`. For a final fallback under `first`, wrap the preceding conditions in `any` and negate it with `not`. |
| `Weekday` | `weekdays` |
| `DayMod` | `divisor`, `remainder` |
| `Time` + `start`, `end` | `time_from`, `time_until` |
| `DateTime` + `start`, `end` | `date_from`, `date_until` |
| `OnSideStory` | `on_side_story: true`. Remove `client`. The profile's `client_type` determines which events to check. |
| `And` / `Combined` + `conditions` | `all` |
| `Or` + `conditions` | `any` |
| `Not` + `condition` | `not` |

Replace a client name in `timezone` with `Game` to use the profile's client. Keep integer offsets and omitted time zones unchanged.

### Comparing dry runs

Use maa-cli 0.8 to preview each task with its old and new profiles. These commands use `--batch` to select the default answers. If a prompt has no default or you want to check other choices, omit `--batch` and enter the same answers in a terminal for both versions. Piping answers into v2 automatically enables batch mode and ignores the piped input.

```bash
maa run daily -p default --dry-run --batch -vv
maa run daily-v2 -p default-v2 --dry-run --batch
```

v1 requires MaaCore and its resources to be installed. `Unstarted` in the summary means the task didn't run. Look for the parameters in the `Adding task` messages that `-vv` writes to standard error. v2 prints the plan directly. Compare the task order, stages, run counts, clients, and reporting settings. The output formats differ, and each preview only covers the current conditions. Check cases where the task runs with its base parameters, uses an override, or gets skipped.

`--dry-run` doesn't connect to the device. Check touch mode separately. v2 only logs in again if it started the game during this run. With `start_game: false`, even `"always"` has no effect. After verification, update task names and `-p` arguments in scripts and schedules.

### Migration with an AI agent

```text
Run maa --version and replace <ref> with the matching tag (nightly for Nightly builds). Read https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/<ref>/docs/en-US/09-migration.md and help me migrate my maa-cli configuration from v1 to v2. Run maa dir config, read the entire configuration directory, and check related scripts and scheduled tasks. List the actual task and profile combinations.
Keep all original files and give the v2 files new names. Ask me before deciding how to handle accounts, login, reporting, or settings that spend resources such as Sanity potions or Originite Prime. Don't include full account or reporting IDs in your reply.
Preview the old files with --dry-run -vv and the new files with --dry-run. Use the same answers and compare each task and its parameters. List differences, conditions you didn't cover, and behavior the previews can't verify. Don't run tasks for real or change any scripts or schedules.
```

## Migrate resource settings in `cli.toml`

Remove `[core.components]` and `[cli.components]` from `cli.toml` and drop `--no-resource` from installation and update scripts. Both sections are ignored. The MaaCore library and base resources now update together. Setting `binary = false` no longer prevents `maa self update` from updating the executable.

maa-cli no longer tests the speed of MaaCore download mirrors. Remove `--test-time` (`-t`) from install and update scripts or the commands will fail. You can leave `core.test_time` in `cli.toml`. It is ignored.

Every automatic resource check now queries MirrorChyan when it is the selected source. The old `resource.source.check_interval` setting is ignored. The `hot_update.check_interval` setting still controls checks for event data and urgent fixes.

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

If you omit `backend` or previously selected `"libgit2"`, maa-cli now uses the built-in `gix` client. To keep using system Git, set `backend = "git"` and install Git 2.41 or later.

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
