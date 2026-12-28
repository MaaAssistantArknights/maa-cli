# 更新

如果游戏更新后 MAA 认不出新关卡或新干员，先用 `maa hot-update` 更新资源。要使用新的自动化功能，请更新 MaaCore。命令行工具 maa-cli 需要单独更新。

```bash
maa hot-update  # 只更新资源和活动信息
maa update      # 更新 MaaCore 和资源
maa self update # 更新 maa-cli 自身
```

通过包管理器安装的 MaaCore 或 maa-cli，请用原包管理器更新。资源仍可用 `maa hot-update` 更新。

更新不会中断正在执行的任务。下载失败时，已安装的版本仍可使用。如需修改资源，请使用[自定义资源](03-profile.md#自定义资源)，不要直接修改安装目录中的文件。

如果你使用后台服务，更新 maa-cli 后请等所有任务结束，再[手动重启服务](07-background.md#更新-maa-cli-之后)。

## 更新通道

MaaCore 和 maa-cli 默认使用稳定版。命令行指定的通道仅对本次更新生效：

```bash
maa update beta
maa self update nightly
```

| 组件 | 可选通道 |
| --- | --- |
| MaaCore | `Stable`、`Beta`、`Alpha`（仅 Windows） |
| maa-cli | `Stable`、`Beta`、`Nightly`（每日构建） |

要更改默认通道，在[更新设置](#更新设置)中指定 `channel`。

`maa self update` 默认只安装更高版本。从预发行版切回较低版本的稳定版时，需加 `--force`：

```bash
maa self update stable --force
```

## 更新设置

在[配置目录](03-profile.md#配置目录)中创建 `cli.toml`，只填写需要修改的选项。完整配置及注释见[示例配置][example-config]。

例如，默认使用 MaaCore 的 `Beta` 通道，并在执行任务前自动更新资源：

```toml
[core]
channel = "Beta"

[resource]
auto_update = true
```

`resource.auto_update` 默认关闭。即使关闭，maa-cli 仍会在执行任务前检查[活动信息](#活动信息)和少量紧急修复资源。

## 下载较慢

maa-cli 和资源默认从 GitHub 下载。MaaCore 还提供多个镜像，下载前会自动测速并选择最快的镜像。

下载 MaaCore 或 maa-cli 较慢时，可在 `cli.toml` 顶层（所有 `[表名]` 之前）设置 `github_proxy`。maa-cli 会在 GitHub 下载地址前加上该前缀。代理可能篡改下载文件，请只使用可信的代理。

```toml
github_proxy = "https://gh-proxy.org/"
```

- 资源下载较慢：将 [Git](#git) 的 `url` 改为镜像仓库地址，或改用 [Mirror酱](#mirror酱)。
- 无法获取 maa-cli 最新版本号：修改 `[cli]` 中的 `api_url`，指定其他版本查询地址。

## MaaCore

`[core]` 适用于 `maa install` 和 `maa update`。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可选 `"Stable"`、`"Beta"` 和 `"Alpha"`（仅 Windows） |
| `test_time` | `3` | 各镜像的测速时间（秒），`0` 表示不测速 |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 最新版本查询地址 |
| `components.library` | `true` | 是否安装 MaaCore 动态库 |
| `components.resource` | `true` | 是否安装 MaaCore 自带资源 |

仅在自行编译或管理动态库和资源时修改 `components`。动态库和资源版本不匹配可能导致任务无法运行。

## maa-cli

`[cli]` 适用于 `maa self update`。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `channel` | `"Stable"` | 更新通道，可选 `"Stable"`、`"Beta"` 和 `"Nightly"` |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 最新版本查询地址 |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | 安装包下载地址 |
| `components.binary` | `true` | 是否安装 maa-cli 可执行文件 |

## 资源

MaaCore 自带的资源随版本发布。游戏更新后，新资源会先发布到 [MaaResource][maa-resource] 仓库。maa-cli 优先使用单独下载的新资源，无需等待 MaaCore 发布新版本。

`[resource]` 控制任务前的自动更新。资源来源设置也适用于 `maa hot-update`、`maa install` 和 `maa update`。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `auto_update` | `false` | 是否在执行任务前自动更新资源 |
| `warn_on_update_failure` | `false` | 更新失败时是否仅发出警告并继续使用旧资源 |
| `source` | Git | 资源来源，可选 [Git](#git) 或 [Mirror酱](#mirror酱) |

### Git

默认通过 Git 下载资源。要更换仓库或分支，在 `[resource.source]` 中设置 `url` 或 `branch`：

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
| `backend` | `"git"` | `"git"` 调用系统 `git`，未安装时改用内置的 `"gix"` |
| `url` | GitHub 上的 MaaResource | 仓库地址，支持 HTTPS 和 SSH |
| `branch` | 仓库默认分支 | 分支名 |
| `ssh_key` | `ssh` 默认密钥 | 使用 SSH 地址时的私钥路径 |

使用 SSH 地址前须安装 `ssh`。如果私钥有密码，`ssh` 会在终端中提示输入。定时任务无法交互输入，须提前配置 `ssh-agent`。

### Mirror酱

使用第三方下载服务 [Mirror酱](https://mirrorchyan.com/zh/projects?rid=MAA) 代替 GitHub 下载资源时，需要有效的 CDK。建议通过环境变量或密码管理器提供 CDK，避免明文保存：

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MAA_MIRRORCHYAN_CDK" }
check_interval = 600
```

| `cdk` 写法 | 来源 |
| --- | --- |
| `{ env = "MAA_MIRRORCHYAN_CDK" }` | 环境变量；用于[定时运行](07-background.md#运行环境)时，变量名须以 `MAA_` 开头 |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | 命令输出，例如从密码管理器读取 |
| `"CDK"` | 配置文件中的明文 |
| `true` | 每次在终端中输入，不适用于 `--batch` |

`check_interval` 指定自动检查资源更新的最短间隔（秒），默认 `600`，设为 `0` 表示每次都检查。手动执行 `maa hot-update` 时始终立即检查 Mirror酱 资源。

## 活动信息

活动信息记录当前开放的活动和关卡，供 [`on_side_story`](06-tasks.md#条件) 条件判断。`--dry-run` 预览和 `maa closedown` 不触发更新。下载失败时，maa-cli 会发出警告并继续使用本地文件。

`[hot_update]` 控制活动信息和少量紧急修复资源的更新。与 Mirror酱 的设置不同，此处的检查间隔也适用于手动执行的 `maa hot-update`。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | 下载地址 |
| `check_interval` | `600` | 检查更新的最短间隔（秒），`0` 表示每次都检查 |

[example-config]: ../../examples/cli.toml
[maa-resource]: https://github.com/MaaAssistantArknights/MaaResource
