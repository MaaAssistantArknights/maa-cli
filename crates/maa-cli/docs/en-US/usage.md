# Usage

maa-cli's main functionality is to automate Arknights game tasks by calling MaaCore. Additionally, for convenience, maa-cli also provides functions to manage MaaCore.

## Manage MaaCore

maa-cli can install and update MaaCore and resources by running the following commands:

```bash
maa install # Install MaaCore and resources
maa update # Update MaaCore and resources
```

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

With this command, you can interactively configure [MaaCore-related settings][config-core].

## Run Tasks

After installing and configuring MaaCore, you can run tasks. maa-cli supports two types of tasks: predefined tasks and custom tasks.

### Predefined Tasks

For common tasks, maa-cli provides several predefined options:

- `maa startup [client]`: Start the game and enter the main interface. `[client]` is the client type; leave empty to not start any game client.
- `maa closedown [client]`: Close the game client. `[client]` is the client type, defaulting to `Official`.
- `maa fight [stage]`: Run a combat task. `[stage]` is the stage name like `1-7`; leave empty to select the last or current stage.
- `maa copilot <maa_uri>...`: Auto-run copilot tasks. `<maa_uri>` is the task URI, multiple URIs will execute in sequence. `maa_uri` can be `maa://1234` or a local file path like `./1234.json`.
- `maa ssscopilot <maa_uri>`: Auto-run Stationary Security Service tasks. `<maa_uri>` is the task URI.
- `maa roguelike <theme>`: Auto-run Integrated Strategy. `<theme>` is the theme, with options including `Phantom`, `Mizuki`, `Sami`, `Sarkaz`, and `JieGarden`.
- `maa reclamation <theme>`: Auto-run Reclamation Algorithm. `<theme>` is the theme, currently only `Tales` is available.

These tasks accept various parameters. You can view the specific parameters with `maa <task> --help`.

Use `maa copilot 'prts://s12345' --raid auto` to run each task in a set at its declared normal and/or raid difficulty. Tasks without a difficulty default to normal. Sets use multi-task mode and must start from the map for their shared area. The default remains `--raid normal`.

For example, if you want to open the game, use 3 sanity potions to farm BB-7, and then close the game, you can run:

```bash
maa startup Official && maa fight BB-7 -m 3 && maa closedown
```

### Custom Tasks

Due to MAA's support for numerous tasks, maa-cli cannot provide predefined options for everything. Additionally, you may need to run multiple tasks as in the example above. To address this, maa-cli offers custom task functionality. Custom tasks can combine different tasks, providing finer control over parameters and execution order. They also support conditional execution based on specific criteria, automating your daily routines. Custom tasks are defined via configuration files—see the [Custom Task Documentation][custom-task] for details on location and format. After creating a configuration file, run your custom task with `maa run <task>`, where `<task>` is the filename without extension.

### Migrate WPF GUI Tasks

> **Experimental** — Migration results may be inaccurate. Review the generated configuration before running it, even if no issues were reported.

```bash
maa migrate wpf gui.json
maa migrate wpf gui.json daily.yaml --profile-name Default
```

By default, the command writes a sibling file with the same name and a `.toml` extension (e.g. `gui.toml`). If the output file already exists, migration fails and leaves it unchanged. Supply a different output path as the second argument. Use `--profile-name` to select a configuration by name.

Disabled tasks are kept with `enable = false`. Stage schedules assume the official Chinese server by default. Event dates come from the local activity data at migration time and do not update automatically. If that data is unreadable, affected stages use `Always`. Base schedule paths are copied verbatim, so check that they still resolve from the new location.

See the [MAA integration guide](https://maa.plus/docs/en-us/protocol/integration.html) for task parameters.

### Task Summary

Both predefined and custom tasks output summary information upon completion, including each subtask's runtime (start time, end time, duration). For certain tasks, result summaries include:

- `fight` task: Stage name, number of runs, sanity potions used, and drop statistics
- `infrast`: Operators assigned to each facility, including product types for factories and trading posts
- `recruit`: Tags, star ratings, and status for each recruitment, plus total recruitment count
- `roguelike`: Exploration count, investment count

If you don't want task summaries, disable them with the `--no-summary` parameter.

### Task Logging

maa-cli outputs logs with the following levels (low to high): `Error`, `Warn`, `Info`, `Debug`, and `Trace`. The default level is `Warn`. Set the log level via the `MAA_LOG` environment variable (e.g., `MAA_LOG=debug`) or use `-v` to increase and `-q` to decrease the level.

By default, logs go to standard error (stderr). The `--log-file` option can redirect logs to a file at `$(maa dir log)/YYYY/MM/DD/HH-MM-SS.log`, where `$(maa dir log)` is the log directory obtainable via `maa dir log`. You can also specify a custom log path with `--log-file=path/to/log`.

All logs normally include a timestamp and level prefix. The `MAA_LOG_PREFIX` environment variable controls this behavior: `Always` always includes prefixes, `Auto` includes prefixes in log files but not in stderr output, and `Never` omits prefixes even in log files.

### Structured Event Output

For programmatic callers (such as a web UI or scheduler wrapping maa-cli), the global `--emit-json` flag makes every MaaCore callback appear as one JSON object per line on stdout, with the shape `{"kind": "TaskChainStart", "time": "2026-08-07T02:15:51.123+08:00", "message": {…}}` — `kind` is the callback variant name, `time` is when the event was emitted, and `message` is the raw MaaCore payload. MaaCore payloads carry no time of their own, so maa-cli generates `time` at the moment it writes the event, from the same clock the human-readable log uses. It is formatted as RFC 3339 with millisecond precision and the local UTC offset, which parses unambiguously in any consumer. It records an approximate emission time rather than a strict ordering key: callbacks arriving within the same millisecond share a timestamp, and a wall-clock adjustment during a run can make successive timestamps tie or move backwards. The human-readable log still goes to stderr, and side effects such as the end-of-run summary, non-zero exit on task errors, and outbound report requests still fire. The flag is not intended for interactive use. One exception to the stdout split: the interactive `copilot` and `sss-copilot` presets print operator tables and confirmation prompts on stdout while building their task configuration, before any event is emitted, so their stdout is not pure JSONL. Those presets need a human at the keyboard regardless.

In addition to MaaCore callbacks, maa-cli emits a synthetic `TaskRegistered` event once per task before the run starts, in the same JSONL stream. Each event carries `{"id": …, "name": …, "task_type": …, "params": …}` — the task id MaaCore assigned at registration, the task's configured name (or its task type name when unnamed), the task type as it appears in MaaCore (e.g. `"Fight"`, `"Award"`), and the resolved parameter object. The `id` value matches the `taskid` field carried by MaaCore's own `TaskChainStart` and `TaskChainCompleted` callbacks, which lets a consumer tie a running task chain back to the parameters it was registered with. Consumers can use these events to preview the plan, for example to display which stage a `Fight` task will target, before any real MaaCore callback arrives.

### Other Subcommands

Besides the above commands, maa-cli provides additional subcommands:

- `maa list`: List all available tasks
- `maa dir <dir>`: Get a specific directory path, such as `maa dir config` for the configuration directory
- `maa version`: Get version information for `maa-cli` and `MaaCore`
- `maa convert <input> [output]`: Convert between `JSON`, `YAML`, or `TOML` format files
- `maa complete <shell>`: Generate auto-completion scripts
- `maa activity [client]`: Get current in-game activity information, with `[client]` defaulting to `Official`
- `maa cleanup`: Clean `maa-cli` and `MaaCore` caches
- `maa import <file> [-t <type>]`: Import a configuration file, with `-t` specifying the type (e.g., `cli`, `profile`, `infrast`)

For more command information, use `maa help`. For specific command details, use `maa help <command>`.

[config-core]: config.md#maacore-related-configurations
[custom-task]: config.md#custom-tasks
