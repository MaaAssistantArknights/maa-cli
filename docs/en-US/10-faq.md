# FAQ

## Can't connect to a device

Check that your device is connected and the game is running. Apart from `maa startup`, built-in tasks don't launch the emulator or game. If `maa startup` can't connect either, check that `type` under `[device]` in your profile matches [your device](04-devices.md).

Then check your connection method:

- **ADB**: Run `adb devices`. Your device should appear with the status `device`. If you're connecting over the network and the device isn't listed, run `adb connect <address>` first. If you set `address`, double-check the [emulator port][emulator-ports]. Each instance uses a different port.
- **PlayCover**: Enable MaaTools in PlayCover. Check that the port in `address` matches the one in the game window's title bar.

If the logs show `UnsupportedResolution`, use a 16:9 game window at 1280 × 720 or higher.

Still can't connect? Repeat the command with `-vv`, for example `maa startup -vv`, and check the [MaaCore logs](05-commands.md#maacore-logs).

## There is no profile `default`

If you don't specify a profile, maa-cli looks for one named `default`. First time using maa-cli? [Create a profile](02-quickstart.md#create-a-profile).

If you created a profile under another name, pass that name with `-p`. For example, to launch the game with `profiles/phone.toml`:

```bash
maa startup -p phone
```

## uses config v1, but config v2 is required

Built-in tasks like `maa fight` require a v2 profile. maa-cli treats files without a version number as v1.

- If you're using files from 0.7, [migrate to v2](09-migration.md#migrate-v1-files). Changing the version number alone won't work.
- If the file already uses v2 syntax, check for a missing version number. In TOML, put `version = 2` before the first table header.

## has no effect any more, please remove it

0.8 no longer reads built-in task parameters from `overlays/`. If maa-cli finds an old file for that task, it stops with an error rather than risk running without safeguards like your Sanity potion limit.

Move any parameters you need to the command line or a [custom task](06-tasks.md), then move the file named in the error out of the directory.

## the activities of the game are unknown

Your task uses `on_side_story` to check for open events, but there's no local event data yet. Normal runs download it automatically. A `--dry-run` preview doesn't.

Refresh the event data, then try the preview again:

```bash
maa hot-update
```

## No progress updates

Task progress normally appears in the terminal. Check how you started the task to find out where the output went:

| Setting | How to check progress |
| --- | --- |
| `-d` | The task is running in the background. Use `maa watch`. For multiple tasks, find the ID with `maa ps`, then run `maa watch <id>`. |
| `--log-file` | Open the specified log file. If you didn't name one, find the [log directory](05-commands.md#logs) with `maa dir log`. |
| `-q` or `MAA_LOG` set to `Warn` or `Error` | Progress messages are filtered out. Remove `-q` or unset `MAA_LOG` for the next run. |

## MaaCore or resource downloads fail

If the logs show that GitHub is unreachable, [configure a proxy or change the download source](08-update.md#slow-downloads), then retry the command.

## Use `~/.config/maa` on macOS

The default configuration directory on macOS is `~/Library/Application Support/com.loong.maa/config`. Move existing files from there to `~/.config/maa` first, then choose one of these methods.

**Change only the maa-cli configuration directory** by setting `MAA_CONFIG_DIR`:

```bash
export MAA_CONFIG_DIR="$HOME/.config/maa"
```

**Share `~/.config` across XDG-compatible applications** by setting `XDG_CONFIG_HOME`. maa-cli looks for a `maa` subdirectory there:

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

**Keep your environment variables unchanged** by linking the default directory to `~/.config/maa`. First run `maa dir config` to verify you're using the default path. If a directory already exists there, move it aside first so you don't create a link inside it by mistake.

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## Report a problem

- For screen recognition errors or tasks that get stuck after a game update, open an issue in the [MAA repository][maa-issues].
- For command, configuration, installation, or update issues, use the [maa-cli repository][issues].

Include the command you ran, what you expected, and what happened. Attach the output of `maa version`, the relevant profile and task files, and logs from a run with `-vv`. For issues involving in-game actions, include the [MaaCore logs](05-commands.md#maacore-logs) too.

**Remove account names, reporting IDs, and MirrorChyan CDKs from your configuration and logs before posting.**

[emulator-ports]: https://maa.plus/docs/en-us/manual/connection.html#emulator-documentation-and-reference-addresses
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
