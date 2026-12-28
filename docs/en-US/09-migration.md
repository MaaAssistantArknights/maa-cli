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

This example converts `profiles/default.toml` to `profiles/main.toml` and `tasks/daily.toml` to `tasks/daily-v2.toml`. Test under new names so `maa run daily` can still use your old files. Don't just change the extension: maa-cli [reads only one file](03-profile.md#file-formats) per name.

### Convert the files

From the configuration directory shown by `maa dir config`, run:

```bash
maa migrate v1 profile profiles/default.toml profiles/main.toml
maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
```

Migration leaves the originals untouched but doesn't copy comments. If a setting can't convert automatically, such as a client selected at run time, the command points to it and skips writing that output file. Adjust the setting as directed and try again.

### Check the client and reporting settings

v1 allowed client and reporting options in task files. v2 keeps them in the profile. Follow the migration prompts to check `profiles/main.toml` and add any missing settings.

For example, if you play on the official mainland China server and report to Penguin Statistics, make sure `client_type = "Official"` appears before the first table header, then check the reporting settings:

```toml
[report.penguin]
enable = true
id = "12345678"
```

Replace `id` with your own user ID or omit the line to report anonymously.

### Test and switch over

Preview the new task and check the stage, run count, and task order:

```bash
maa run daily-v2 -p main --dry-run
```

If everything looks right, run it once:

```bash
maa run daily-v2 -p main
```

Migrate any other v1 tasks that share the profile first. Once you've verified everything, move the old files out of the configuration directory. Rename `main.toml` to `default.toml` and `daily-v2.toml` to `daily.toml`. Now `maa run daily` uses the new files.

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

v2 no longer supports `MaaFwAdb` touch mode. Migration replaces it with `MaaTouch`. If you used `MaaFwAdb` for faster screenshots, choose the [matching emulator type](04-devices.md) in your profile.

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
