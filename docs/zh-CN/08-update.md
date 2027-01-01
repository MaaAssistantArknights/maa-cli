# 更新

游戏更新后，如果 MAA 无法识别新关卡或新干员，通常只需运行 `maa hot-update` 更新资源。新的自动化功能需要更新 MaaCore，新的命令和配置选项则需要更新 maa-cli。

| 命令 | 更新范围 |
| --- | --- |
| `maa hot-update` | MaaResource、活动数据和紧急修复文件 |
| `maa update` | MaaCore 及其配套资源，随后执行与 `maa hot-update` 相同的更新 |
| `maa self update` | maa-cli 命令行工具 |

用 `maa version` 可查看已安装的 maa-cli 和 MaaCore 版本。通过包管理器安装的组件请用原包管理器更新。无论采用哪种安装方式，都可以用 `maa hot-update` 单独更新资源和活动数据。

更新不会中断正在执行的任务。使用后台服务时，更新 maa-cli 后需等执行中和排队中的任务全部结束，再[手动重启后台服务](07-background.md#更新-maa-cli-之后)。

## 更新通道

MaaCore 和 maa-cli 各自选择更新通道，默认都使用稳定版。

| 组件 | 可选通道 | 配置项 |
| --- | --- | --- |
| MaaCore | `Stable`、`Beta`、`Alpha`（仅 Windows） | `core.channel` |
| maa-cli | `Stable`、`Beta`、`Nightly`（每日构建） | `cli.channel` |

在命令行指定通道只对本次操作生效。例如，`maa self update beta` 从 Beta 通道更新 maa-cli，不影响 MaaCore，也不会修改 `cli.toml`。

`maa self update` 默认只安装更高的版本。从预发行版回退到版本号较低的稳定版时，需指定 `--force`。

```bash
maa self update stable --force
```

## 更新设置

更新设置保存在[配置目录](03-profile.md#配置目录)下的 `cli.toml` 中，对所有 profile 生效。未指定的选项沿用默认值。例如，要在执行任务前自动更新 MaaResource，只需添加以下设置：

```toml
[resource]
auto_update = true
```

`[core]` 和 `[cli]` 分别控制两个程序的版本和下载来源。`[resource]` 控制 MaaResource 的更新，`[hot_update]` 控制活动数据和紧急修复文件的更新。二者的检查时机和失败处理方式不同。各项设置的完整写法见[示例配置][example-config]。

## MaaCore

`[core]` 适用于 `maa install` 和 `maa update`。安装包由版本清单指定。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `channel` | `"Stable"` | [更新通道](#更新通道) |
| `test_time` | `3` | 仅为兼容旧配置保留，不再测速 |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api/version/"` | 版本查询地址 |

安装或更新 MaaCore 时，maa-cli 会一起安装同一版本的动态库和基础资源。只需更新额外资源时，请运行 `maa hot-update`。

`maa update` 只将通过 `maa install` 安装的 MaaCore 更新到更高版本。如果安装文件损坏或丢失，请先停止所有使用 MaaCore 的任务，再运行 `maa install --force` 重新安装所选通道的版本。

安装包通过大小校验后，修复操作会删除旧安装。如果此后安装中断，请重新运行 `maa install`。

## maa-cli

`[cli]` 适用于 `maa self update`。版本查询和安装包下载使用不同的地址。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `channel` | `"Stable"` | [更新通道](#更新通道) |
| `api_url` | `"https://github.com/MaaAssistantArknights/maa-cli/raw/version/"` | 版本查询地址 |
| `download_url` | `"https://github.com/MaaAssistantArknights/maa-cli/releases/download/"` | 安装包下载地址 |

## 资源

游戏更新后，新关卡和干员的识别数据可以先发布到 [MaaResource][maa-resource]，无需等待下一个 MaaCore 版本。MaaCore 加载自带的基础资源后，再加载单独下载的资源。同名文件以后加载的为准。如需自行修改资源，请使用[自定义资源](03-profile.md#自定义资源)，避免更新时覆盖改动。

`maa hot-update`、`maa install` 和 `maa update` 都会更新 MaaResource。启用 `auto_update` 后，运行任务前也会检查 MaaResource。以上操作使用相同的 `[resource]` 设置。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `auto_update` | `false` | 执行任务前自动更新 MaaResource |
| `warn_on_update_failure` | `false` | 更新 MaaResource 失败时，改为发出警告并继续使用本地资源 |
| `source` | Git | 资源来源，可选 [Git](#git) 或 [Mirror酱](#mirror酱) |

默认情况下，更新 MaaResource 失败会使当前命令报错退出。若希望定时任务在网络异常时仍使用已安装的资源，可以同时开启 `auto_update` 和 `warn_on_update_failure`。

### Git

默认从 GitHub 上的 MaaResource 仓库下载资源。切换镜像仓库时，修改 `[resource.source]` 中的 `url` 即可。沿用旧版配置时，`[resource.source]` 不能与 `resource.backend` 或 `[resource.remote]` 混用。

```toml
[resource.source]
type = "git"
url = "https://github.com/MaaAssistantArknights/MaaResource.git"
```

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `backend` | `"gix"` | 默认使用内置的 `gix`。设为 `"git"` 时需要系统 Git 2.41 或更高版本，找不到 Git 时更新失败。 |
| `url` | GitHub 上的 MaaResource | 仓库地址，支持 HTTPS 和 SSH |
| `branch` | 仓库的默认分支 | 需要下载的分支 |
| `ssh_key` | `ssh` 默认密钥 | 通过 SSH 访问仓库时使用的私钥路径，例如 `"~/.ssh/id_ed25519"` |

通过 HTTPS 下载时，内置的 `gix` 后端会使用 Git 配置中的 `http.proxy`。将其设为空字符串可禁用代理。可用环境变量 `NO_PROXY` 指定直连的主机。

使用 SSH 地址时，系统中需安装 `ssh`。私钥有密码时，`ssh` 会在终端中提示输入。定时任务无法交互输入密码，需预先配置 `ssh-agent`。

### Mirror酱

[Mirror酱](https://mirrorchyan.com/zh/projects?rid=MAA) 提供打包的 MaaResource，使用时需要有效的 CDK。以下配置从环境变量中读取 CDK。

```toml
[resource.source]
type = "mirrorchyan"
cdk = { env = "MAA_MIRRORCHYAN_CDK" }
check_interval = 600
```

| `cdk` 写法 | 来源 |
| --- | --- |
| `{ env = "MAA_MIRRORCHYAN_CDK" }` | 环境变量。用于[定时任务](07-background.md#运行环境)时，Linux 和 macOS 上的变量名须以 `MAA_` 开头 |
| `{ cmd = ["pass", "show", "mirrorchyan/cdk"] }` | 命令输出，可用于从密码管理器读取 |
| `true` | 在终端中输入，不适用于 `--batch` |
| `"CDK"` | 保存在配置文件中的明文 |

建议通过环境变量或密码管理器提供 CDK。`check_interval` 仅限制任务前自动检查 Mirror酱 更新的频率，默认间隔为 600 秒，设为 `0` 时每次都检查。手动执行 `maa hot-update` 时不受此间隔限制。

## 活动信息

`[hot_update]` 控制两类文件的更新。活动数据（`StageActivityV2.json`）记录各区服的活动开放时间，供 `maa activity` 查询和 [`on_side_story` 条件](06-tasks.md#条件)判断。紧急修复文件（`tasks.json`）用于修正 MaaCore 的任务定义。

即使 `resource.auto_update` 关闭，maa-cli 仍会在执行任务前检查这些文件。`--dry-run` 和 `maa closedown` 不触发检查。自动下载失败时，maa-cli 会发出警告并继续使用本地文件。如果本地没有可用的活动信息，依赖活动条件的任务仍会[报错](10-faq.md#the-activities-of-the-game-are-unknown)。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `api_url` | `"https://api.maa.plus/MaaAssistantArknights/api"` | 活动数据和紧急修复文件的下载地址 |
| `check_interval` | `600` | 检查更新的最短间隔（秒）。设为 `0` 时每次都检查 |

此处的 `check_interval` 同样适用于手动执行的 `maa hot-update`。这些文件与 MaaResource 并发更新，互不回滚。手动更新这些文件失败时，命令会等 MaaResource 更新结束后报错退出。

## 下载较慢

不同组件使用不同的下载地址。可根据日志中下载较慢或无法访问的地址调整配置。

- MaaCore 或 maa-cli 的 GitHub Releases 安装包下载缓慢时，可在 `cli.toml` 顶层设置 `github_proxy`。该项必须写在所有表头之前。maa-cli 会在安装包地址前加上指定前缀。代理可能篡改下载文件，请只使用可信的代理。
- 无法查询版本时，修改相应组件的 `api_url`。更换安装包下载地址不会改变版本查询地址。
- MaaResource 下载缓慢时，可将 [Git 仓库地址](#git)换成镜像地址，或改用 [Mirror酱](#mirror酱)。

[example-config]: ../../examples/cli.toml
[maa-resource]: https://github.com/MaaAssistantArknights/MaaResource
