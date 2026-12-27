# FAQ

## Cannot Connect to the Device

1. Check that the emulator and the game are running. Predefined tasks except `maa startup` do not start the game.
2. With ADB, `adb devices` has to list the device with the status `device`. If it is missing, run `adb connect <address>` first. The [port of the emulator][emulator-ports] may differ from `address` in the profile, and each instance of an emulator has its own port.
3. With PlayCover, check that MaaTools is enabled, and that the port in `address` is the one in the title bar of the game. If the game window is too large for the screen, PlayTools may not provide an image. Increase the resolution of macOS or lower the game resolution in PlayCover.
4. Use a resolution with an aspect ratio of 16:9 and at least 1280x720. `UnsupportedResolution` in the log means that the resolution is not supported.
5. Run the command again with `-vv`, or read the [logs of MaaCore](usage.md#logs-of-maacore).

## There is no profile `default`

You have not created a profile yet. Run `maa init`, and choose the game client and the device. If your profile has another name, select it with `-p <name>`.

## uses config v1, but config v2 is required

The profile uses the old format v1, but predefined tasks such as `maa fight` need v2. See how to [migrate config v1](migration.md#migrate-config-v1).

## has no effect any more, please remove it

0.8 does not read the files in `overlays/` any more. Predefined tasks fail if there is one for them, so that a limit in it, such as the number of potions, is not lost unnoticed. Move the parameters to the command line or to a [custom task](tasks.md), and delete the file.

## the activities of the game are unknown

The condition `on_side_story` needs to know the events. Download them with `maa hot-update`. Every run updates them automatically, but `--dry-run` does not.

## No Progress Is Shown

By default, only warnings and errors are printed. Add `-v` to print the progress, see [logs](usage.md#logs).

## A Task Failed

`Stuck at …` lists the steps MaaCore was waiting for. Check the screenshot taken at the time of the failure in the directory at the end of the summary. The [MaaCore log](usage.md#logs-of-maacore) `asst.log` shows what it recognized and where it clicked.

## Downloading MaaCore or the Resources Fails

See [slow downloads](cli-config.md#slow-downloads).

## Use `~/.config/maa` for the Configuration on macOS

On macOS, maa-cli uses `~/Library/Application Support/com.loong.maa/config` by default. If the environment variable `XDG_CONFIG_HOME` is set, it uses the directory `maa` in there:

```bash
export XDG_CONFIG_HOME="$HOME/.config"
```

A symbolic link works without the environment variable. If the default directory already exists, move it to `~/.config/maa` first:

```bash
mkdir -p "$HOME/.config/maa" "$(dirname "$(maa dir config)")"
ln -s "$HOME/.config/maa" "$(maa dir config)"
```

## Report a Problem

Open an issue on [GitHub][issues]. Include the output of `maa version`, your configuration files, the log of a run with `-vv`, and the [logs of MaaCore](usage.md#logs-of-maacore).

Remove personal information first. Configuration files may contain accounts, report IDs and the CDK of MirrorChyan. The logs of MaaCore contain accounts and report IDs as well.

Wrong recognition, or tasks that get stuck after an update of the game, are usually problems of MaaCore. Report them in the [repository of MAA][maa-issues].

[emulator-ports]: https://maa.plus/docs/en-us/manual/connection.html#emulator-documentation-and-reference-addresses
[issues]: https://github.com/MaaAssistantArknights/maa-cli/issues
[maa-issues]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/issues
