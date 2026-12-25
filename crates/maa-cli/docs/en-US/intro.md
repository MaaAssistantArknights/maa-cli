# Introduction

maa-cli is the command line interface of [MAA][maa-home]. It automates the daily tasks of Arknights with MaaCore. It needs no graphical interface, runs on Linux, macOS and Windows, and works in scripts and scheduled jobs.

## Features

- **Predefined tasks**: Execute a task with a single command, such as `maa fight 1-7` to farm a stage or `maa copilot prts://12345` to follow a copilot job.
- **Custom tasks**: Write your daily routine in a file and execute it with `maa run daily`. Choose the tasks by weekday, time and event, enter parameters such as the stage when it runs, and log in to several accounts one after another.
- **Many devices**: Use Android emulators and phones, PlayCover on macOS, or Waydroid on Linux. maa-cli can start the game, and log in again after the connection is lost.
- **Installation and updates**: Install and update MaaCore, its resources and maa-cli itself.

## Quick Look

```bash
maa install                # install MaaCore and its resources
maa init                   # choose the game client and the connection
maa startup                # start the game and log in
maa fight 1-7 --times 1    # fight 1-7 once
```

## Documentation

- [Installation](install.md): install maa-cli and MaaCore, and execute the first task
- [Usage](usage.md): execute tasks, read results and logs, and update
- [Configuration](config.md): the configuration directory and profiles with the client, the device and the reports
- [Custom tasks](tasks.md): task files with conditions, inputs and several accounts
- [CLI configuration](cli-config.md): update channels, download addresses and resource updates
- [Upgrade from 0.7](migration.md): incompatible changes, and how to migrate config v1 and the tasks of the WPF GUI
- [FAQ](faq.md)

[maa-home]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/
