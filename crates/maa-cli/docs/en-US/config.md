# Configuration

## Configuration Directory

The configuration files of maa-cli are located in a configuration directory. `maa dir config` prints its path, and the environment variable `MAA_CONFIG_DIR` changes it. Below, `$MAA_CONFIG_DIR` stands for the configuration directory, which mainly contains:

| Path | Content |
| --- | --- |
| `profiles/` | [Profiles](#profile) with the game client, the connection and the reports |
| `tasks/` | [Custom tasks](#custom-tasks) |
| `cli.toml` | [CLI related configurations](#cli-related-configurations), such as how to update MaaCore, the resources and maa-cli |
| `infrast/`, `copilot/`, `ssscopilot/`, ... | Files used by tasks, such as custom infrastructure plans and copilot files |
| `resource/` | Your own resources for MaaCore |

All configuration files can be in TOML, YAML or JSON format, which is determined by the extension. The examples below use TOML for profiles and YAML for task files. `maa convert` converts a file to another format.

Profiles and task files must contain `version = 2`. Files without `version` use the old format v1, see the [documentation of 0.7.9][v1-doc]. `maa run` still supports them, but 0.9 will not. See [Migrate Config v1](usage.md#migrate-config-v1) to convert them.

## Profile

A profile describes a device and the game client on it. Profiles are located in the `$MAA_CONFIG_DIR/profiles` directory. Select one by its name with `-p` or `--profile`, otherwise `default` is used. `maa init` creates a profile interactively.

A profile needs at least the version and the type of the connection:

```toml
version = 2

[connection]
type = "MuMuPro"
```

These are all fields, for a connection of the type `ADB`:

```toml
version = 2
client_type = "Official" # game client, "Official" by default
account = "1234"         # account to log in to, optional

[connection]
type = "ADB"               # type of the connection
address = "127.0.0.1:5555" # address of the device
adb_path = "adb"           # path of the adb executable
touch_mode = "MaaTouch"    # touch mode, "MaaTouch" by default
adb_lite = false           # whether to use ADB Lite, false by default
config = "General"         # connection config of MaaCore, rarely needed

[behavior]
auto_reconnect = "once"       # whether to log in again after the game went offline, "once" by default
deployment_with_pause = false # whether to pause the game while deploying operators, false by default

[advanced]
inference_engine = "cpu" # device for text recognition, the CPU by default
user_resource = false    # whether to load your own resources, false by default

[report.penguin] # report to Penguin Statistics
enable = true
id = "12345678"  # user ID, optional

[report.yituliu] # report to Yituliu
enable = true
id = "12345678"  # user ID, optional
```

### Client and Account

`client_type` determines the resources that MaaCore loads, the server to report for, and the game time of [conditions](#task-conditions):

| `client_type` | Client | Time zone of the server | Switching accounts | Reports |
| --- | --- | --- | --- | --- |
| `Official` | China, official | UTC+8 | Yes | Yes |
| `Bilibili` | China, Bilibili | UTC+8 | Yes | Yes |
| `txwy` | Traditional Chinese | UTC+8 | Yes | No |
| `YoStarEN` | Global | UTC-7 | No | Yes |
| `YoStarJP` | Japan | UTC+9 | No | Yes |
| `YoStarKR` | Korea | UTC+9 | Yes | Yes |

If `account` is set, starting the game also switches to this account. Otherwise, the game stays with its current account. `account` is a part of the login name, such as the last four digits of a phone number. It must match exactly one of the accounts that are logged in on the device, because MaaCore can only switch between those. An account is a string, so even digits need quotes.

### Connection

`connection.type` specifies the type of the connection:

| `type` | Device | Default of `address` |
| --- | --- | --- |
| `ADB` | Any device that is available through ADB | The only online device |
| `MuMuPro` | MuMu Player Pro on macOS | `127.0.0.1:16384` |
| `Androws` | Tencent Androws on Windows | `127.0.0.1:5555` |
| `Waydroid` | Waydroid on Linux | Detected at runtime, cannot be set |
| `PlayCover` | The iOS client in PlayCover on macOS | `127.0.0.1:1717` |

All of them except `PlayCover` use ADB and accept these fields:

- `address`: The address or the serial number of the device, such as `127.0.0.1:5555` or `emulator-5554`. See [emulator ports][emulator-ports] for the ports of common emulators. It can be omitted for `ADB` if exactly one device is online. The option `-a` or `--addr` of the command line takes precedence.
- `adb_path`: The path of the `adb` executable. `MuMuPro` and `Androws` use the one of the emulator by default, the others look for `adb` in the environment variable `PATH`.
- `touch_mode`: `MaaTouch`, `MiniTouch`, `ADB` or `MaaFwAdb`. See [touch modes][touch-modes] for the differences. `MaaFwAdb` uses the ADB controller of MaaFramework.
- `adb_lite`: Whether to use the ADB client of MaaCore instead of the `adb` executable.
- `config`: The connection config of MaaCore, which is a `configName` in `config.json` of its resources. `Waydroid` and `Androws` have their own default. For the others, it is `CompatPOSIXShell` on Linux, `CompatMac` on macOS and `General` on Windows.

#### Waydroid

maa-cli can start and stop the session of Waydroid, depending on `lifecycle`:

```toml
[connection]
type = "Waydroid"
lifecycle = "auto"
```

| `lifecycle` | If Waydroid is not running | If the task file contains `close_game: true` |
| --- | --- | --- |
| `auto` (default) | Start it | Stop Waydroid if this run has started it, otherwise only close the game |
| `managed` | Start it | Stop Waydroid |
| `keep` | Start it | Only close the game |
| `manual` | Fail | Only close the game |

If `close_game` is `false`, both the game and Waydroid keep running. Except for `maa startup`, [predefined tasks](usage.md#predefined-tasks) do not start Waydroid. See the [documentation about Waydroid][waydroid-doc] for its installation and setup.

#### PlayCover

```toml
[connection]
type = "PlayCover"
address = "127.0.0.1:1717" # address of MaaTools, shown in the title bar of the game
screencap_mode = "Default" # how to take screenshots, "Default" by default
```

Custom tasks open the game if it is not running. `screencap_mode` can be `Default`, `BGR` or `SCK`, which uses ScreenCaptureKit of macOS. See the [documentation about PlayCover][playcover-doc] for its installation and setup.

### Other Options

- `behavior.auto_reconnect`: Whether to log in again and continue the tasks after the game lost its connection to the server. It can be `never`, `once` for each account, or `always`. This requires that the run has logged in to the game, either because `start_game` is `true` or by a `StartUp` task. The option `--no-auto-reconnect` of the command line has the same effect as `never`.
- `behavior.deployment_with_pause`: Whether to pause the game while deploying operators in copilot tasks, Stationary Security Service and Integrated Strategies.
- `advanced.inference_engine`: `cpu`, or a GPU such as `webgpu:0`, where the number is the index of the GPU. On Windows, the index alone, such as `"0"`, uses DirectML.
- `advanced.user_resource`: Whether to load the resources in `$MAA_CONFIG_DIR/resource`, which override those of MaaCore with the same name. The option `--user-resource` of the command line enables it for one run.

### Reports

`report.penguin` and `report.yituliu` report the drops of fights and the results of recruitments to Penguin Statistics and Yituliu. Nothing is reported unless `enable` is `true`. Reports are anonymous without an `id`.

## Custom Tasks

A custom task is a file in the `$MAA_CONFIG_DIR/tasks` directory. Execute it with `maa run <task>`, where `<task>` is the file name without the extension.

### Basic Structure

```yaml
version: 2
start_game: true  # whether to start the game and log in before the tasks, true by default
close_game: false # whether to close the game after all tasks, false by default

tasks:
  - type: Fight      # type of the task
    name: Farm 1-7   # name of the task, optional, its type by default
    params:          # parameters of the task
      stage: "1-7"
      medicine: 1
  - type: Mall
    params:
      shopping: true
      buy_first: [Recruitment Permit, LMD] # names shown in the game
  - type: Award
```

The `tasks` are executed one after another. See the [MAA integration documentation][task-types] for their types and parameters. In addition:

- The profile determines the client, the account and the reports. Therefore, `client_type`, `account_name`, `server`, `report_to_penguin`, `penguin_id`, `report_to_yituliu` and `yituliu_id` cannot be used as parameters.
- A parameter with a value of the wrong type is an error. An unknown parameter only causes a warning and is still passed to MaaCore.
- Tasks whose parameter `enable` is `false` are skipped without asking for their inputs.
- A relative path in the parameter `filename` starts from the subdirectory of `$MAA_CONFIG_DIR` whose name is the type of the task in lower case. For example, custom infrastructure plans are relative to `$MAA_CONFIG_DIR/infrast`, and copilot files of Stationary Security Service are relative to `$MAA_CONFIG_DIR/ssscopilot`. MaaCore reads these files, so they must be in JSON format.

### Start and Close the Game

If `start_game` is `true`, the game is started before the first task and switches to the account of the profile. If `close_game` is `true`, the game is closed after all tasks. The game is not started if all tasks are skipped.

To start or close the game at another time, set the option to `false` and add a `StartUp` or `CloseDown` task to `tasks`. If `start_game` is `false` and there is no `StartUp` task, the other tasks use the game as it is and do not switch the account.

### Task Conditions

The field `if` of a task is the condition for executing it. For example, this task is only executed from 16:00 to 24:00 every day:

```yaml
version: 2
tasks:
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }
```

These conditions are supported:

| Condition | Example |
| --- | --- |
| Some days of the week | `weekdays: [Mon, Wed, Fri]` |
| A day of a custom cycle | `{ divisor: 3, remainder: 1 }` |
| A time range of every day | `{ time_from: "16:00", time_until: "23:00" }` |
| A date range | `{ date_from: "2026-12-24T16:00", date_until: "2027-01-07T04:00" }` |
| Whether a side story is open | `on_side_story: true` |
| All conditions are met | `all: [{ weekdays: [Mon] }, { on_side_story: false }]` |
| Any condition is met | `any: [{ weekdays: [Mon] }, { on_side_story: true }]` |
| A condition is not met | `not: { weekdays: [Sat, Sun] }` |

- A condition can only be one of them. Use `all` or `any` to combine several.
- Ranges include their start and exclude their end, and one of the two can be omitted. A time range starts at 00:00 and ends at 24:00 by default. It crosses midnight if `time_from` is later than `time_until`.
- `divisor` is the length of the cycle in days. `remainder` is the remainder of dividing the number of the day by `divisor`, 0 by default. The number of 0001-01-01 is 1. `maa remainder <divisor> --timezone=<timezone>` prints the remainder of the current day. For the game time, `<timezone>` is 4 for `Official`, `Bilibili` and `txwy`, 5 for `YoStarJP` and `YoStarKR`, and -11 for `YoStarEN`.
- `on_side_story` uses the activities that are downloaded by the hot update. `maa activity` prints the current ones. If the activities are missing, the run fails until you execute `maa hot-update`.

**Time zone**: By default, conditions use the game time, which is the time of the server of the client, where each day starts at 04:00. For example, 03:00 on Tuesday still belongs to Monday. `timezone` specifies another time zone for conditions on dates and times. It is either `Local` or the hours ahead of UTC, such as `{ weekdays: [Tue], timezone: 8 }`. Each day then starts at 00:00.

All conditions are decided by the time at the start of the run, and do not change during the run.

### Change Parameters Under Conditions

Use `overrides` for different parameters under different conditions:

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      # Fight the current or the last stage while a side story is open
      - if: { on_side_story: true }
        params: { stage: "" }
      # Otherwise, fight CE-6 on Tuesday, Thursday and Saturday
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
```

By default, only the first override whose condition is met applies. Its parameters are merged into the parameters of the task. Objects such as `drops` are merged recursively, while any other value is replaced, including arrays. If no override applies, the task is executed with its own parameters. To skip a task, use its `if`.

If `override_strategy` is `merge` instead of `first`, all overrides whose condition is met apply in order, and later parameters replace earlier ones. This example uses the medicines that expire within one day on weekends, to fight CE-6 on Saturday and 1-7 on Sunday:

```yaml
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue, Thu, Sat] }
        params: { stage: CE-6 }
      # medicine limits the number, medicine_expire_days limits the days until they expire
      - if: { weekdays: [Sat, Sun] }
        params: { medicine: 1000, medicine_expire_days: 1 }
```

maa-cli does not read the time ranges in custom infrastructure plans, so `plan_index` has to be selected by conditions. This example has six shifts every two days:

```yaml
version: 2
tasks:
  - type: Infrast
    name: Six shifts in two days
    params:
      mode: 10000
      facility: [Trade, Reception, Mfg, Control, Power, Office, Dorm]
      filename: normal.json # in `$MAA_CONFIG_DIR/infrast`
    overrides:
      # 04:00 - 12:00, 12:00 - 20:00 and 20:00 - 04:00 of the first day
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 0 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 1 }
      - if: { all: [{ divisor: 2, remainder: 0 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 2 }
      # The second day
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "04:00", time_until: "12:00" }] }
        params: { plan_index: 3 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "12:00", time_until: "20:00" }] }
        params: { plan_index: 4 }
      - if: { all: [{ divisor: 2, remainder: 1 }, { time_from: "20:00", time_until: "04:00" }] }
        params: { plan_index: 5 }
```

With the game time, each day starts at 04:00, so the whole shift from 20:00 to 04:00 belongs to the same day.

### User Input

To enter some parameters at runtime, such as the stage, write them in `inputs`:

```yaml
version: 2
tasks:
  - type: Fight
    params: { series: 0 }
    inputs:
      # Select a stage
      stage:
        id: stage                   # for answering in advance, optional
        description: stage to fight # optional, the name of the parameter by default
        options:                    # either values, or values with descriptions
          - "1-7"
          - { value: CE-6, description: LMD }
        default_index: 1            # number of the default option, starting from 1, optional
        allow_custom: true          # whether to allow other values, false by default
      # Enter an integer
      medicine:
        id: medicine
        type: int                   # bool, int, float or string
        default: 0                  # default value, optional
```

- The keys are the names of the parameters. A parameter cannot be in both `params` and `inputs`.
- `type` can be omitted if it follows from `default` or `options`. Arrays and objects cannot be entered.
- An empty input selects the default. Without a default, the question is asked again. With the option `--batch` or without a terminal, no question is asked and the default is used. This is an error if there is no default.
- Inputs with an `id` can be answered in advance, such as `maa run daily -S stage=1-7 -S medicine=3`. Such an answer has no effect if the task is skipped or an override fixes the parameter, and a warning is shown.

Overrides can also contain `inputs`, with only those fields that change. Parameters in `params` of an override are not asked for any more:

```yaml
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
    override_strategy: merge
    overrides:
      # No need to select a stage while a side story is open
      - if: { on_side_story: true }
        params: { stage: "" }
      # Use 5 medicines by default on Sunday
      - if: { weekdays: [Sun] }
        inputs: { medicine: { default: 5 } }
```

### Multiple Accounts

`sessions` lists the accounts that log in and execute tasks one after another:

```yaml
version: 2
close_game: true

tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { id: medicine, default: 0 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }

sessions:
  - account: "1234"
  # Answer inputs in advance by their id
  - account: "5678"
    set: { stage: CE-6, medicine: 3 }
  # Use other tasks
  - account: "9012"
    tasks:
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
```

- Accounts with their own `tasks` execute these, the others execute the `tasks` at the top level, which can be omitted if all accounts have their own.
- The option `-S` of the command line applies to all accounts and takes precedence over `set`. Inputs without an answer are asked for separately for each account.
- All accounts use the same profile, but not its `account`. Different clients, such as `Official` and `Bilibili`, need separate runs with different profiles.
- An account is not logged in to if all of its tasks are skipped. If the login fails, the tasks of the account are skipped and the next account continues.
- If `start_game` is `false`, the first task that each account executes must be `StartUp`.

## CLI Related Configurations

CLI-related configurations should be in `$MAA_CONFIG_DIR/cli.toml`. Current configurations include:

```toml
# MaaCore install and update configurations
[core]
channel = "Stable" # Update channel: "Alpha", "Beta", or "Stable" (default)
test_time = 0 # Time to test mirror speeds in seconds; 0 to skip, default is 3
# API URL to query latest MaaCore version; leave empty for default
api_url = "https://github.com/MaaAssistantArknights/MaaRelease/raw/main/MaaAssistantArknights/api/version/"

# Component installation config (not recommended to change)
[core.components]
library = true # Whether to install MaaCore library
resource = true # Whether to install MaaCore resources

# CLI update configurations
[cli]
channel = "Stable" # Update channel: "Nightly", "Beta", or "Stable" (default)
# API URL to query latest maa-cli version; leave empty for default
api_url = "https://github.com/MaaAssistantArknights/maa-cli/raw/version/"
# URL to download prebuilt binaries; leave empty for default
download_url = "https://github.com/MaaAssistantArknights/maa-cli/releases/download/"

[cli.components]
binary = true # Whether to install maa-cli binary

# Resource hot update configurations
[resource]
auto_update = true # Whether to auto-update resources before running tasks
warn_on_update_failure = true # Whether to warn instead of error on update failure

# Remote repository configuration
[resource.source]
type = "git" # Resource source: "git" or "mirrorchyan"; Git is used if omitted
backend = "git" # Git implementation: "git" (the installed `git` command, default) or "gix" (built-in)
branch = "main" # Branch of remote repository; its default branch if omitted
# Repository URL; leave empty for default
# GitHub repositories support both HTTPS and SSH; HTTPS recommended
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
# url = "git@github.com:MaaAssistantArknights/MaaResource.git"
# With SSH, `ssh` uses the default keys and the keys in ssh-agent; set the path to use another key
# ssh_key = "~/.ssh/id_ed25519"
# `ssh` asks for the passphrase of a protected key in the terminal; use ssh-agent for unattended runs

# To use MirrorChyan, replace the entire [resource.source] block with:
# [resource.source]
# type = "mirrorchyan"
# cdk = { env = "MIRRORCHYAN_CDK" }
# check_interval = 600 # Automatic check interval in seconds; default: 600; 0 checks every time
# Alternatively, read the CDK from a password manager:
# cdk = { cmd = ["pass", "show", "mirrorchyan/cdk"] }
```

**NOTE**:

- The `Alpha` channel for MaaCore is only available on Windows
- Hot update resources require the basic resources installed with MaaCore
- If `resource.source.backend` is `git` but the `git` command is not installed, maa-cli uses the built-in `gix` backend instead. `gix` replaces the previous `libgit2` backend, and `libgit2` in a configuration means `gix`
- With SSH, both backends need the `ssh` command. maa-cli cannot pass a configured `passphrase` to `ssh`; if your key is protected, use `ssh-agent` or enter the passphrase in the terminal
- Use `cdk = true` (MirrorChyan) for manual entry. maa-cli hides input on the controlling terminal and no longer reads the CDK from piped or redirected stdin. Prompts fail with `--batch` or without a controlling terminal. For automation, use `env` or `cmd`.
- Changes to the resource source, `url` or `branch` take effect with the next update
- Every update writes the resources to a new directory and does not affect running tasks. Later updates remove the old directories. Get the current directory with `maa dir hot-update`
- Resources installed by 0.7 or earlier are used until the next update. After that, you can delete `MaaResource` and `MirrorChyan` in the data directory (`maa dir data`)

- If the default GitHub API and download URLs are slow or unavailable, set `api_url` and `download_url` to use mirrors. For MaaResource updates, you can also configure a [MirrorChyan](https://mirrorchyan.com/zh/projects?rid=MAA) CDK to download through its high-speed CDN; see the configuration instructions below.

### Using MirrorChyan

Downloads require a valid MirrorChyan CDK. When switching sources, replace the entire `[resource.source]` block and keep only the selected source's options.

Set the environment variable in the terminal used to run maa-cli. For Bash or Zsh:

```bash
export MIRRORCHYAN_CDK="your MirrorChyan CDK"
maa hot-update
```

For PowerShell:

```powershell
$env:MIRRORCHYAN_CDK = "your MirrorChyan CDK"
maa hot-update
```

For scheduled tasks or services, set the variable in that process's environment too. To use a password manager, set `cdk` to read command output, for example `cdk = { cmd = ["pass", "show", "mirrorchyan/cdk"] }`. A literal string or `cdk = true` to prompt at runtime is also supported. Use an environment variable or command for unattended runs.

`check_interval` controls automatic resource update checks in seconds and defaults to `600`. Set it to `0` to check every time. Running `maa hot-update` checks immediately, regardless of this interval. Resource packages are downloaded only when an update is needed.

Activity metadata and JSON task patches still use `hot_update.api_url`, and task patches are overlaid on resources from the selected source. Update failures report an error. With `warn_on_update_failure = true`, maa-cli warns and continues with the installed resources.

To switch back to Git, replace the entire `[resource.source]` block with the Git configuration in the main code block, then run `maa hot-update`. After switching, the update replaces the resources from the other source.

### Migrating an existing configuration

The legacy `resource.backend` and `[resource.remote]` settings remain supported. To migrate, keep the shared options under `[resource]`, move `backend` and all repository and authentication options from `remote` into `[resource.source]`, and add `type = "git"`.

Before:

```toml
[resource]
auto_update = true
backend = "libgit2"

[resource.remote]
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
```

After:

```toml
[resource]
auto_update = true

[resource.source]
type = "git"
backend = "gix"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
```

Remove the old `resource.backend` and the entire `[resource.remote]` block, even if the block is empty. Mixing the two formats causes a configuration error. To switch directly to MirrorChyan, remove the old Git settings and use the MirrorChyan source block instead. Keep any existing `auto_update` and `warn_on_update_failure` options.

## Example Configuration Files

- [Example configurations][example-config]
- [Maintainer's configuration][wangl-cc-dotfiles]

## JSON Schema

JSON schemas for configuration files are in the [`schemas` directory][schema-dir]. Use them to validate your files, or for auto-completion in editors:

- Profile schema: [`v2/profile.schema.json`][profile-v2-schema]
- Task file schema: [`v2/task.schema.json`][task-v2-schema]
- CLI configuration schema: [`cli.schema.json`][cli-schema]
- Profiles and task files in the format v1: [`asst.schema.json`][asst-schema] and [`task.schema.json`][task-schema]

Editors find the schema of a file by its `$schema`, which is a path or a URL. It is a field in TOML and JSON files. In YAML files, use the comment `# yaml-language-server: $schema=<path or URL>`.

[v1-doc]: https://github.com/MaaAssistantArknights/maa-cli/blob/v0.7.9/crates/maa-cli/docs/en-US/config.md
[task-types]: https://maa.plus/docs/en-us/protocol/integration.html#list-of-task-types
[emulator-ports]: https://maa.plus/docs/en-us/manual/connection.html#emulator-documentation-and-reference-addresses
[touch-modes]: https://maa.plus/docs/en-us/manual/connection.html#touch-mode
[playcover-doc]: https://maa.plus/docs/en-us/manual/device/macos.html#✅-playcover-runs-most-fluently-as-it-s-native-🚀
[waydroid-doc]: https://maa.plus/docs/en-us/manual/device/linux.html#✅-waydroid
[example-config]: ../../config_examples
[wangl-cc-dotfiles]: https://github.com/wangl-cc/dotfiles/tree/main/home/dot_config/maa
[schema-dir]: ../../schemas/
[task-schema]: ../../schemas/task.schema.json
[asst-schema]: ../../schemas/asst.schema.json
[cli-schema]: ../../schemas/cli.schema.json
[profile-v2-schema]: ../../schemas/v2/profile.schema.json
[task-v2-schema]: ../../schemas/v2/task.schema.json
