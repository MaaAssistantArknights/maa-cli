# maa-cli

maa-cli 是 [MAA][maa-home] 的命令行工具。它可以自动完成明日方舟的日常任务，支持 Linux、macOS 和 Windows。你可以在终端中直接使用它，也可以把它写进脚本，或者让它每天定时运行。

## 基本概念

- **MaaCore**：MAA 的核心，负责识别画面和点击。maa-cli 负责安装它，并告诉它连接哪台设备、执行哪些任务。
- **Profile**：一份配置文件，记录你的设备、游戏客户端和账号。默认使用名为 `default` 的 profile。
- **预定义任务**：一条命令就能执行的任务。例如，`maa fight` 进行理智作战，`maa copilot` 按照作业自动战斗。
- **自定义任务**：把一组任务写在文件里，用 `maa run` 依次执行。可以设置执行的条件，也可以依次登录多个账号。

## 目录

第一次使用时，看完前两页就可以开始运行任务，其他页面可以等需要时再看。

如果你使用 AI agent，可以复制以下内容发送给它，让它按照[这份说明](../agent.md)帮你完成设置：

```text
阅读 https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/docs/agent.md，帮我设置 maa-cli。
```

| 页面 | 内容 |
| --- | --- |
| [安装](01-install.md) | 安装 maa-cli 和 MaaCore |
| [快速开始](02-quickstart.md) | 创建 profile，启动游戏，运行第一个任务 |
| [配置](03-profile.md) | 配置目录和文件格式，profile 中的客户端、账号和上报 |
| [设备](04-devices.md) | 各种模拟器和真机的连接、启动和截图设置 |
| [命令](05-commands.md) | 预定义任务、常用选项、任务总结和日志 |
| [自定义任务](06-tasks.md) | 任务文件的格式，条件、运行时输入和多个账号 |
| [定时运行和后台服务](07-background.md) | 每天自动执行任务，在后台执行、查看和取消任务 |
| [更新](08-update.md) | 更新程序和资源，更新通道和下载来源 |
| [从 0.7 升级](09-migration.md) | 不兼容的变化，迁移旧配置和 GUI 的任务 |
| [常见问题](10-faq.md) | 连接、配置和下载出错时的处理方法 |

[maa-home]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/
