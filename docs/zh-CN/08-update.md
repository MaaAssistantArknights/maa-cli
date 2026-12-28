# 更新

可以更新的内容有三部分：

```bash
maa update      # 更新 MaaCore 和资源
maa hot-update  # 只更新资源和活动信息
maa self update # 更新 maa-cli 自身
```

- **MaaCore** 负责执行任务，新版本会修复问题、增加功能。
- **资源** 是识别画面用的数据。游戏更新后，要有新的资源才能识别新的关卡和干员。
- **maa-cli** 是命令行工具本身。

如果 maa-cli 或 MaaCore 是用包管理器安装的，也要用同一个包管理器更新。资源仍然可以用 `maa hot-update` 更新。

更新不会影响正在执行的任务。即使下载失败，也可以继续使用已经安装的版本。

不要直接修改安装目录中的文件。如果想修改资源，请使用[自定义资源](03-profile.md#自定义资源)。

## 更新通道

默认安装稳定版。如果想提前使用新功能，可以换一个更新通道：

| 组件 | 可选的通道 |
| --- | --- |
| MaaCore | `Stable`、`Beta`，以及只支持 Windows 的 `Alpha` |
| maa-cli | `Stable`、`Beta` 和每天构建的 `Nightly` |

在命令中写上通道，只对这一次更新有效：

```bash
maa update beta
maa self update nightly
```

如果想一直使用某个通道，把它写在[更新设置](#更新设置)中。

`maa self update` 只会安装更新的版本。所以，从预发行版换回稳定版时，要加上 `--force`：

```bash
maa self update stable --force
```

## 更新设置

更新设置写在[配置目录](03-profile.md#配置目录)的 `cli.toml` 中。这个文件要自己创建，只写你想改的设置就可以。例如，使用测试版的 MaaCore，并在运行任务之前自动更新资源：

```toml
[core]
channel = "Beta"

[resource]
auto_update = true
```

下文列出了所有设置，你也可以参考[带注释的例子][example-config]。

## 下载较慢

maa-cli 和资源默认从 GitHub 下载。MaaCore 还有其他镜像，下载之前会自动选择较快的一个。如果还是很慢，可以试试以下方法。

**MaaCore 和 maa-cli**：在 `cli.toml` 的开头设置 `github_proxy`，maa-cli 会把它加在 GitHub 的下载地址前面。代理有可能修改你下载的文件，所以请选择可信的代理。

```toml
github_proxy = "https://gh-proxy.org/"
```

**资源**：使用 [Mirror酱](#mirror酱)，或者把 [Git 设置](#git)中的 `url` 改为镜像仓库的地址。

**maa-cli 的版本信息**：如果无法获取最新的版本号，可以在 `[cli]` 的 `api_url` 中填写其他地址。

## MaaCore

`[core]` 用于 `maa install` 和 `maa update`：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可选值为 `"Stable"`、`"Beta"` 和 `"Alpha"`，其中 `"Alpha"` 只支持 Windows |
| `test_time` | `3` | 下载前测试各个镜像速度的时间，单位为秒。`0` 表示不测试 |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 查询最新版本的地址 |
| `components.library` | `true` | 是否安装 MaaCore 的动态库 |
| `components.resource` | `true` | 是否安装 MaaCore 自带的资源 |

一般不用修改 `components`，除非你要自己编译或管理动态库和资源。注意，两者的版本要匹配，否则可能无法正常运行。

## maa-cli

`[cli]` 用于 `maa self update`：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可选值为 `"Stable"`、`"Beta"` 和 `"Nightly"` |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 查询最新版本的地址 |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | 下载安装包的地址 |
| `components.binary` | `true` | 是否安装 maa-cli 的可执行文件 |

## 资源

MaaCore 自带一份资源，但是只有 MaaCore 发布新版本时才会更新。游戏更新后，新的资源会先发布到 [MaaResource][maa-resource] 仓库，maa-cli 会从这里下载并优先使用。

用 `[resource]` 可以修改下载这些资源的方式，对 `maa hot-update`、`maa install` 和 `maa update` 都有效：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `auto_update` | `false` | 是否在运行任务之前自动更新资源 |
| `warn_on_update_failure` | `false` | 更新失败时，是否只显示警告，并继续使用已经安装的资源 |
| `source` | 通过 Git 更新 | 资源的来源，可以是 [Git](#git) 或者 [Mirror酱](#mirror酱) |

### Git

默认用 Git 下载资源。以下设置一般不用修改：

```toml
[resource.source]
type = "git"
backend = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
branch = "main"
# ssh_key = "~/.ssh/id_ed25519"
```

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `backend` | `"git"` | `"git"` 使用系统中的 `git` 命令，没有安装时使用内置的 `"gix"` |
| `url` | GitHub 上的 MaaResource | 仓库的地址，支持 HTTPS 和 SSH |
| `branch` | 仓库的默认分支 | 使用的分支 |
| `ssh_key` | `ssh` 的默认密钥 | 使用 SSH 地址时的私钥 |

如果使用 SSH 地址，要先安装 `ssh`。私钥有密码时，`ssh` 会在终端中询问。定时运行时没有终端，所以要使用 ssh-agent。

### Mirror酱

[Mirror酱](https://mirrorchyan.com/zh/projects?rid=MAA) 是第三方的下载服务，可以代替 GitHub。你要先有一个有效的 CDK，然后在设置中填写：

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MAA_MIRRORCHYAN_CDK" }
check_interval = 600
```

CDK 相当于密码，最好不要直接写在配置文件中。`cdk` 有以下几种写法：

| 写法 | 含义 |
| --- | --- |
| `{ env = "MAA_MIRRORCHYAN_CDK" }` | 读取环境变量。用于[定时运行](07-background.md#运行环境)时，这个变量的名字需要以 `MAA_` 开头 |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | 使用命令的输出，例如从密码管理器中读取 |
| `"CDK"` | 直接写在配置文件中 |
| `true` | 每次在终端中输入，不能用于 `--batch` |

`check_interval` 是自动更新时隔多久检查一次，单位是秒，默认是 `600`，`0` 表示每次都检查。`maa hot-update` 不受它的限制，总是立即检查。

## 活动信息

活动信息记录了当前开放的活动和关卡，[`on_side_story`](06-tasks.md#条件) 条件会用到它。maa-cli 会在运行任务之前自动更新活动信息，以及少量紧急修复的资源，即使没有启用 `resource.auto_update`。

如果下载失败，maa-cli 会显示警告，然后用已有的文件继续运行。用 `--dry-run` 预览和运行 `maa closedown` 时不会更新。

用 `[hot_update]` 可以修改下载的方式：

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | 下载的地址 |
| `check_interval` | `600` | 检查更新的最短间隔，单位为秒。`maa hot-update` 也受此间隔限制。`0` 表示每次都检查 |

[example-config]: ../../crates/maa-cli/config_examples/cli.toml
[maa-resource]: https://github.com/MaaAssistantArknights/MaaResource
