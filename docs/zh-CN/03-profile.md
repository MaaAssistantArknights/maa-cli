# 配置

Profile 决定连接哪台设备、登录哪个账号，任务文件决定执行哪些任务。换一台设备执行同一份日常任务时，只需切换 profile。

## 配置目录

在终端运行 `maa dir config`，就能看到配置目录的完整路径。下文用 `$MAA_CONFIG_DIR` 表示这个目录。要让 maa-cli 从其他目录读取配置，请设置环境变量 `MAA_CONFIG_DIR`。

| 路径 | 内容 |
| --- | --- |
| `profiles/` | [Profile](#profile)：连接哪台设备、启动哪个客户端、登录哪个账号 |
| `tasks/` | [任务文件](06-tasks.md)：执行哪些任务、按什么顺序执行，每个文件对应一个自定义任务 |
| `cli.toml` | [更新设置](08-update.md#更新设置) |
| `infrast/`、`copilot/`、`ssscopilot/` 等 | 任务用到的文件，比如自定义基建计划和作业 |
| `resource/` | [自定义资源](#自定义资源) |

## Profile

运行 `maa init <设备类型>` 时，maa-cli 会在 `profiles/` 下创建一份名为 `default` 的配置文件。设备类型和对应的命令见[创建 profile](02-quickstart.md#创建-profile)。如果同名文件已经存在，`maa init` 会报错，原文件不会被覆盖。

### 在不同设备上执行同一份任务

假设平时用模拟器执行 `daily`，今天想改用安卓手机。保留原来的 `default`，用 `--name` 给手机另建一份 profile：

```bash
maa init Generic --name phone
```

[连接手机](04-devices.md#真机和其他安卓模拟器)后，用 `-p` 指定 profile 名称，也就是不带扩展名的文件名：

```bash
maa run daily -p phone
```

下次运行 `maa run daily` 时，不加 `-p` 就仍然使用 `default`。同一台设备上装了多个区服的客户端，也可以为每个区服各建一份 profile。

### 客户端

一份 profile 只需要 `version` 和 `[device]` 两项。默认启动官服；要启动其他客户端，用 `client_type` 指定区服。例如，下面这份配置在安卓设备上启动日服：

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "Generic"
```

在 TOML 中，`client_type` 和 `account` 都要写在第一个表头（如 `[device]`）之前。写在 `[device]` 下面就会变成设备设置的一部分。

区服还决定了能否切换账号、上报数据，以及 `timezone: Game` 时[游戏时间](06-tasks.md#时区)使用哪个时区。任务文件中的时间条件默认使用本机时间，与客户端无关。

| `client_type` | 客户端 | 时区 | 切换账号 | 上报 |
| --- | --- | --- | --- | --- |
| `Official` | 官服 | UTC+8 | 支持 | 支持 |
| `Bilibili` | B 服 | UTC+8 | 支持 | 支持 |
| `txwy` | 繁中服 | UTC+8 | 支持 | 不支持 |
| `YoStarEN` | 国际服 | UTC-7 | 不支持 | 支持 |
| `YoStarJP` | 日服 | UTC+9 | 不支持 | 支持 |
| `YoStarKR` | 韩服 | UTC+9 | 支持 | 支持 |

### 账号

默认沿用游戏当前登录的账号。要在启动时切换账号，先在这台设备上手动登录一次目标账号。maa-cli 只能从登录界面已有的账号中选择，不会代你输入密码。

`account` 不必写全，只要能唯一确定一个账号即可。例如，登录界面上只有一个手机号以 `1234` 结尾，就可以这样写：

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

即使账号名全是数字，也要加引号。如果多个账号名都包含 `1234`，请改用能区分它们的部分。

要在一次运行中依次登录几个账号，见[多个账号](06-tasks.md#多个账号)。

### 上报

默认不向第三方网站上报作战掉落和公开招募结果。[企鹅物流](https://penguin-stats.cn)和[一图流](https://ark.yituliu.cn)的上报开关相互独立。

下面的配置会向两个网站上报数据，其中企鹅物流使用指定的用户 ID，一图流采用匿名上报：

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

`id` 填写对应网站的用户 ID。要匿名上报，省略该网站的 `id` 即可。

### 其他设置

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

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `behavior.auto_reconnect` | `"once"` | 游戏掉线后是否[重新登录](#掉线后重新登录)并继续执行任务 |
| `behavior.deployment_with_pause` | `false` | 自动战斗、保全派驻和集成战略里，部署干员时是否暂停游戏 |
| `advanced.inference_engine` | 由 MaaCore 选择 | 文字识别使用的设备。`"cpu"` 表示使用 CPU，`"webgpu:0"` 表示通过 WebGPU 使用 0 号 GPU |
| `advanced.user_resource` | `false` | 是否加载[自定义资源](#自定义资源) |

在 Windows 上，也可以把 `inference_engine` 设为 `"0"`，通过 DirectML 使用 0 号 GPU。要选择其他 GPU，替换序号即可。

### 掉线后重新登录

只有当 maa-cli 在本次运行中启动了游戏，掉线后才会自动重新登录。单独运行 `maa fight` 等预定义任务时，这项设置不生效。自定义任务如果设置了 `start_game: false`，也不会自动重新登录。

用 `[behavior]` 下的 `auto_reconnect` 限制尝试次数：

| 取值 | 掉线后的处理方式 |
| --- | --- |
| `"once"`（默认） | 每个账号最多重新登录一次 |
| `"always"` | 每次掉线都重新登录 |
| `"never"` | 不重新登录 |

重新登录后，maa-cli 会继续执行中断的任务。理智作战、公开招募和集成战略只执行剩余次数。计算剩余次数时，掉线时正在进行的那场战斗也算一次。轮换基建、复刻活动连战等无法继续的任务则记为失败。

**理智药用量或投资次数可能超过设定的上限。** 如果恰好在确认使用理智药或确认投资时掉线，maa-cli 无法判断这次操作是否成功。

## 自定义资源

> [!WARNING]
> 除非你清楚这些文件会改变 MaaCore 的哪些行为，否则不要启用自定义资源。
>
> MaaCore 的资源不只是用来识别画面的图片。许多任务的执行流程也写在资源文件里，用的是 MaaCore 自己的领域专用语言（DSL）。替换这些文件可能改变 MaaCore 识别哪些画面、点击什么位置，以及接下来执行哪些操作。

自定义资源默认关闭。要替换某个资源文件，请将修改后的版本放在 `$MAA_CONFIG_DIR/resource` 下，不必改动 MaaCore 自带的文件。启用后，MaaCore 会优先使用你提供的同名文件。

- 只在本次运行中启用：在命令末尾加上 `--user-resource`。
- 每次使用某份 profile 时都启用：在这份 profile 的 `[advanced]` 下设置 `user_resource = true`。

使用[后台服务](07-background.md#后台服务)时，修改资源后要重启服务，改动才会立即生效：系统服务运行 `maa daemon restart`，手动启动的服务按 `Ctrl+C` 退出后重新运行 `maa daemon serve`。

## 文件格式

本指南用 TOML 写 profile，用 YAML 写任务文件。两者都可以改用 TOML、YAML 或 JSON，maa-cli 根据扩展名识别格式。完整写法见[带注释的配置示例][example-config]。

新建 profile 或任务文件时，请注明格式版本。TOML 写作 `version = 2`，YAML 写作 `version: 2`。没有版本号的文件会按 0.7 使用的 v1 格式处理，见[迁移 v1 配置](09-migration.md#迁移-v1-配置)。

同一目录下，文件名相同、扩展名不同的配置只会读取一份。查找顺序为 `.json`、`.yaml`、`.yml`、`.toml`。例如，同时存在 `daily.json` 和 `daily.yaml` 时，`maa run daily` 只读取 `daily.json`。用 `maa convert` 转换格式后，请把原文件移出该目录。

### 编辑器补全

支持 [JSON Schema](https://json-schema.org/) 的编辑器可以自动补全配置项，检查名称和取值。`maa init` 创建的 profile 已经包含 Schema 地址，可以直接补全。

其他 profile 在文件开头添加 `"$schema"` 字段：

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/stable/schemas/v2/profile.schema.json"
```

任务文件在 YAML 第一行用注释指定 Schema：

```yaml
# yaml-language-server: $schema=https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/stable/schemas/v2/task.schema.json
```

`cli.toml` 在顶层（第一个表头之前）添加 `"$schema"` 字段：

```toml
"$schema" = "https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/stable/schemas/cli.schema.json"
```

[example-config]: ../../examples
