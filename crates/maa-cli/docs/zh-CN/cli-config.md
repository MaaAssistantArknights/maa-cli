# CLI 配置

`$MAA_CONFIG_DIR/cli.toml` 指定如何安装和更新 MaaCore、资源和 maa-cli，其中 `$MAA_CONFIG_DIR` 是[配置目录](config.md)。所有字段都可以省略，没有这个文件时全部使用默认值。例如，使用测试版的 MaaCore，并在每次运行任务时更新资源：

```toml
[core]
channel = "Beta"

[resource]
auto_update = true
```

带有注释的完整例子可以参考[示例配置][example-config]。

## 下载较慢

访问 GitHub 较慢时，可以使用以下方法：

- **MaaCore 和 maa-cli 的安装包**：通过 `github_proxy` 设置 GitHub 代理，所有 GitHub Release 的下载地址都会加上这个前缀。

  ```toml
  github_proxy = "https://gh-proxy.org/"
  ```

- **资源**：使用 [Mirror酱](#mirror酱)，或者将 `url` 设置为镜像仓库。

  ```toml
  [resource.source]
  type = "git"
  url = "https://example.com/MaaResource.git"
  ```

- **maa-cli 的版本信息**：通过 `cli.api_url` 设置其他地址。

## MaaCore

`[core]` 用于 `maa install` 和 `maa update`：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可选值为 `"Stable"`、`"Beta"` 和 `"Alpha"`，其中 `"Alpha"` 只支持 Windows |
| `test_time` | `3` | 下载前测试各个镜像速度的时间，单位为秒。`0` 表示不测试 |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 查询最新版本的地址 |
| `components.library` | `true` | 是否安装 MaaCore 的动态库 |
| `components.resource` | `true` | 是否安装 MaaCore 自带的资源 |

`components` 用于自行管理其中一部分的情况。两者的版本不一致时可能无法正常工作，通常不需要修改。

## maa-cli

`[cli]` 用于 `maa self update`：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可选值为 `"Stable"`、`"Beta"` 和 `"Nightly"` |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 查询最新版本的地址 |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | 下载安装包的地址 |
| `components.binary` | `true` | 是否安装 maa-cli 的可执行文件 |

## 资源

MaaCore 自带基础资源。`[resource]` 指定如何从 MaaResource 获取游戏更新后的资源，用于 `maa hot-update`、`maa install` 和 `maa update`：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `auto_update` | `false` | 是否在每次运行任务时更新资源 |
| `warn_on_update_failure` | `false` | 更新失败时只显示警告，继续使用已安装的资源 |
| `source` | 通过 Git 更新 | 资源的来源，可以是 Git 或者 Mirror酱 |

### Git

```toml
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
ssh_key = "~/.ssh/id_ed25519"
```

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `backend` | `"git"` | `"git"` 使用系统中的 `git` 命令，没有安装时使用内置的 `"gix"` |
| `url` | GitHub 上的 MaaResource | 仓库的地址，支持 HTTPS 和 SSH |
| `branch` | 仓库的默认分支 | 使用的分支 |
| `ssh_key` | `ssh` 的默认密钥 | 使用 SSH 地址时的私钥 |

使用 SSH 地址时需要安装 `ssh`。私钥有密码时，`ssh` 会在终端中询问密码，无人值守时请使用 ssh-agent。

### Mirror酱

[Mirror酱](https://mirrorchyan.com/zh/projects?rid=MAA) 是第三方的下载服务，需要有效的 CDK：

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MIRRORCHYAN_CDK" }
check_interval = 600
```

`cdk` 有以下写法：

| 写法 | 含义 |
| --- | --- |
| `{ env = "MIRRORCHYAN_CDK" }` | 读取环境变量。定时运行时，需要在对应的环境中设置这个变量 |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | 使用命令的输出，例如从密码管理器中读取 |
| `"CDK"` | 直接写在配置文件中 |
| `true` | 每次在终端中输入，不能用于 `--batch` |

`check_interval` 是运行任务时检查更新的最短间隔，单位为秒，默认为 `600`，`0` 表示每次都检查。`maa hot-update` 总是立即检查。

更改来源、`url` 或者 `branch` 后，下次更新时生效。

## 活动信息

活动信息和少量紧急更新的资源会在每次运行任务时自动更新，与 `resource.auto_update` 无关。更新失败时只显示警告，继续使用已有的文件。`[hot_update]` 指定下载的方式：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | 下载的地址 |
| `check_interval` | `600` | 检查更新的最短间隔，单位为秒。`0` 表示每次都检查 |

[example-config]: ../../config_examples
