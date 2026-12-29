# 配置

profile 指定运行环境，包括设备、游戏客户端和默认账号。[任务文件](06-tasks.md)列出要执行的任务及其参数。两份配置相互独立，因此同一份任务文件可以搭配不同的 profile 使用。

## 配置目录

`maa dir config` 显示当前配置目录。下文以 `$MAA_CONFIG_DIR` 表示该目录。设置环境变量 `MAA_CONFIG_DIR` 可以更改其位置。

| 相对路径 | 用途 |
| --- | --- |
| `profiles/` | 存放 [profile](#profile)，供预定义任务和自定义任务使用 |
| `tasks/` | 存放自定义任务文件 |
| `cli.toml` | 设置 [maa-cli、MaaCore 和资源的更新方式](08-update.md#更新设置) |
| `infrast/` | 存放自定义基建计划 |
| `copilot/`、`ssscopilot/` | 分别存放自动战斗和保全派驻作业 |
| `resource/` | 存放[自定义资源](#自定义资源) |

## Profile

profile 的名称取自文件名，不含扩展名。maa-cli 默认使用名为 `default` 的 profile，如 `profiles/default.toml`。`-p`（`--profile`）可为本次运行指定其他 profile。

`maa init <设备类型>` 根据[设备类型](04-devices.md#设备类型)生成 `default.toml`。可通过 `--name` 另取名称。若已存在同名配置，命令会报错，原文件保持不变。

### 在不同设备上执行同一份任务

以下命令为通过 ADB 连接的[安卓手机](04-devices.md#真机和其他安卓模拟器)创建 `phone`，并使用该 profile 执行已有的 `daily` 任务。原有的 `default` 和任务文件保持不变。

```bash
maa init Generic --name phone
maa run daily -p phone
```

同一台设备上安装了多个区服的客户端时，也可为每个客户端各建一份 profile，分别指定 `client_type`。

### 客户端

v2 profile 必须声明配置版本 `version = 2` 和设备 `[device]`。默认使用官服客户端。以下配置使用 Windows 版 MuMu 模拟器上的 B 服客户端。

```toml
version = 2
client_type = "Bilibili"

[device]
type = "MuMu"
```

`client_type` 和 `account` 都是顶层字段，在 TOML 中须写在第一个表头（如 `[device]`）之前。

客户端决定了可用的账号切换和数据上报功能。任务条件默认按本机时间判断，只有指定 `timezone: Game` 时才使用下表中的[游戏时区](06-tasks.md#时区)。

| `client_type` | 客户端 | 时区 | 切换账号 | 上报 |
| --- | --- | --- | --- | --- |
| `Official` | 官服 | UTC+8 | 支持 | 支持 |
| `Bilibili` | B 服 | UTC+8 | 支持 | 支持 |
| `txwy` | 繁中服 | UTC+8 | 支持 | 不支持 |
| `YoStarEN` | 国际服 | UTC-7 | 不支持 | 支持 |
| `YoStarJP` | 日服 | UTC+9 | 不支持 | 支持 |
| `YoStarKR` | 韩服 | UTC+9 | 支持 | 支持 |

### 账号

默认沿用游戏当前登录的账号。`account` 指定启动游戏时要切换到的账号。目标账号须已在该设备上手动登录过，且仍在登录界面的账号列表中。maa-cli 不会输入密码。

`account` 可以是账号名中能唯一识别该账号的一段文字。例如，官服登录界面上只有一个手机号包含 `1234` 时，只需填写这四位数字。即使全部为数字，也要加引号。

```toml
version = 2
account = "1234"

[device]
type = "MuMu"
```

同一次运行需要切换[多个账号](06-tasks.md#多个账号)时，在任务文件中设置 `sessions`。此时以各个会话指定的账号为准，profile 中的 `account` 不再生效。

### 上报

作战掉落和公开招募结果默认不上报。[企鹅物流](https://penguin-stats.cn)和[一图流](https://ark.yituliu.cn)分别由 `[report.penguin]` 和 `[report.yituliu]` 控制。每个站点单独设置 `enable`，可选的 `id` 为该站点的用户 ID。省略 `id` 时匿名上报。

以下配置向企鹅物流上报时使用指定的用户 ID，向一图流上报时保持匿名。

```toml
[report.penguin]
enable = true
id = "12345678"

[report.yituliu]
enable = true
```

### 其他设置

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `behavior.auto_reconnect` | `"once"` | 游戏掉线后[重新登录](#掉线后重新登录)的策略 |
| `behavior.deployment_with_pause` | `false` | 在自动战斗、保全派驻和集成战略中，部署干员时暂停游戏 |
| `advanced.inference_engine` | 由 MaaCore 选择 | 文字识别使用的计算设备 |
| `advanced.user_resource` | `false` | 加载[自定义资源](#自定义资源) |

例如，启用暂停部署并指定使用 CPU 进行文字识别时，在 profile 中添加以下设置。

```toml
[behavior]
deployment_with_pause = true

[advanced]
inference_engine = "cpu"
```

使用 GPU 时，`"webgpu:0"` 表示通过 WebGPU 使用 0 号 GPU。Windows 还支持 `"0"`，表示通过 DirectML 使用 0 号 GPU。其他 GPU 按序号选择。

### 掉线后重新登录

只有本次运行包含登录步骤时，maa-cli 才能在游戏掉线后重新登录。单独执行 `maa fight` 或运行设置了 `start_game: false` 的自定义任务时，不会自动重新登录。

`[behavior]` 中的 `auto_reconnect` 按账号限制重新登录次数。

| 取值 | 掉线后的处理方式 |
| --- | --- |
| `"once"`（默认） | 每个账号最多重新登录一次 |
| `"always"` | 每次掉线都重新登录 |
| `"never"` | 不重新登录 |

重新登录成功后，理智作战、公开招募和集成战略会扣除已完成的次数，继续执行剩余部分。掉线时正在进行的战斗按一次计算。轮换基建、复刻活动连战等无法继续的任务记为失败。

> [!WARNING]
> 确认使用理智药或确认投资时掉线，maa-cli 可能无法判断该次操作是否成功。继续执行后，理智药用量或投资次数可能超过设定的上限。

## 自定义资源

MaaCore 的资源文件包含识别游戏画面所需的图片和任务执行流程。自定义资源可覆盖同名文件，无需修改 MaaCore 的安装目录。

> [!WARNING]
> 资源文件可以改变 MaaCore 识别的画面、点击的位置和后续操作。仅在了解这些改动的影响时启用自定义资源。

自定义资源位于 `$MAA_CONFIG_DIR/resource/`，目录结构与 MaaCore 的 `resource/` 相同。默认不加载该目录。命令行选项 `--user-resource` 只对本次运行生效。要在每次运行时加载自定义资源，可在相应 profile 的 `[advanced]` 中设置 `user_resource = true`。

[后台服务](07-background.md#后台服务)复用连接时会继续使用已加载的资源。修改资源后，如需立即生效，请等任务结束再重启服务。系统服务可通过 `maa daemon restart` 重启，前台运行的服务可按 `Ctrl+C` 退出后重新执行 `maa daemon serve`。

## 文件格式

profile 和任务文件均支持 TOML、YAML 和 JSON，格式由扩展名决定。本指南和[配置示例][example-config]中的 profile 主要使用 TOML，任务文件主要使用 YAML。

v2 配置在文件顶层声明版本，TOML 写作 `version = 2`，YAML 写作 `version: 2`。未声明版本的文件按 v1 格式读取。一次运行中，profile 和任务文件的版本必须一致，详见[迁移 v1 配置](09-migration.md#迁移-v1-配置)。

同一目录下若有多份同名配置，maa-cli 按 `.json`、`.yaml`、`.yml`、`.toml` 的顺序查找，仅读取第一份。例如，`daily.json` 和 `daily.yaml` 同时存在时，`maa run daily` 读取 `daily.json`。通过 `maa convert` 转换格式后，请将原文件移出该目录。

任务名和 profile 名可以包含点，例如 `daily.alt.yaml` 的任务名是 `daily.alt`。要指定某个文件，可以写完整文件名，如 `maa run daily.yaml`。

### 编辑器补全

支持 [JSON Schema](https://json-schema.org/) 的编辑器可以补全配置项并检查名称和取值。`maa init` 生成的 profile 已包含 Schema 地址。

手动编写的 TOML profile 在第一个表头前声明 `"$schema"`。

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/profile.schema.json"
```

YAML 任务文件在第一行添加以下注释。

```yaml
# yaml-language-server: $schema=https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/v2/task.schema.json
```

`cli.toml` 使用独立的 Schema，同样在第一个表头前声明。

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/schemas/cli.schema.json"
```

[example-config]: ../../examples
