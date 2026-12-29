# Updates

If MAA doesn't recognize new stages or Operators after a game update, refresh resources with `maa hot-update` first. For new automation features, update MaaCore. The maa-cli command-line tool updates separately.

```bash
maa hot-update  # Update only resources and event data
maa update      # Update MaaCore and resources
maa self update # Update maa-cli itself
```

If you installed MaaCore or maa-cli through a package manager, use the same package manager for updates. You can still refresh resources with `maa hot-update`.

Updates won't interrupt active tasks. If a download fails, the installed version still works. To modify resources, use [custom resources](03-profile.md#custom-resources) instead of editing the installation directory.

If you use the background service, wait for all tasks to finish after updating maa-cli, then [restart the service manually](07-background.md#after-updating-maa-cli).

## Release channels

MaaCore and maa-cli both default to stable releases. A channel specified on the command line applies only to that update. For example, `maa self update beta` updates maa-cli from the Beta channel without changing MaaCore or `cli.toml`.

| Component | Available channels |
| --- | --- |
| MaaCore | `Stable`, `Beta`, `Alpha` (Windows only) |
| maa-cli | `Stable`, `Beta`, `Nightly` (daily builds) |

To change the default, set `channel` in your [update settings](#update-settings).

By default, `maa self update` only installs newer versions. To switch from a prerelease to an older stable version, add `--force`:

```bash
maa self update stable --force
```

## Update settings

Create `cli.toml` in your [configuration directory](03-profile.md#configuration-directory). Include only the settings you want to change. See the [annotated example][example-config] for the full configuration.

To update MaaResource automatically before running tasks, add the following setting:

```toml
[resource]
auto_update = true
```

`resource.auto_update` is off by default. Even when it's off, maa-cli checks for [event data](#event-data) and a few urgent resource fixes before running tasks.

## Slow downloads

By default, maa-cli and resources download from GitHub. MaaCore also has several mirrors. Before downloading, maa-cli tests their speeds and picks the fastest.

For slow MaaCore or maa-cli downloads, set `github_proxy` at the top of `cli.toml`, before any `[table]` headers. maa-cli prepends it to GitHub download URLs. Only use a proxy you trust: a proxy can tamper with downloaded files.

```toml
# github_proxy = "https://proxy.example.com/"
```

- Slow resource downloads: Change the [Git](#git) `url` to a mirror repository or switch to [MirrorChyan](#mirrorchyan).
- Can't retrieve the latest maa-cli version: Set `api_url` under `[cli]` to another version endpoint.

## MaaCore

`[core]` applies to `maa install` and `maa update`.

| Setting | Default | Description |
| --- | --- | --- |
| `channel` | `"Stable"` | `"Stable"`, `"Beta"`, or `"Alpha"` (Windows only) |
| `test_time` | `3` | Seconds to test each mirror. Set to `0` to skip testing. |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | Latest version endpoint |

maa-cli installs the MaaCore shared library and base resources from the same release. To update additional resources separately, run `maa hot-update`.

If maa-cli reports an incomplete MaaCore installation, run `maa update`. It reinstalls the library and base resources even if the version matches. If the current channel only offers an older version, use the original installation channel, for example `maa update beta`.

## maa-cli

`[cli]` applies to `maa self update`.

| Setting | Default | Description |
| --- | --- | --- |
| `channel` | `"Stable"` | `"Stable"`, `"Beta"`, or `"Nightly"` |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | Latest version endpoint |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | Package download URL |

## Resources

Each MaaCore release includes resources. After a game update, new resources appear in the [MaaResource][maa-resource] repository first. maa-cli prefers the newer, separately downloaded files, so you don't have to wait for another MaaCore release.

`[resource]` controls automatic updates before tasks. Source settings also apply to `maa hot-update`, `maa install`, and `maa update`.

| Setting | Default | Description |
| --- | --- | --- |
| `auto_update` | `false` | Automatically update resources before tasks |
| `warn_on_update_failure` | `false` | On failure, warn and continue with existing resources instead of stopping |
| `source` | Git | [Git](#git) or [MirrorChyan](#mirrorchyan) |

### Git

By default, maa-cli downloads resources using Git. To change the repository or branch, set `url` or `branch` under `[resource.source]`:

```toml
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
# branch = "main"
# ssh_key = "~/.ssh/id_ed25519"
```

| Setting | Default | Description |
| --- | --- | --- |
| `backend` | `"git"` | `"git"` uses the system `git` executable, falling back to the built-in `"gix"` if missing. |
| `url` | MaaResource on GitHub | HTTPS or SSH repository URL |
| `branch` | Repository default branch | Branch name |
| `ssh_key` | Default `ssh` key | Private key path for SSH URLs |

Install `ssh` before using an SSH URL. If your private key has a passphrase, `ssh` prompts for it in the terminal. Scheduled tasks can't answer prompts, so set up `ssh-agent` first.

### MirrorChyan

To download resources from the third-party service [MirrorChyan](https://mirrorchyan.com/zh/projects?rid=MAA) instead of GitHub, you need a valid CDK. Use an environment variable or password manager to avoid storing it in plain text:

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MAA_MIRRORCHYAN_CDK" }
check_interval = 600
```

| `cdk` syntax | Source |
| --- | --- |
| `{ env = "MAA_MIRRORCHYAN_CDK" }` | Environment variable. For [scheduled runs](07-background.md#runtime-environment), its name must start with `MAA_`. |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | Command output, such as a password manager lookup |
| `"CDK"` | Plain text in the configuration file |
| `true` | Prompt in the terminal each time. Not available with `--batch`. |

`check_interval` sets the minimum time between automatic resource checks in seconds (default `600`). Set it to `0` to check every time. A manual `maa hot-update` always checks MirrorChyan resources immediately.

## Event data

Event data lists open events and stages for conditions such as [`on_side_story`](06-tasks.md#conditions). Neither `--dry-run` nor `maa closedown` triggers an update. If the download fails, maa-cli warns you and keeps using the local file.

`[hot_update]` controls updates to event data and a small set of urgent resource fixes. Unlike the MirrorChyan interval, this interval also applies to manual `maa hot-update` runs.

| Setting | Default | Description |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | Download URL |
| `check_interval` | `600` | Minimum seconds between checks. Use `0` to check every time. |

[example-config]: ../../examples/cli.toml
[maa-resource]: https://github.com/MaaAssistantArknights/MaaResource
