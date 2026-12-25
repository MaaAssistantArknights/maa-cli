# 使用

maa-cli 主要功能是通过调用 MaaCore，自动化完成明日方舟的游戏任务。此外，为了方便使用，maa-cli 还提供了管理 MaaCore 的功能。

::: tip

对于使用 Windows 包管理器 (winget) 安装 maa-cli 的用户，以下命令中的 `maa` 需要替换为 `maa-cli` 。

:::

## 管理 MaaCore

maa-cli 可以安装和更新 MaaCore 及资源，只需运行以下命令：

```bash
maa install # 安装 MaaCore 及资源
maa update # 更新 MaaCore 及资源
```

更新会将新版本安装到单独的目录，完成后再切换，因此不会影响正在运行的任务，更新失败时也可以继续使用已安装的版本。不再使用的旧版本会在之后的更新中自动删除。不同版本之间会共用没有变化的文件，请不要直接修改安装目录中的文件。

当前版本所在的目录可以通过 `maa dir library` 和 `maa dir resource` 获取，每次更新后都会变化。

## 更新 maa-cli 自身

maa-cli 可以更新自身，只需运行以下命令：

```bash
maa self update
```

**注意**：使用包管理器安装 maa-cli 的用户请使用包管理器更新 maa-cli，此命令在这些用户中无效。

默认只在所选 channel 的版本比当前版本新时才会更新。如果需要安装所选 channel 的版本，即使它比当前版本旧（例如从 nightly 切回 stable），可以加上 `--force`。版本相同时仍会跳过：

```bash
maa self update stable --force
```

## 初始化配置

一旦完成了 MaaCore 的安装，通常情况下，你无需额外配置就可以直接运行任务。默认配置可能不适用于所有用户，因此你可以通过以下命令来初始化配置：

```bash
maa init
```

通过这个命令，你可以交互式地创建 `version = 2` 的 profile，其中包括游戏客户端和连接方式。默认写入 `profiles/default.toml`，可以用 `--name` 换一个名字。已有 `version = 1` 或没有写版本的任务文件时，默认的 profile 不会直接创建，因为这些任务文件不能和它一起使用，需要先[迁移](#迁移-v1-配置)。

## 运行任务

完成 MaaCore 的安装和配置后，你可以运行任务了。maa-cli 支持两种类型的任务：预定义任务和自定义任务。

### 预定义任务

对于常见任务，maa-cli 提供了一些预定义的任务：

- `maa startup`: 启动游戏并进入主界面。
- `maa closedown`: 关闭游戏客户端。使用 Waydroid 时，加上 `--runtime` 会同时停止 Waydroid。
- `maa fight [stage]`: 运行战斗任务，`[stage]` 是关卡名称，例如 `1-7`；留空选择上次或者当前关卡。
- `maa copilot <maa_uri>...`: 自动抄作业，其中 `<maa_uri>` 是作业的 URI，多个 URI 会依次执行，`maa_uri` 可以是 `maa://1234` 或者 本地文件路径 `./1234.json`。
- `maa ssscopilot <maa_uri>`: 自动保全派驻，其中 `<maa_uri>` 是保全派驻作业的 URI。
- `maa roguelike <theme>`: 自动集成战略，`<theme>` 是集成战略的主题，可选值为 `Phantom`，`Mizuki`，`Sami`，`Sarkaz` 以及 `JieGarden`.
- `maa reclamation <theme>`: 自动生息演算，`<theme>` 是生息演算的主题，目前仅 `Tales` 主题可用。

上述任务接受一些参数，你可以通过 `maa <task> --help` 来查看具体的参数。

预定义任务需要 `version = 2` 的 profile，客户端、账号和上报设置都从 profile 中读取。除 `maa startup` 外，这些任务直接操作当前的游戏，不会启动游戏或切换账号。

使用 `maa copilot 'prts://s12345' --raid auto` 可以按作业集中的每份作业声明的难度执行普通和突袭；未声明难度时按普通处理。作业集会使用多作业模式，请从同一区域的关卡地图开始。默认仍为 `--raid normal`。

如果你想要打开游戏，使用 3 个理智药刷 BB-7，然后关闭游戏，你可以运行以下命令：

```bash
maa startup && maa fight BB-7 -m 3 && maa closedown
```

### 自定义任务

由于 MAA 支持的任务繁多，maa-cli 无法提供所有任务的预定义选项。此外，你可能需要像上面的例子一样运行多个任务。自定义任务可以组合不同的任务，根据条件决定是否执行某个任务以及使用的参数，并且可以依次登录多个账号，因此适合自动化日常任务。自定义任务通过配置文件定义，配置文件的位置和编写方式请参考[自定义任务文档][custom-task]。

编写好配置文件后，你可以通过 `maa run <task>` 运行自定义任务，其中 `<task>` 是不包括扩展名的文件名：

```bash
maa run daily --dry-run    # 预览将要执行的任务
maa run daily              # 运行 `daily` 任务
maa run daily -p mumu      # 使用名为 `mumu` 的 profile
maa run daily -S stage=1-7 # 提前回答 `id` 为 `stage` 的输入
```

`--dry-run` 不会连接设备，只会列出每个账号的任务、最终的参数以及跳过任务的原因。输出中的账号和上报 ID 只保留首尾的字符。

运行过程中按下 `Ctrl+C` 会停止当前的任务并退出，游戏保持当前状态。如果有任务执行失败，`maa run` 会以非零状态退出。

### 迁移 v1 配置

没有写 `version` 的 profile 和任务文件使用 v1 格式。它们仍然可以用 `maa run` 运行，但 0.9 将不再支持。一次运行中，profile 和任务文件的版本必须相同。下面的命令把它们转换成 v2 格式，并预览转换后的任务：

```bash
cd "$(maa dir config)"
maa migrate v1 profile profiles/default.toml profiles/main-v2.toml
maa migrate v1 task tasks/daily.yaml tasks/daily-v2.yaml
maa run daily-v2 -p main-v2 --dry-run
```

- 每次转换一个文件，原文件保持不变，注释不会复制到新文件中。
- 新文件必须使用不同的名字。只有扩展名不同时会报错，因为 maa-cli 只会读取其中一个。
- 客户端、上报设置和外部环境在 v2 中由 profile 决定。转换后会列出需要在 profile 中核对的设置。
- 任务文件中有 v2 无法表达的内容时，例如运行时选择客户端，会指出对应的位置，不写入任何文件。

### 迁移 WPF GUI 任务

> **实验功能**：迁移结果可能不准确，即使没有报告问题，也请在运行前检查生成的配置。

```bash
maa migrate wpf gui.json
maa migrate wpf gui.json daily.yaml --profile-name Default
```

生成的任务文件使用 v2 格式。客户端由 profile 决定，命令会提示 GUI 使用的是哪个客户端，请确认 profile 与它一致。默认在输入文件旁生成同名的 `.toml` 文件（如 `gui.toml`）。如果输出文件已存在，命令会报错并保留原文件。可用第二个参数指定新的输出路径，用 `--profile-name` 可在多个配置中按名称选择。

选择配置时，按回车或使用 `--batch` 会采用 GUI 的当前配置。当前配置不存在时默认选第一项。输入提前结束时不会写入输出文件。

关闭的任务会保留并带有 `enable = false`。关卡开放时间默认按官服处理，活动时间取自迁移时的本地活动表，不会自动更新。无法读取活动表时，对应关卡视为一直开放。基建排班文件路径原样写入，请检查新位置能否访问该文件。

任务参数见 [MAA 集成文档](https://maa.plus/docs/zh-cn/protocol/integration.html#任务类型一览)。

### 任务总结

不管是预定义任务还是自定义任务，maa-cli 都会在任务运行结束后输出任务的总结信息，
其包括每个子任务的运行时间（开始时间、结束时间、运行时长）。对于部分任务，还会输出任务的结果汇总：

- `fight` 任务: 关卡名称，次数，消耗理智药个数以及掉落统计；
- `infrast`: 各设施进驻的干员，对于制造站和贸易站，还会包括产物类型；
- `recruit`: 每次公招的 tag ，星级以及状态，以及总共的招募次数；
- `roguelike`: 探索次数，投资次数。

有多个账号时，任务总结按账号分组。如果你不想要任务总结，可以通过 `--no-summary` 参数来关闭。

### 任务日志

maa-cli 会输出日志，日志输出级别从低到高分别为 `Error`，`Warn`，`Info`，`Debug` 和 `Trace`。默认的日志输出级别为 `Warn`。日志级别可以通过 `MAA_LOG` 环境变量来设置，例如 `MAA_LOG=debug`。你也可以通过 `-v` 或者 `-q` 来增加或者减少日志输出级别。

maa-cli 默认会向标准误 (stderr) 输出日志。`--log-file` 选项可以将日志输出到文件中，日志保存在 `$(maa dir log)/YYYY/MM/DD/HH-MM-SS.log` 中，其中 `$(maa dir log)` 是日志目录，你可以通过 `maa dir log` 获取。你也可以通过 `--log-file=path/to/log` 来指定日志文件的路径。

默认情况下，所有输出的日志会包含时间戳和日志级别的前缀。你可以通过环境变量 `MAA_LOG_PREFIX` 来改变这个行为。设置为 `Always` 时，总是会包含前缀，设置为 `Auto` 时输出到日志文件时会包含前缀，而输出到 stderr 时不会包含前缀，而设置为 `Never` 时即使是写入日志文件时也不会包含前缀。

MaaCore 的日志和调试图片保存在 `$(maa dir log)/../devices/<device>/debug` 中，其中 `<device>` 由设备的地址决定，例如 `127.0.0.1_16384`，使用 Waydroid 时为 `waydroid`。使用 v1 配置时，MaaCore 的日志保存在 `$(maa dir log)` 中。

### 其他子命令

除了上述的命令外，maa-cli 还提供了其他一些子命令：

- `maa list`: 列出所有可用的任务；
- `maa dir <dir>`: 获取特定目录的路径，比如 `maa dir config` 可以用来获取配置目录的路径;
- `maa version`: 获取 `maa-cli` 以及 `MaaCore` 的版本信息；
- `maa convert <input> [output]`: 将 `JSON`，`YAML` 或者 `TOML` 格式的文件转换为其他格式;
- `maa complete <shell>`: 生成自动补全脚本;
- `maa activity [client]`: 获取游戏的当前活动信息，`client` 是客户端类型，默认为 `Official`。
- `maa cleanup`: 清除 `maa-cli` 和 `MaaCore` 的缓存。按回车或使用 `--batch` 会确认删除列出的文件，输入 `n` 或提前结束输入会保留文件。
- `maa import <file> [-t <type>]:` 导入配置文件，`file` 是配置文件的路径。`-t` 选项可以指定配置文件的类型，如 `cli`, `profile`, `infrast` 等。

更多命令的使用方法可以通过 `maa help` 查看，具体命令的使用方法可以 通过 `maa help <command>` 查看。

[custom-task]: config.md#自定义任务
