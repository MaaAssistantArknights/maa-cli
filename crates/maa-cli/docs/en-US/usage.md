# Usage

maa-cli's main functionality is to automate Arknights game tasks by calling MaaCore. Additionally, for convenience, maa-cli also provides functions to manage MaaCore.

## Manage MaaCore

maa-cli can install and update MaaCore and resources by running the following commands:

```bash
maa install # Install MaaCore and resources
maa update # Update MaaCore and resources
```

An update installs the new version into its own directory and switches to it when it is complete. It does not affect running tasks, and the installed version stays usable if the update fails. Later updates remove old versions that are no longer in use. Versions share the files that did not change, so do not edit the installed files.

Get the directories of the current version with `maa dir library` and `maa dir resource`. They change with every update.

## Update maa-cli Itself

maa-cli can update itself by running the following command:

```bash
maa self update
```

**Note**: Users who installed maa-cli via a package manager should use the package manager to update maa-cli. This command will not work for those users.

By default, maa-cli is only updated when the selected channel has a newer version. To install the version of the selected channel even if it is older than the current one (e.g. to switch from nightly back to stable), add `--force`. Nothing is done if the versions are the same:

```bash
maa self update stable --force
```

## Initialize Configuration

Once MaaCore is installed, you can typically run tasks directly without additional configuration. However, the default configuration may not be suitable for all users, so you can initialize the configuration with:

```bash
maa init
```

This command interactively creates a profile with `version = 2`, which contains the game client and the connection. By default, it is written to `profiles/default.toml`. Use `--name` for another name. If there are task files with `version = 1` or without a version, the default profile is not created right away, because these task files cannot be used with it and have to be [migrated](#migrate-config-v1) first.

## Run Tasks

After installing and configuring MaaCore, you can run tasks. maa-cli supports two types of tasks: predefined tasks and custom tasks.

### Predefined Tasks

For common tasks, maa-cli provides several predefined options:

- `maa startup`: Start the game and enter the main interface.
- `maa closedown`: Close the game client. With Waydroid, `--runtime` also stops Waydroid.
- `maa fight [stage]`: Run a combat task. `[stage]` is the stage name like `1-7`; leave empty to select the last or current stage.
- `maa copilot <maa_uri>...`: Auto-run copilot tasks. `<maa_uri>` is the task URI, multiple URIs will execute in sequence. `maa_uri` can be `maa://1234` or a local file path like `./1234.json`.
- `maa ssscopilot <maa_uri>`: Auto-run Stationary Security Service tasks. `<maa_uri>` is the task URI.
- `maa roguelike <theme>`: Auto-run Integrated Strategy. `<theme>` is the theme, with options including `Phantom`, `Mizuki`, `Sami`, `Sarkaz`, and `JieGarden`.
- `maa reclamation <theme>`: Auto-run Reclamation Algorithm. `<theme>` is the theme, currently only `Tales` is available.

These tasks accept various parameters. You can view the specific parameters with `maa <task> --help`.

Predefined tasks require a profile with `version = 2`, which sets the client, the account and the reports. Except for `maa startup`, they use the game as it is, and neither start it nor switch the account.

Use `maa copilot 'prts://s12345' --raid auto` to run each task in a set at its declared normal and/or raid difficulty. Tasks without a difficulty default to normal. Sets use multi-task mode and must start from the map for their shared area. The default remains `--raid normal`.

For example, if you want to open the game, use 3 sanity potions to farm BB-7, and then close the game, you can run:

```bash
maa startup && maa fight BB-7 -m 3 && maa closedown
```

### Custom Tasks

MAA supports so many tasks that maa-cli cannot provide predefined options for all of them, and you may need to run several tasks as in the example above. Custom tasks combine different tasks, use conditions to decide whether and with which parameters to execute them, and can log in to several accounts one after another, so they are suitable for automating your daily routine. They are defined by configuration files. See the [Custom Task Documentation][custom-task] for their location and format.

Execute a custom task with `maa run <task>`, where `<task>` is the file name without the extension:

```bash
maa run daily --dry-run    # preview the tasks to execute
maa run daily              # execute the task `daily`
maa run daily -p mumu      # use the profile named `mumu`
maa run daily -S stage=1-7 # answer the input with the `id` `stage` in advance
```

`--dry-run` does not connect to the device. It lists the tasks of each account with their final parameters, or with the reason for skipping them. Only the first and the last character of accounts and report IDs are shown.

Pressing `Ctrl+C` during a run stops the current task and exits, while the game stays as it is. `maa run` exits with a non-zero status if any task fails.

### Migrate Config v1

Profiles and task files without `version` use the format v1. `maa run` still supports them, but 0.9 will not. The profile and the task file of a run must have the same version. These commands convert them to v2 and preview the converted tasks:

```bash
cd "$(maa dir config)"
maa migrate v1 profile profiles/default.toml profiles/main-v2.toml
maa migrate v1 task tasks/daily.yaml tasks/daily-v2.yaml
maa run daily-v2 -p main-v2 --dry-run
```

- Each command converts one file and keeps the original. Comments are not copied to the new file.
- The new file needs another name. The command fails if only the extension differs, because maa-cli would read only one of the files.
- In v2, the profile decides the client, the reports and the external environment. The commands list the settings that you have to check in the profile.
- If a task file does something that v2 cannot do, such as asking for the client when it runs, the command points to it and writes nothing.

### Migrate WPF GUI Tasks

> **Experimental** — Migration results may be inaccurate. Review the generated configuration before running it, even if no issues were reported.

```bash
maa migrate wpf gui.json
maa migrate wpf gui.json daily.yaml --profile-name Default
```

The generated task file uses the format v2. The profile decides the client, so the command tells you which one the GUI uses. Check that the profile uses the same one. By default, the command writes a sibling file with the same name and a `.toml` extension (e.g. `gui.toml`). If the output file already exists, migration fails and leaves it unchanged. Supply a different output path as the second argument. Use `--profile-name` to select a configuration by name.

At the selection prompt, pressing Enter or using `--batch` selects the current GUI configuration, or the first entry if the current one is unavailable. If input ends before you answer, the command leaves the output file untouched.

Disabled tasks are kept with `enable = false`. Stage schedules assume the official Chinese server by default. Event dates come from the local activity data at migration time and do not update automatically. If that data is unreadable, affected stages are treated as always open. Base schedule paths are copied verbatim, so check that they still resolve from the new location.

See the [MAA integration guide](https://maa.plus/docs/en-us/protocol/integration.html) for task parameters.

### Task Summary

Both predefined and custom tasks output summary information upon completion, including each subtask's runtime (start time, end time, duration). For certain tasks, result summaries include:

- `fight` task: Stage name, number of runs, sanity potions used, and drop statistics
- `infrast`: Operators assigned to each facility, including product types for factories and trading posts
- `recruit`: Tags, star ratings, and status for each recruitment, plus total recruitment count
- `roguelike`: Exploration count, investment count

The summary is grouped by account if there are several. If you don't want task summaries, disable them with the `--no-summary` parameter.

### Task Logging

maa-cli outputs logs with the following levels (low to high): `Error`, `Warn`, `Info`, `Debug`, and `Trace`. The default level is `Warn`. Set the log level via the `MAA_LOG` environment variable (e.g., `MAA_LOG=debug`) or use `-v` to increase and `-q` to decrease the level.

By default, logs go to standard error (stderr). The `--log-file` option can redirect logs to a file at `$(maa dir log)/YYYY/MM/DD/HH-MM-SS.log`, where `$(maa dir log)` is the log directory obtainable via `maa dir log`. You can also specify a custom log path with `--log-file=path/to/log`.

All logs normally include a timestamp and level prefix. The `MAA_LOG_PREFIX` environment variable controls this behavior: `Always` always includes prefixes, `Auto` includes prefixes in log files but not in stderr output, and `Never` omits prefixes even in log files.

The logs and debug images of MaaCore are in `$(maa dir log)/../devices/<device>/debug`, where `<device>` depends on the address of the device, such as `127.0.0.1_16384`, or is `waydroid` for Waydroid. With config v1, the logs of MaaCore are in `$(maa dir log)`.

### Other Subcommands

Besides the above commands, maa-cli provides additional subcommands:

- `maa list`: List all available tasks
- `maa dir <dir>`: Get a specific directory path, such as `maa dir config` for the configuration directory
- `maa version`: Get version information for `maa-cli` and `MaaCore`
- `maa convert <input> [output]`: Convert between `JSON`, `YAML`, or `TOML` format files
- `maa complete <shell>`: Generate auto-completion scripts
- `maa activity [client]`: Get current in-game activity information, with `[client]` defaulting to `Official`
- `maa cleanup`: Clean the `maa-cli` and `MaaCore` caches. Pressing Enter or using `--batch` confirms deletion of the listed files. Entering `n` or reaching the end of input leaves them intact.
- `maa import <file> [-t <type>]`: Import a configuration file, with `-t` specifying the type (e.g., `cli`, `profile`, `infrast`)

For more command information, use `maa help`. For specific command details, use `maa help <command>`.

[custom-task]: config.md#custom-tasks
