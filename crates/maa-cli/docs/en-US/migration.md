# Upgrade From 0.7

0.8 has a new configuration format v2, which supports several accounts and finds mistakes before a run. `maa run` of 0.8 still supports the old format v1, but 0.9 will not. See the [documentation of 0.7.9][v1-doc] for the format v1.

## Incompatible Changes

| Change | What to do |
| --- | --- |
| The prebuilt binaries for Linux need glibc 2.39 or newer | [Build from source](install.md#build-from-source) on older systems |
| [Predefined tasks](usage.md#predefined-tasks) such as `maa fight` need a profile of v2 | Create one with `maa init`, or [migrate](#migrate-config-v1) yours |
| `maa startup`, `maa closedown` and `maa fight` have no options for the client, the account and the reports any more | Set them in the [profile](config.md#profile) |
| Both v1 and v2 reject `-a` and `--addr` | Set `connection.address` in v1 or `device.controller.address` in v2 (`device.address` for AVD). Use `-p <name>` to select the profile in scripts and scheduled tasks |
| Files in `overlays/` are not read any more, and a predefined task fails if there is one for it | Move the parameters to the command line or to a [custom task](tasks.md), and delete the file |
| `maa init` creates a profile of v2, in TOML format by default | If you have task files of v1, choose another name with `--name`, or migrate them first |
| `maa migrate wpf` creates task files of v2 | Use them with a profile of v2 |
| Updating the resources over SSH needs an installed `ssh`, and `passphrase` is not read any more | Use ssh-agent, or enter the passphrase in the terminal |
| The installation directories of MaaCore and the resources change with every update | Get them in scripts with `maa dir library`, `maa dir resource` and `maa dir hot-update` |
| `maa remainder` uses the game time of a profile of v2 by default instead of the local time | Add `--timezone=Local` for the local time |
| The Cargo features `git2`, `vendored-openssl` and `vendored-libgit2` are removed, the built-in implementation of Git is always enabled | Change `--features` if you build from source |

MaaCore and the resources installed by 0.7 keep working until the next update. Updates are installed to new directories and do not change the files of 0.7, so it is still possible to go back to 0.7. Run `maa cleanup` to delete these files when they are no longer needed.

## Migrate Config v1

The profile and the task file of a run must have the same version, so migrate them together. This example uses `profiles/default.toml` and `tasks/daily.toml`:

1. Convert them to new files. The original files stay as they are, and their comments are not copied:

   ```bash
   cd "$(maa dir config)"
   maa migrate v1 profile profiles/default.toml profiles/main.toml
   maa migrate v1 task tasks/daily.toml tasks/daily-v2.toml
   ```

2. Check the profile as the commands tell you. The old task files contain the client and the reports, which now belong in the new profile:

   ```toml
   client_type = "Official"

   [report.penguin]
   enable = true
   id = "12345678"
   ```

3. Preview the converted task, then execute it:

   ```bash
   maa run daily-v2 -p main --dry-run
   maa run daily-v2 -p main
   ```

When everything is migrated, you can delete the old files and give their names to the new ones. An old and a new file must not differ only in their extension, because maa-cli only reads one of them.

If a task file does something that v2 cannot do, such as asking for the client, the command points to it and does not create a file.

### Differences Between v1 and v2

| v1 | v2 |
| --- | --- |
| `variants` decide the parameters, and a task without a matching one is skipped | [`overrides`](tasks.md#change-parameters-by-condition) change the parameters, and [`if`](tasks.md#conditions) decides whether to execute the task |
| `condition = { type = "Weekday", weekdays = ["Mon"], timezone = "Official" }` | `if = { weekdays = ["Mon"] }`, with the game time by default |
| `StartUp` and `CloseDown` tasks, or `startup` and `closedown` | [`start_game` and `close_game`](tasks.md#start-and-close-the-game), by default the game is started before all tasks and closed after them |
| Parameters to ask for are in `params` | They are in [`inputs`](tasks.md#inputs) |
| `account_name` of `StartUp` | [`account`](config.md#account) of the profile, or [`sessions`](tasks.md#several-accounts) of the task file |
| `[connection]` with `preset` | Set `type` in [`[device]`](config.md#devices). For a regular ADB connection, choose `Generic` and put connection settings in `[device.controller]` |
| `touch_mode` in `[instance_options]` | `device.controller.touch_mode` now defaults to `MaaTouch` instead of `MiniTouch`. For `MaaFwAdb`, migration prints a message and selects `MaaTouch` |
| `global_resource` and `platform_diff_resource` in `[resource]` | Decided by [`client_type`](config.md#client) and the type of the device |
| Always logs in again after the connection is lost | [`behavior.auto_reconnect`](config.md#other-options) is `"once"` for each account by default |

## Resources in `cli.toml`

`cli.toml` does not need a migration. `resource.backend` and `[resource.remote]` still work, and the backend `libgit2` means `gix`. If you change to [`[resource.source]`](cli-config.md#resources), remove both of them, because the old and the new form cannot be mixed:

```toml
[resource]
auto_update = true

# resource.backend and [resource.remote] before
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

## Migrate Tasks of the WPF GUI

`maa migrate wpf` converts the exported configuration of the Windows GUI of MAA to a task file. This is experimental, so check the file carefully before you use it:

```bash
maa migrate wpf gui.json daily.yaml
maa migrate wpf gui.json daily.yaml --profile-name Default # choose one of its configurations
```

- By default, the current configuration of the GUI is used. Without an output file, `gui.toml` is created next to `gui.json`. The command fails if the file exists.
- The command tells you the client of the GUI. Set `client_type` in the profile to the same one.
- Disabled tasks are kept with `enable = false`.
- The opening times of event stages come from the events at the time of the migration, and are not updated later.
- The paths of infrastructure plans stay the same. Check that they exist on this computer.

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/en-US/config.md
