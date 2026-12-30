# Schedules and background service

- [Schedules](#schedules): Run custom tasks at set times each day. No background service required.
- [Background service](#background-service): Keep tasks running after you close the terminal that submitted them, or queue tasks for the same device.

## Schedules

Take `daily` from the [quick start](02-quickstart.md#custom-tasks). A scheduled run won't ask for a stage, so it defaults to 1-7. Preview the task with `--batch` to simulate unattended input and `--dry-run` to skip execution:

```bash
maa run daily --batch --dry-run
```

If the preview looks right, schedule `daily` for 04:30 and 16:30 every day in local time:

```bash
maa schedule add daily --at 04:30 --at 16:30
```

To run only on certain days, add [conditions](06-tasks.md#conditions) to the task file. Schedules and conditions both use local time by default, while conditions with `timezone: Game` use [game time](06-tasks.md#time-zones).

### Manage schedules

| Command | Action |
| --- | --- |
| `maa schedule list` | List schedule names, times, and commands. |
| `maa schedule add <task> --at <time>` | Add a schedule or replace one with the same name. |
| `maa schedule remove <name>` | Remove a schedule by name. |

The schedule name defaults to the task name. Only English letters, digits, `-`, and `_` are allowed. If the task name contains other characters, such as Chinese characters, specify a schedule name with `--name`.

To change the times, replace the schedule under the same name, listing all times and arguments again. On macOS, replacing or removing a schedule stops any task currently running under it.

### Pass arguments to a schedule

Arguments after `--` go to `maa run`. All times on one schedule share the same arguments. For example, run `daily` with the `main` profile every morning and evening:

```bash
maa schedule add daily --at 07:00 --at 17:00 -- -p main
```

To farm different stages in the morning and evening, create two schedules for the same task with `--name`. Use [`-S`](06-tasks.md#answer-prompts-in-advance) to set each stage:

```bash
maa schedule add daily --name morning --at 07:00 -- -S stage=1-7
maa schedule add daily --name evening --at 17:00 -- -S stage=2-5
```

Neither `morning` nor `evening` replaces the original `daily` schedule. To choose a stage based on the actual start time instead, use [`overrides`](06-tasks.md#conditional-overrides) in the task file.

### Missed runs

- Computer asleep: The task runs once when the computer wakes up.
- Computer off: Linux and Windows catch up at the next login. macOS skips the missed run.

## Background service

Start the service in one terminal:

```bash
maa daemon serve
```

Leave that terminal open. In a second terminal, submit `daily` and follow its progress:

```bash
maa run daily -d
maa watch
```

Once the service starts, it handles tasks from other terminals automatically. `-d` controls whether the submitting terminal waits for completion:

- With `-d`, the command returns as soon as the service accepts the task. Closing the submitting terminal won't stop it. Check the result with `maa watch` or `maa ps`.
- Without `-d`, the command waits for completion. Closing the submitting terminal cancels the task.

Pressing `Ctrl+C` in the terminal running `maa daemon serve` stops all tasks and exits the service. To avoid keeping a terminal open, [start the service at login](#start-at-login).

### Monitor and cancel tasks

| Command | Action |
| --- | --- |
| `maa ps` | List running, queued, and recently finished tasks and their IDs. |
| `maa watch [id]` | Show current progress and results, then follow the run until it finishes. |
| `maa cancel [id]...` | Cancel one or more tasks without closing the game. |

For example, `maa watch 3` shows completed tasks for each account and the current battle progress in run 3. If the game went offline, it also shows how many times each account logged back in successfully. After the run ends, use the same command to see the summary and any errors.

The service keeps the last 100 finished runs in memory. Restarting it clears this history.

Omit the ID if only one task is unfinished. Pressing `Ctrl+C` in `maa watch` stops monitoring without canceling the task.

### Queues and device connections

The service processes `maa run` requests for the same device in submission order. Different devices run independently. Built-in tasks, screenshots, and taps depend on a specific game screen, so they don't queue. They fail immediately if the device is busy.

After a successful task that leaves the game open, the service keeps the connection for five minutes by default so the next task can reuse it. Other MAA programs can't use the device during that time. When starting or installing the service, set `--idle-timeout` in seconds. Use `0` to release the connection immediately.

### Start at login

If you started `maa daemon serve` manually, stop it first. Then install the system service:

```bash
maa daemon install
```

The service starts immediately and again each time you log in.

| Command | Action |
| --- | --- |
| `maa daemon install` | Install and start the service. Accepts `--idle-timeout`. Running it again replaces the previous settings. |
| `maa daemon status` | Check whether the service is installed and running. |
| `maa daemon start` | Start the service. |
| `maa daemon stop` | Stop the service until the next login. |
| `maa daemon restart` | Restart the service. |
| `maa daemon uninstall` | Stop and remove the service. |

On Windows, stopping or restarting the service immediately terminates running tasks.

### After updating maa-cli

The first time you run maa-cli in a terminal after an update, it reminds you to restart the background service if it's still running another version. The update doesn't restart the service or interrupt running tasks.

The next time maa-cli connects, it warns you if the versions differ but the protocol is compatible, then continues using the service. If the protocol is incompatible, the command fails without running the task locally. Even if the connection succeeds, the old service may fail to start a task if it can't communicate with the new Worker.

Before updating, use `maa ps` to check that all running and queued tasks have finished. Restart the service after the update.

- System service: Run `maa daemon restart`.
- Manually started service: Press `Ctrl+C`, then run `maa daemon serve` again.

## Runtime environment

Scheduled tasks and system services don't pick up temporary changes to your current terminal's environment.

- Linux and macOS: maa-cli saves the variables below when you add a schedule or install the service. After changing them, add the schedule again under the same name or reinstall the service.
- Windows: The environment comes from your login session.

<details>
<summary>Variables saved on Linux and macOS</summary>

- `PATH` and proxy variables
- Variables starting with `MAA_`
- `XDG_*_HOME`
- `ANDROID_HOME` and `ANDROID_*_HOME`

</details>

For Waydroid, add schedules or install the service from a terminal in your graphical desktop session, not over SSH.

On Linux, schedules and services set up over SSH may stop when you log out. Run `loginctl enable-linger` to keep them running after logout.

## View logs

Scheduled tasks and the background service don't print logs to your terminal. On Linux, use `journalctl`. On macOS and Windows, run `maa dir log` and open the appropriate file there. This example uses a schedule named `daily`.

| Log | Linux | macOS and Windows |
| --- | --- | --- |
| Schedule | `journalctl --user -u maa-schedule-daily` | `schedule-daily.log` |
| Background service | `journalctl --user -u maa-daemon` | `daemon.log` |
