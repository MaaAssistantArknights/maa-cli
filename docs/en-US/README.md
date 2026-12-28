# maa-cli user guide

maa-cli is a command-line interface for [MAA](https://github.com/MaaAssistantArknights/MaaAssistantArknights/) on Linux, macOS, and Windows.

From the Arknights home screen, run `maa fight 1-7 --times 1` to clear 1-7 once with Auto Deploy. You can also put base rotations, farming, recruitment, and reward collection in a single task file. Run your routine with one command or schedule it for the same time every day.

## Getting started

1. [Install maa-cli and MaaCore](01-install.md). You give commands to maa-cli in a terminal. MaaCore reads the game screen and simulates taps.
2. [Connect your device and run your first task](02-quickstart.md). Start the game, farm 1-7, then put together a daily routine.

Coming from 0.7? Check the [upgrade guide](09-migration.md) first to see which commands and settings have changed.

You can also ask an AI agent to help with installation and setup. Send it this prompt:

```text
Read https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/docs/agent.md and help me set up maa-cli.
```

## Everyday use

| I want to… | Where to look |
| --- | --- |
| Farm stages, run battle plans, or check results | [Commands](05-commands.md) covers built-in tasks, common options, and log locations. |
| Pick stages by date or event, or run tasks on multiple accounts | [Custom tasks](06-tasks.md) shows how to define a sequence of tasks in a file and run it with `maa run`. |
| Run tasks on a schedule or keep them running after closing the terminal | [Schedules and background service](07-background.md) explains how to manage schedules, check progress, and cancel tasks. |

## Setup and maintenance

- [Configuration](03-profile.md): Find your files, choose a client and account, and set up data reporting.
- [Devices](04-devices.md): Connect a phone or emulator and configure emulator startup, screen capture, and touch controls.
- [Updates](08-update.md): Update maa-cli, MaaCore, and game resources separately, and choose release channels and download sources.
- [Upgrading from 0.7](09-migration.md): Migrate old settings and import tasks from the WPF GUI.
- [FAQ](10-faq.md): Troubleshoot connections, configuration, and downloads, or report a problem.
