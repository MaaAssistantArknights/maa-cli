# Quick start

Start Arknights with maa-cli, then try farming 1-7. Before you begin, [install maa-cli and MaaCore](01-install.md), install the game on your device, and log in manually once.

## Create a profile

A *profile* is a file that stores your device, game client, account, and related settings.

Run only the command for your device. It creates a profile named `default` and prints the file path. Keep that path handy in case you need to change the game client.

| Device | Command | Before connecting |
| --- | --- | --- |
| Windows · [MuMu](04-devices.md#mumu) | `maa init MuMu` | Enable local ADB debugging in emulator settings. |
| Windows · [LDPlayer](04-devices.md#ldplayer) | `maa init LDPlayer` | Enable local ADB debugging in emulator settings. |
| Windows · [Tencent App Store](04-devices.md#mumuplayer-pro-and-tencent-app-store) | `maa init Androws` | Start the emulator manually. |
| macOS · [MuMuPlayer Pro](04-devices.md#mumuplayer-pro-and-tencent-app-store) | `maa init MuMuPro` | Start the emulator manually. |
| macOS · [PlayCover](04-devices.md#playcover) | `maa init PlayCover` | Enable MaaTools in PlayCover. |
| Linux · [Waydroid](04-devices.md#waydroid) | `maa init Waydroid` | Install Waydroid, set the resolution, and install `adb` separately. |
| [Android Emulator or ModAVD](04-devices.md#android-emulator) | `maa init AVD` | Set `avd_name` in your profile or start the emulator manually. |
| [Android devices and other emulators](04-devices.md#android-devices-and-other-emulators) | `maa init Generic` | Install `adb`, enable ADB debugging, and connect your device or start the emulator. |

### Choose your game client

If you play on the official mainland China server, skip ahead to [Start the game](#start-the-game).

For the global server, open the profile you just created and set `client_type` as shown below. Keep it above `[device]`. If the line starts with `#`, remove it.

```toml
client_type = "YoStarEN"
```

See the [client table](03-profile.md#game-clients) for other servers. Lines starting with `#` are comments. Unspecified settings keep their defaults.

## Start the game

```bash
maa startup
```

maa-cli connects to your device, launches Arknights, and logs in. It can also [start the emulator](04-devices.md#starting-and-stopping-emulators) for MuMu and LDPlayer on Windows, Waydroid on Linux, and Android Emulator with `avd_name` set.

Once you see the home screen, wait for the command to finish and leave the game open. If the connection fails, see [Can't connect to a device](10-faq.md#cant-connect-to-a-device).

## Run a task

### Built-in tasks

Clear 1-7 once with Auto Deploy. If you haven't unlocked Auto Deploy for 1-7 yet, pick a stage where you have.

```bash
maa fight 1-7 --times 1
```

`--times 1` limits the run to one battle. Leave it out and MAA will repeat the stage until you run out of Sanity. See [Built-in tasks](05-commands.md#built-in-tasks) for more commands.

### Custom tasks

To claim mission rewards after farming, put both tasks in one file. First, find your configuration directory:

```bash
maa dir config
```

Create `tasks/daily.yaml` in that directory. Create the `tasks` subdirectory first if it doesn't exist.

```yaml
version: 2
tasks:
  - type: Fight
    params:
      times: 1
    inputs:
      stage: { id: stage, default: "1-7" }
  - type: Award
```

The filename without the extension is the task name. Preview `daily` first. When prompted for a stage, press Enter to accept `1-7` or type another stage name:

```bash
maa run daily --dry-run
```

The preview doesn't connect to your device or save your answers. Check the task order, then run it either way:

- `maa run daily`: Enter a stage when prompted or press Enter for the default.
- `maa run daily -S stage=1-7`: [Supply the stage up front](06-tasks.md#answer-prompts-in-advance) to skip the prompt.

Both commands start the game, log in, run one battle, claim mission rewards, and close the game.

## Next steps

- [Custom tasks](06-tasks.md): Choose stages by date or event, or log in to several accounts in sequence.
- [Schedules](07-background.md#schedules): Run `daily` automatically at a set time each day.
- [Updates](08-update.md): After a game update, download the resources MAA needs to recognize new stages and Operators.
