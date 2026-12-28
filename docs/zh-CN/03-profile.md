# 配置

## 配置目录

所有配置文件都在同一个目录里，用 `maa dir config` 查看它的位置。如果想换一个目录，设置环境变量 `MAA_CONFIG_DIR`。文档中也用 `$MAA_CONFIG_DIR` 表示这个目录。

| 路径 | 内容 |
| --- | --- |
| `profiles/` | [Profile](#profile) |
| `tasks/` | [任务文件](06-tasks.md)，每个文件对应一个自定义任务 |
| `cli.toml` | [更新设置](08-update.md#更新设置) |
| `infrast/`、`copilot/`、`ssscopilot/` 等 | 任务使用的文件，例如自定义基建计划和作业 |
| `resource/` | [自定义资源](#自定义资源) |

## 文件格式

配置文件可以用 TOML、YAML 或 JSON 格式，maa-cli 会根据扩展名判断。文档中的 profile 用 TOML，任务文件用 YAML。

不要保留只有扩展名不同的两个文件，因为 maa-cli 只会读取其中一个，查找的顺序是 `.json`、`.yaml`、`.yml`、`.toml`。用 `maa convert` 转换格式后，记得移走原来的文件。

Profile 和任务文件都要写明格式的版本，现在是 `version = 2`。没有写版本的文件会当作 0.7 的 v1 格式，见[迁移 v1 配置](09-migration.md#迁移-v1-配置)。

完整的例子见[示例配置][example-config]，其中有详细的注释。

### 编辑器补全

maa-cli 提供了 [JSON Schema][schema-dir]，编辑器可以用它补全字段，并标出写错的地方。

| 文件 | JSON Schema |
| --- | --- |
| Profile | [`v2/profile.schema.json`][profile-schema] |
| 任务文件 | [`v2/task.schema.json`][task-schema] |
| `cli.toml` | [`cli.schema.json`][cli-schema] |

在 TOML 和 JSON 文件中，把 `$schema` 字段设为 JSON Schema 的路径或 URL。在 TOML 中要加上引号，写作 `"$schema"`。在 YAML 文件中，把它写在第一行的注释里：

```yaml
# yaml-language-server: $schema=<路径或 URL>
```

## Profile

Profile 保存在 `profiles` 目录中，文件名就是 profile 的名字。如果运行任务时没有指定，就使用 `default`。

用 `maa init <设备类型>` 创建 profile，可用的类型见[设备](04-devices.md)。如果已经有同名的 profile，命令会报错，不会覆盖原来的文件。

如果你有多台设备或者玩多个服，可以用 `--name` 再创建一个，运行任务时用 `-p` 选择：

```bash
maa init Generic --name other
maa run daily -p other
```

Profile 中只有 `version` 和 `[device]` 是必需的，其他都可以省略。注意，在 TOML 文件中，`client_type` 和 `account` 要写在 `[device]` 等表头之前。

## 客户端

`client_type` 指定游戏客户端，默认是官服。例如，使用日服：

```toml
version = 2
client_type = "YoStarJP"

[device]
type = "Generic"
```

不同客户端支持的功能不一样。任务文件中的[条件](06-tasks.md#时区)按表中的时区判断日期和时间。

| `client_type` | 客户端 | 时区 | 切换账号 | 上报 |
| --- | --- | --- | --- | --- |
| `Official` | 官服 | UTC+8 | 支持 | 支持 |
| `Bilibili` | B 服 | UTC+8 | 支持 | 支持 |
| `txwy` | 繁中服 | UTC+8 | 支持 | 不支持 |
| `YoStarEN` | 国际服 | UTC-7 | 不支持 | 支持 |
| `YoStarJP` | 日服 | UTC+9 | 不支持 | 支持 |
| `YoStarKR` | 韩服 | UTC+9 | 支持 | 支持 |

## 账号

`account` 指定启动游戏时登录哪个账号。如果不设置，就用游戏当前登录的账号。

```toml
version = 2
account = "1234"

[device]
type = "MuMuPro"
```

只要写登录界面上账号名的一部分，例如手机号的最后四位，但是不能同时匹配多个账号。即使全是数字，也要加上引号。

maa-cli 不会输入密码，所以只能切换到设备上已经登录过的账号。

如果想在一次运行中依次登录多个账号，见[多个账号](06-tasks.md#多个账号)。

## 上报

maa-cli 可以把作战的掉落和公开招募的结果上报到[企鹅物流](https://penguin-stats.cn)和[一图流](https://ark.yituliu.cn)。上报默认关闭，可以分别启用：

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

`id` 是你在对应网站上的用户 ID，省略就是匿名上报。

## 其他设置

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
| `behavior.auto_reconnect` | `"once"` | 游戏掉线后，是否[重新登录](#掉线后重新登录)并继续执行任务 |
| `behavior.deployment_with_pause` | `false` | 自动战斗、保全派驻和集成战略中，部署干员时是否暂停游戏 |
| `advanced.inference_engine` | 由 MaaCore 选择 | 用于文字识别的设备，可以是 `"cpu"` 或者 `"webgpu:0"` 等 GPU，其中的数字是 GPU 的序号 |
| `advanced.user_resource` | `false` | 是否加载[自定义资源](#自定义资源) |

在 Windows 上，`inference_engine` 也可以只写 GPU 的序号，例如 `"0"`，此时使用 DirectML。

### 掉线后重新登录

`behavior.auto_reconnect` 有三个可选值：`"never"` 从不重新登录，`"once"` 对每个账号最多重新登录一次，`"always"` 每次掉线都重新登录。

重新登录后，maa-cli 会继续执行被中断的任务。理智作战、公开招募和集成战略会扣除已经完成的次数。

只有游戏是由这次运行启动的，maa-cli 才会重新登录。所以 `maa fight` 等预定义任务，以及设置了 `start_game: false` 的自定义任务，掉线后不会重新登录。

<details>
<summary>掉线时的计数</summary>

- 掉线时正在进行的战斗计入完成的次数。
- 如果在确认使用理智药或者投资时掉线，无法判断操作是否成功，实际的用量可能超过设置的上限。
- 轮换基建和复刻活动连续作战等无法从中断处继续的任务，会记为失败。

</details>

## 自定义资源

MaaCore 根据资源文件识别画面、决定点击哪里。如果想修改这些行为，把改好的文件放在 `$MAA_CONFIG_DIR/resource` 中，它们会覆盖 MaaCore 自带的同名文件。

自定义资源默认不加载。要启用它，把 `advanced.user_resource` 设为 `true`，或者运行任务时加上 `--user-resource`。

[example-config]: ../../crates/maa-cli/config_examples
[schema-dir]: ../../crates/maa-cli/schemas/
[profile-schema]: ../../crates/maa-cli/schemas/v2/profile.schema.json
[task-schema]: ../../crates/maa-cli/schemas/v2/task.schema.json
[cli-schema]: ../../crates/maa-cli/schemas/cli.schema.json
