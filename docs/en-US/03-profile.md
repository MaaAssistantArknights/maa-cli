# Configuration

Your profile tells maa-cli which device to connect to and which account to use. Your task file tells it what to do. To run the same routine on a different device, just switch profiles.

## Configuration directory

Run `maa dir config` to print the full path to your configuration directory. This guide calls it `$MAA_CONFIG_DIR`. Set the `MAA_CONFIG_DIR` environment variable to read configuration from a different directory.

| Path | Contents |
| --- | --- |
| `profiles/` | [Profiles](#profile): device, game client, and account |
| `tasks/` | [Task files](06-tasks.md): what to run and in what order, one file per custom task |
| `cli.toml` | [Update settings](08-update.md#update-settings) |
| `infrast/`, `copilot/`, `ssscopilot/`, etc. | Files your tasks use, such as custom base schedules and battle plans |
| `resource/` | [Custom resources](#custom-resources) |

## Profile

Run `maa init <device-type>` to create a profile named `default` in `profiles/`. See [Create a profile](02-quickstart.md#create-a-profile) for the command for each device. If the file already exists, `maa init` reports an error instead of overwriting it.

### Run the same task on different devices

Suppose you normally run `daily` on an emulator but want to use your Android phone today. Keep `default` and use `--name` to create a separate profile for the phone:

```bash
maa init Generic --name phone
```

[Connect your phone](04-devices.md#android-devices-and-other-emulators), then pass the profile name (the filename without its extension) to `-p`:

```bash
maa run daily -p phone
```

The next time you run `maa run daily` without `-p`, it still uses `default`. If you have clients for several servers on one device, you can also create a profile for each server.

### Game clients

Only `version` and `[device]` are required. The default client is the official mainland China release. Set `client_type` to choose another server. This profile launches the Japanese client on Android:

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "Generic"
```

In TOML, put `client_type` and `account` before the first table header, such as `[device]`. Anything you put under `[device]` becomes a device setting.

Your server also determines whether you can switch accounts and report data, and which time zone [game time](06-tasks.md#time-zones) (`timezone: Game`) uses. Time conditions in task files use local time by default, regardless of the client.

| `client_type` | Client | Time zone | Account switching | Reporting |
| --- | --- | --- | --- | --- |
| `Official` | Mainland China (official) | UTC+8 | Yes | Yes |
| `Bilibili` | Bilibili | UTC+8 | Yes | Yes |
| `txwy` | Traditional Chinese | UTC+8 | Yes | No |
| `YoStarEN` | Global (English) | UTC-7 | No | Yes |
| `YoStarJP` | Japan | UTC+9 | No | Yes |
| `YoStarKR` | Korea | UTC+9 | Yes | Yes |

### Accounts

By default, maa-cli uses the current account. To switch accounts at startup, first log in to the other account manually on this device. maa-cli can only select accounts already listed on the login screen. It won't enter a password for you.

For `account`, you only need enough text to identify one account. For example, if only one phone number on the login screen ends in `1234`, use:

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

Keep the quotes even for numbers. If several account names contain `1234`, choose a substring unique to the account you want.

To use several accounts in one run, see [Multiple accounts](06-tasks.md#multiple-accounts).

### Reporting

By default, maa-cli doesn't send stage drops or recruitment results to third-party sites. You can enable reporting to [Penguin Statistics](https://penguin-stats.cn) and [Yituliu](https://ark.yituliu.cn) independently.

This profile reports to both sites, using a specific user ID for Penguin Statistics and reporting anonymously to Yituliu:

```toml
version = 2

[device]
type = "MuMuPro"

[report.penguin]
enable = true
id = "12345678"

[report.yituliu]
enable = true
```

Use your user ID from the corresponding site for `id`. Omit that site's `id` to report anonymously.

### Other settings

```toml
version = 2

[device]
type = "MuMuPro"

[behavior]
auto_reconnect = "once"
deployment_with_pause = false

[advanced]
inference_engine = "cpu"
user_resource = false
```

| Setting | Default | Description |
| --- | --- | --- |
| `behavior.auto_reconnect` | `"once"` | Whether to [log back in](#reconnecting-after-a-disconnect) and resume tasks after a disconnect |
| `behavior.deployment_with_pause` | `false` | Pause the game when deploying Operators in Copilot battles, Stationary Security Service, and Integrated Strategies |
| `advanced.inference_engine` | MaaCore chooses | Device for text recognition. `"cpu"` uses the CPU and `"webgpu:0"` uses GPU 0 through WebGPU. |
| `advanced.user_resource` | `false` | Load [custom resources](#custom-resources) |

On Windows, you can also set `inference_engine` to `"0"` to use GPU 0 through DirectML. Change the number to select another GPU.

### Reconnecting after a disconnect

maa-cli only logs back in automatically if it started the game during the current run. This setting has no effect on standalone commands like `maa fight` or custom tasks with `start_game: false`.

Set `auto_reconnect` under `[behavior]` to limit retries:

| Value | After a disconnect |
| --- | --- |
| `"once"` (default) | Log back in at most once per account. |
| `"always"` | Log back in after every disconnect. |
| `"never"` | Stay disconnected. |

After logging back in, maa-cli resumes the interrupted task. For Sanity-based battles, recruitment, and Integrated Strategies, it runs only the remaining attempts. A battle in progress at disconnect counts as an attempt. Tasks that can't resume, such as rotating base shifts and consecutive battles in rerun events, count as failed.

**MAA may use more Sanity potions or make more investments than your limit allows.** If you disconnect just as MAA confirms a potion or investment, maa-cli can't tell whether it went through.

## Custom resources

> [!WARNING]
> Don't enable custom resources unless you understand how the files will change MaaCore's behavior.
>
> MaaCore resources include more than images for screen recognition. Resource files also define many task sequences in MaaCore's own domain-specific language (DSL). Replacing them can change which screens MaaCore recognizes, where it taps, and what it does next.

Custom resources are off by default. To override a file, put your modified copy under `$MAA_CONFIG_DIR/resource`. Leave the original in place. When enabled, MaaCore prefers your file over the bundled file of the same name.

- For one run, append `--user-resource` to the command.
- For every run with a particular profile, set `user_resource = true` under `[advanced]` in that profile.

If you use the [background service](07-background.md#background-service), restart it after changing resources so that the changes apply immediately. For an installed service, run `maa daemon restart`. For one you started by hand, press `Ctrl+C` and run `maa daemon serve` again.

## File formats

This guide uses TOML for profiles and YAML for tasks. Both support TOML, YAML, and JSON. maa-cli detects the format by file extension. See the [annotated examples][example-config] for complete configurations.

Always specify the format version in new profiles and task files: `version = 2` in TOML or `version: 2` in YAML. Files without a version use the v1 format from 0.7. See [Migrate v1 files](09-migration.md#migrate-v1-files).

If files in the same directory differ only by extension, maa-cli reads just one, checking `.json`, `.yaml`, `.yml`, then `.toml`. For example, if both `daily.json` and `daily.yaml` exist, `maa run daily` reads only `daily.json`. After using `maa convert`, move the original out of the directory.

Task and profile names can contain dots. For example, the task name for `daily.alt.yaml` is `daily.alt`. To select a specific file, include its extension, as in `maa run daily.yaml`.

### Editor completion

Editors with [JSON Schema](https://json-schema.org/) support can suggest settings and validate names and values. Profiles created by `maa init` already include the schema URL and work with completion out of the box.

For other profiles, add `"$schema"` at the top of the file:

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/profile.schema.json"
```

In a YAML task file, set the schema in a first-line comment:

```yaml
# yaml-language-server: $schema=https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/task.schema.json
```

In `cli.toml`, add `"$schema"` at the top level (before the first table header):

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/cli.schema.json"
```

[example-config]: ../../examples
