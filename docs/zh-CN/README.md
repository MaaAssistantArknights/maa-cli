# maa-cli 使用指南

maa-cli 是 [MAA](https://github.com/MaaAssistantArknights/MaaAssistantArknights/) 的命令行工具，支持 Linux、macOS 和 Windows。

进入明日方舟主界面后，运行 `maa fight 1-7 --times 1`，MAA 就会用代理指挥打一次 1-7。你也可以把基建换班、作战、公开招募和领取奖励写进一份任务文件，用一条命令依次执行，或安排在每天固定的时间运行。

## 第一次使用

1. [安装 maa-cli 和 MaaCore](01-install.md)。你在终端里用 maa-cli 下达指令，MaaCore 负责识别游戏画面、模拟点击。
2. [连接设备，运行第一个任务](02-quickstart.md)。先试着启动游戏、刷 1-7，再把日常任务组合起来。

如果你用的是 0.7 版，请先看[升级指南](09-migration.md)，了解哪些命令和配置需要修改。

也可以让 AI agent 协助安装和配置。把下面这句话发给它即可：

```text
阅读 https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/docs/agent.md，帮我设置 maa-cli。
```

## 日常使用

| 我想…… | 看这里 |
| --- | --- |
| 刷关卡、执行作业，或查看任务结果 | [命令](05-commands.md)列出了内置的预定义任务、常用选项和日志位置。 |
| 根据日期或活动选择关卡，给多个账号安排任务 | [自定义任务](06-tasks.md)介绍如何在文件中编排任务，再用 `maa run` 执行。 |
| 每天定时执行任务，或关掉终端后继续运行 | [定时运行和后台服务](07-background.md)介绍如何管理计划、查看进度和取消任务。 |

## 配置与维护

- [配置](03-profile.md)：查找配置文件，选择游戏客户端和账号，设置数据上报。
- [设备](04-devices.md)：连接真机或模拟器，设置模拟器的启动方式、截图和触控。
- [更新](08-update.md)：分别更新 maa-cli、MaaCore 和游戏资源，选择更新通道和下载来源。
- [从 0.7 升级](09-migration.md)：迁移旧版配置，导入 WPF GUI 的任务。
- [常见问题](10-faq.md)：排查连接、配置和下载问题，或向开发者反馈。
