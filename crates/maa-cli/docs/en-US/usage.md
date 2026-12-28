# Usage

Before you execute tasks, [install MaaCore](install.md#install-maacore) and create a [profile](config.md#profile) with `maa init`.

## Predefined Tasks

| Command | Effect |
| --- | --- |
| `maa startup` | Start the game and log in, until the main screen is open |
| `maa closedown` | Close the game |
| `maa fight [stage]` | Farm a stage, such as `maa fight 1-7`. Without a stage, fight the current or the last one |
| `maa copilot <job>...` | Follow one or more [copilot jobs](#copilot-jobs) |
| `maa ssscopilot <job>` | Follow a job for Stationary Security Service |
| `maa paradoxcopilot <job>...` | Follow jobs for Paradox Simulation |
| `maa roguelike <theme>` | Integrated Strategies with the theme `Phantom`, `Mizuki`, `Sami`, `Sarkaz` or `JieGarden` |
| `maa reclamation <theme>` | Reclamation Algorithm with the theme `Tales` |

`maa <task> --help` prints the options of a task. For example, start the game, fight BB-7 with up to 3 sanity potions, and close the game:

```bash
maa startup && maa fight BB-7 -m 3 && maa closedown
```

The client, the account and the reports come from the profile. Only `maa startup` starts the game and switches the account. The other commands use the game as it is.

### Copilot Jobs

A job is either on [prts.plus](https://prts.plus) or a local file:

| Format | Meaning |
| --- | --- |
| `prts://12345` | The job with the number 12345 |
| `prts://s12345` | The set of jobs with the number 12345, not for `maa ssscopilot` |
| `./12345.json` | A local file |

The number of jobs decides where `maa copilot` begins and how it sets up the squad:

- **One job**: Begin on the squad screen with the "Start" button. By default, you set up the squad yourself, and the operators of the job are listed before it runs. With `--formation`, the current squad is cleared and set up automatically.
- **Several jobs or a set**: Begin on the map with the stages. It looks for each stage and sets up the squad automatically, so all stages have to be on the same map.

`--raid` decides about the challenge mode:

- `normal`: Only the normal mode, which is the default
- `raid`: Only the challenge mode
- `both`: Both modes, one after the other
- `auto`: The mode that each job declares, or the normal mode if it does not declare any

For `maa ssscopilot`, finish the initial preparation yourself and begin on the stage details with the "Begin Deployment" button.

## Custom Tasks

A custom task is a file with several tasks that are executed one after another. See [custom tasks](tasks.md) for how to write one. Execute it with `maa run` and the file name without the extension:

```bash
maa run daily              # execute daily.yaml in the directory `tasks`
maa run daily --dry-run    # only preview it
maa run daily -p mumu      # use the profile named mumu
maa run daily -S stage=1-7 # answer the input with the id stage in advance
```

### Preview

`--dry-run` lists the tasks of each account with their final parameters, or the reason for skipping them. It does not connect to the device. Use it to check a task file after changing it:

```text
Account 1234
- StartUp
- Fight: {"stage":"CE-6","client_type":"Official","server":"CN"}
  overrides[0] applies
- Mall: skipped, condition not met: time_from: "16:00:00"
Close the game
```

The preview shows the configured accounts and report IDs.

### Scheduled Runs

`maa schedule` asks the system to execute `maa run <task> --batch` every day at fixed local times. Adding a schedule does not start the task immediately.

| Command | Effect |
| --- | --- |
| `maa schedule add daily --at 04:30 --at 16:30` | Run `daily` at 04:30 and 16:30 |
| `maa schedule add daily --at 12:00 --name noon -- -p other` | Also run `daily` at 12:00 with the `other` profile under a separate schedule named `noon` |
| `maa schedule list` | Show schedule names, times and commands |
| `maa schedule remove noon` | Remove `noon` |

The schedule name defaults to the task name. Reusing a name replaces that schedule. Use `--name` if the task name contains anything other than ASCII letters, digits, `-` or `_`. Arguments after `--` go to `maa run`. Set conditions such as weekdays in the task file.

- After waking from sleep, the system runs a missed task once. Linux and Windows also catch up after the next login if the computer was off. macOS skips those runs.
- On macOS, replacing or removing a schedule stops its running command.
- On Linux, add schedules from a graphical session to use Waydroid. Schedules added outside a graphical session stop at logout by default. Run `loginctl enable-linger` to keep them active.
- Logs go to `schedule-<name>.log` in the directory shown by `maa dir log`. On Linux, use `journalctl --user -u maa-schedule-<name>`.

## Common Options

These options work with predefined tasks and `maa run`:

| Option | Effect |
| --- | --- |
| `-p <name>` | Use another profile in the directory `profiles`, `default` by default |
| `--dry-run` | Only preview the tasks |
| `--batch` | Use the defaults instead of asking for inputs |
| `--no-auto-reconnect` | Do not log in again after the connection is lost |
| `--no-summary` | Do not print the summary |
| `-d`, `--detach` | Run in the background, which requires the [background service](#background-service) |

## Stop a Run

`Ctrl+C` stops the current task and exits, while the game stays as it is. Press it again to exit immediately without waiting for the task to stop.

The command exits with a non-zero status if a task or the connection fails, or if you stop it. Therefore, you can combine commands with `&&`.

## Screenshots and Clicks

| Command | Effect |
| --- | --- |
| `maa screencap <file>` | Save a 1280 × 720 PNG. Use `-` for standard output |
| `maa click <x> <y>` | Click the pixel at `(x, y)` in the screenshot, e.g. `maa click 640 360` |

Both commands require a v2 profile (`-p <name>`, default `default`). They never start or stop the device or game. They fail if a run or another program is using the device. Reconnecting may repeat a click.

## Background Service

By default, every command loads MaaCore and connects to the device on its own, and disconnects at the end. While the daemon is running, it executes tasks for other commands:

- **Shared connection**: If the tasks succeed and the game is not closed, the device stays connected for 5 minutes, so the next command does not have to load MaaCore again. Other programs cannot use the device in the meantime. `--idle-timeout <seconds>` changes this time, and `0` disconnects immediately.
- **One after another**: Several `maa run` on the same device wait for each other, while different devices are independent. All other commands depend on what the game currently shows, so they fail if the device is in use.
- **View and cancel**: You can view and cancel runs from any terminal.

| Command | Effect |
| --- | --- |
| `maa daemon serve` | Run the daemon in the foreground. `Ctrl+C` stops all runs and exits |
| `maa ps` | List the active, waiting and most recent runs |
| `maa watch [ID]` | Show the progress of a run until it ends, and then its summary. `Ctrl+C` only ends this command, and the run goes on |
| `maa cancel [ID]...` | Cancel one or more runs without closing the game |

You can omit the ID for `maa watch` and `maa cancel` if there is only one active run.

By default, a command waits until the run ends, and closing the terminal cancels the run. With `-d`, the command exits as soon as the run is submitted, and the run continues in the background:

```bash
maa run daily -d
maa watch
```

The exit status of the command then only tells whether the run was submitted. Stopping the daemon also cancels the runs in the background.

The daemon only supports v2 profiles. After an update, the next task or device command automatically restarts the service if it is idle. Restart a daemon running in a terminal manually. Without the daemon, `maa run` also waits for other commands to finish, but the order is not guaranteed. If the protocol versions are incompatible, wait for active runs to finish before restarting the daemon.

### Start at Login

Install the daemon as a service to start it at login without keeping a terminal open.

| Command | Description |
| --- | --- |
| `maa daemon install` | Install the service and start it now. It also accepts `--idle-timeout`. Installing again replaces the previous settings |
| `maa daemon uninstall` | Stop the service and remove it |
| `maa daemon start` | Start the installed service. If a daemon is already running, do nothing |
| `maa daemon stop` | Stop the service until the next login or `maa daemon start` |
| `maa daemon restart` | Restart the service |
| `maa daemon status` | Show whether the service is installed and whether the daemon is running |

- If you started the daemon in a terminal, stop it there with `Ctrl+C` before stopping, restarting or uninstalling the service.
- On Linux (systemd) and macOS (launchd), the service uses `PATH`, the proxies and the variables of maa-cli and the Android SDK from when it was installed. Install it again after changing them. On Windows (Task Scheduler), it uses the environment variables from the system settings.
- On Linux, install the service from a graphical session to use Waydroid. A service installed outside a graphical session stops at logout by default. Run `loginctl enable-linger` to keep it running.
- On Windows, stopping or restarting the service ends the active runs immediately.
- The log is `daemon.log` in the directory shown by `maa dir log`. On Linux, use `journalctl --user -u maa-daemon` instead.

## Summary

At the end of a run, maa-cli prints when each task started and ended, and its result. The summary is grouped by account if there are several:

```text
Summary
----------------------------------------
[Fight] 22:55:25 - 23:00:23 (4m 58s) Completed
Fight AP-5 4 times, drops:
1. Purchase Certificate × 41, LMD × 720
2. Purchase Certificate × 42, LMD × 720
total drops: Purchase Certificate × 83, LMD × 1440
```

These tasks have detailed results:

- Fight: the stage, the number of runs, the potions used and the drops
- Infrastructure: the products of factories and trading posts, and the operators of each facility
- Recruitment: the tags and the rarity of each recruitment, and whether it was confirmed
- Integrated Strategies: the number of explorations and investments

## Logs

The default log level is `Info`, which shows task progress. `-q` shows only warnings and errors, `-v` adds debug details and `-vv` also shows raw messages from MaaCore. The environment variable `MAA_LOG` also sets the level, which is `Error`, `Warn`, `Info`, `Debug` or `Trace`.

With a v2 profile, the command and `maa watch` display the same kinds of task events. When switching accounts, maa-cli shows the name MaaCore reads from the game screen. Even at `Trace`, maa-cli omits raw MaaCore callbacks and report requests. `Trace` shows when subtasks start, finish or stop, along with unrecognized message or step names. `Malformed` marks a known message with missing or invalid data.

Logs go to the terminal by default. `--log-file` writes them to a file named after the current time in the log directory, and `--log-file=<path>` writes them to the given file. `maa dir log` prints the log directory.

Each line begins with the time and the level. Set the environment variable `MAA_LOG_PREFIX` to `Never` to remove them, or to `Auto` to keep them only in files.

### Logs of MaaCore

MaaCore has its own logs with the details of recognition and clicks. They help if a task does not do what you expect. The log of each device is in `devices/<device>/debug/asst.log`, next to the log directory. For example, on Linux:

```text
~/.local/state/maa/debug/                                  # maa dir log
~/.local/state/maa/devices/127.0.0.1_5555/debug/asst.log   # the device at 127.0.0.1:5555
~/.local/state/maa/devices/waydroid/debug/asst.log         # Waydroid
```

## Updates

```bash
maa update      # update MaaCore and its resources
maa hot-update  # only update the resources and the events
maa self update # update maa-cli itself
```

- Every run updates the events. It can update the resources as well, see [`resource.auto_update`](cli-config.md#resources).
- An update does not affect running tasks. If it fails, the installed version stays usable.
- Do not edit the installed files of MaaCore and the resources, because several versions share them. Use [custom resources](config.md#custom-resources) instead.
- If a package manager has installed maa-cli or MaaCore, update it with the package manager.
- `maa self update` only installs newer versions. To go back from a pre-release to the stable version, use `maa self update stable --force`.

## Other Commands

| Command | Effect |
| --- | --- |
| `maa list` | List all custom tasks |
| `maa activity [client]` | Show the current events and stages, of the official Chinese server by default |
| `maa remainder <cycle>` | Print the remainder of the current day in a [custom cycle](tasks.md#custom-cycles), in the game time by default |
| `maa dir <directory>` | Print the path of a directory, such as `maa dir config` for the configuration |
| `maa version` | Print the versions of maa-cli and MaaCore |
| `maa init` | Create a profile |
| `maa convert <input> [output]` | Convert a configuration file between TOML, YAML and JSON |
| `maa import <file or URL>` | Copy a file into the configuration directory. `-t` sets its type, a task file by default |
| `maa migrate` | [Migrate old configuration](migration.md) |
| `maa cleanup` | Delete caches, logs, debug files and unused files left by 0.7, except those of devices in use. It lists them first, and pressing Enter confirms the deletion |

`maa help <command>` prints the other options.
