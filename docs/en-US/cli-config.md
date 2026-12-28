# CLI Configuration

`$MAA_CONFIG_DIR/cli.toml` decides how to install and update MaaCore, its resources and maa-cli, where `$MAA_CONFIG_DIR` is the [configuration directory](config.md). All fields are optional, and without this file, everything uses its default. For example, use beta versions of MaaCore and update the resources with every run:

```toml
[core]
channel = "Beta"

[resource]
auto_update = true
```

See the [example configuration][example-config] for a complete file with comments.

## Slow Downloads

If GitHub is slow for you, there are these options:

- **Packages of MaaCore and maa-cli**: Set a GitHub proxy with `github_proxy`. It is put in front of all download addresses of GitHub releases.

  ```toml
  github_proxy = "https://gh-proxy.org/"
  ```

- **Resources**: Use [MirrorChyan](#mirrorchyan), or set `url` to a mirror of the repository.

  ```toml
  [resource.source]
  type = "git"
  url = "https://example.com/MaaResource.git"
  ```

- **Version information of maa-cli**: Set another address with `cli.api_url`.

## MaaCore

`[core]` is for `maa install` and `maa update`:

| Field | Default | Description |
| --- | --- | --- |
| `channel` | `"Stable"` | The update channel: `"Stable"`, `"Beta"` or `"Alpha"`, which is only available on Windows |
| `test_time` | `3` | The time in seconds for testing the speed of the mirrors before a download. `0` disables the test |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | The address of the version information |
| `components.library` | `true` | Whether to install the library of MaaCore |
| `components.resource` | `true` | Whether to install the resources that come with MaaCore |

`components` is for managing one of them yourself. MaaCore may not work if their versions differ, so you usually do not need to change it.

## maa-cli

`[cli]` is for `maa self update`:

| Field | Default | Description |
| --- | --- | --- |
| `channel` | `"Stable"` | The update channel: `"Stable"`, `"Beta"` or `"Nightly"` |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | The address of the version information |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | The address of the packages |
| `components.binary` | `true` | Whether to install the executable of maa-cli |

## Resources

MaaCore comes with basic resources. `[resource]` decides how to get the resources for newer versions of the game from MaaResource. It is for `maa hot-update`, `maa install` and `maa update`:

| Field | Default | Description |
| --- | --- | --- |
| `auto_update` | `false` | Whether to update the resources with every run |
| `warn_on_update_failure` | `false` | If an update fails, only show a warning and use the installed resources |
| `source` | Git | Where the resources come from, either Git or MirrorChyan |

### Git

```toml
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
ssh_key = "~/.ssh/id_ed25519"
```

| Field | Default | Description |
| --- | --- | --- |
| `backend` | `"git"` | `"git"` uses the installed `git`, or the built-in `"gix"` if there is none |
| `url` | MaaResource on GitHub | The address of the repository, with HTTPS or SSH |
| `branch` | The default branch of the repository | The branch to use |
| `ssh_key` | The default keys of `ssh` | The private key for an SSH address |

An SSH address needs an installed `ssh`. If the key is encrypted, `ssh` asks for the passphrase in the terminal. Use ssh-agent for unattended runs.

### MirrorChyan

[MirrorChyan](https://mirrorchyan.com/en/projects?rid=MAA) is a third-party download service, which needs a valid CDK:

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MIRRORCHYAN_CDK" }
check_interval = 600
```

`cdk` has these forms:

| Form | Meaning |
| --- | --- |
| `{ env = "MIRRORCHYAN_CDK" }` | Read the environment variable. Scheduled runs need it in their environment as well |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | Use the output of a command, such as a password manager |
| `"CDK"` | Write it directly into the file |
| `true` | Enter it in the terminal each time, not possible with `--batch` |

`check_interval` is the shortest time in seconds between two checks for updates by runs, `600` by default. `0` checks with every run. `maa hot-update` always checks.

A change of the source, `url` or `branch` takes effect with the next update.

## Events

Every run updates the events and a few urgent changes of resources, regardless of `resource.auto_update`. If this fails, the run only shows a warning and uses the existing files. `[hot_update]` decides how to download them:

| Field | Default | Description |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | The address to download from |
| `check_interval` | `600` | The shortest time in seconds between two checks for updates. `0` always checks |

[example-config]: ../../crates/maa-cli/config_examples
