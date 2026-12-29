# Set up maa-cli with the user

This page is for AI agents. Follow it when a user asks you to install or set up maa-cli.

maa-cli is the command line tool of MAA, an assistant for the game Arknights. When you are done, the user should be able to run their daily tasks with a single command.

## The user guide

Commands and settings are described in the user guide, not here. Read the page named in each step before you write any configuration, and do not rely on memory.

The guide is in `docs/<language>/` of the repository, where the language is `zh-CN`, `zh-TW`, `en-US`, `ja-JP` or `ko-KR`. Read the guide for the version being configured. For individual files, replace `<ref>` with the installed release tag, `nightly` for a nightly build, or the checked-out commit for a source build. For a new installation, use `stable` unless the user requests another version.

```text
https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/<ref>/docs/<language>/<page>
```

Talk to the user in their language, and read and link the pages in that language. If a page does not exist there, use the one in `zh-CN` and explain it to the user in their language.

## Rules

- Do not ask for what you can find out yourself. Otherwise, ask one question at a time, with the possible answers and the one you recommend.
- Before you install software, start or control the game, or add a schedule, say what you are going to do and wait for the user to agree.
- Do not overwrite or delete existing configuration. Show the user a change before you make it.
- Never ask for the password or a verification code of the game. The user logs in on the device.
- Sanity potions and Originite Prime belong to the user. Do not set parameters that spend them, such as `medicine` and `stone`, unless the user asks for it.
- When a command fails, find the cause with the error message and `10-faq.md` instead of repeating the command.

## 1. Look at the current state

Find out the following, and skip the steps that are already done:

- The operating system and the architecture, and on Linux also the version of glibc.
- Whether maa-cli and MaaCore are installed, with `maa version`. If maa-cli was installed with winget, the command is `maa-cli`.
- The configuration directory, with `maa dir config`, and whether there are files in its `profiles` and `tasks` directories.
- The installed emulators, and the devices that `adb devices` lists.

Existing profiles and task files without a `version` use the old format of maa-cli 0.7. Convert them as described in `09-migration.md` instead of creating new ones.

## 2. Install

Follow `01-install.md` for the user's preferred installation method. If the user has no preference, use the installer script on supported systems. Check for MaaCore separately with `maa version`. The Nix package includes MaaCore. With maa-cli from the AUR, the user can choose either the official MaaCore binaries via `maa install` or the AUR package `maa-assistant-arknights`.

The install script may change `PATH`, which only takes effect in a new terminal.

## 3. Create a profile

Ask the user for the following. Recommend a device based on what you have found.

1. The device that runs the game.
2. The game client, that is, the server on which they play.
3. Whether maa-cli has to switch to a certain account. Most users do not need this.

Choose the type of the device from the table in `02-quickstart.md` and run `maa init <type>`, which prints the path of the new file. Set `client_type` and `account` according to the answers and leave everything else at its default. Some devices need preparation, see `04-devices.md`.

## 4. Check the connection

Ask the user to confirm that the game is installed and that they have logged in once. When they agree, run:

```bash
maa startup
```

If the command succeeds, the device is set up correctly. It starts the game, which can take a few minutes, so do not interrupt it early.

## 5. Create the daily task

Ask the user which tasks they want to run every day, for example fighting stages, shifting the operators of the base, recruiting, shopping in the credit store and collecting rewards. To fight, also ask for the stage, and point out that auto deploy must be unlocked for it.

Create `daily.yaml` in the `tasks` directory of the configuration directory. The format is described in `06-tasks.md` and the parameters in the [MAA documentation][task-types]. Add only what the user has asked for, without conditions or other settings that merely show what is possible.

Then preview the task, which does not connect to the device:

```bash
maa run daily --batch --dry-run
```

Explain to the user what will run. When they agree, run `maa run daily --batch`. It can take more than ten minutes, so run it in the background or with a sufficient timeout.

## 6. Run it every day

After the task has succeeded, ask whether it should run automatically every day, and at what time. If so, add a schedule as described in `07-background.md`.

## 7. Report

Finally, tell the user:

- The command that runs the daily task
- The files that you have created or changed, and where they are
- The schedule that you have added, and how to remove it
- What is not finished, or what you could not check

[task-types]: https://maa.plus/docs/en-us/protocol/integration.html
