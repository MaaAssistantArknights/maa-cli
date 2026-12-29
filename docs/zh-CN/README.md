# maa-cli 使用指南

maa-cli 是 [MAA](https://github.com/MaaAssistantArknights/MaaAssistantArknights/) 的命令行工具，支持 Windows、macOS 和 Linux。maa-cli 负责读取配置、安排任务和管理设备，MaaCore 负责识别游戏画面并执行操作。

本指南适用于 maa-cli 0.8。已有 0.7 配置的用户请先阅读[升级指南](09-migration.md)。

## 第一次使用

[安装 maa-cli 和 MaaCore](01-install.md) 后，按[快速开始](02-quickstart.md)中的步骤连接设备、启动游戏并完成第一次作战。

## 日常使用

在指定关卡作战或按作业自动战斗，可以直接使用[预定义命令](05-commands.md#预定义任务)。日常任务通常由多项操作组成，例如基建换班、作战和领取奖励。将这些操作按顺序写入 `tasks/daily.yaml`，即可通过 `maa run daily` 一次执行。

一次运行使用哪台设备、启动哪个客户端，由 [profile](03-profile.md#profile) 指定。执行哪些任务、使用哪些参数，由[任务文件](06-tasks.md)决定。任务文件可以按日期和活动选择关卡，也可以为同一服务器上的多个账号分别安排任务。

[定时计划](07-background.md#定时运行)决定每天何时运行任务。[后台服务](07-background.md#后台服务)管理已提交的任务，支持排队、并行执行和复用设备连接。两者可以单独使用。

## 配置与维护

| 章节 | 内容 |
| --- | --- |
| [配置](03-profile.md) | 配置目录、profile、游戏客户端、账号和数据上报 |
| [设备](04-devices.md) | 设备连接、模拟器管理、截图和触控方式 |
| [命令](05-commands.md) | 预定义任务、作业、命令行选项、运行结果和日志 |
| [自定义任务](06-tasks.md) | 任务文件格式、执行计划、条件、参数和多账号配置 |
| [定时运行和后台服务](07-background.md) | 定时计划、任务队列、进度查询和服务管理 |
| [更新](08-update.md) | maa-cli、MaaCore 和资源的更新方式、通道与下载来源 |
| [从 0.7 升级](09-migration.md) | 不兼容的变化、v1 配置迁移和 WPF 任务导入 |
| [常见问题](10-faq.md) | 连接、配置和下载问题的排查及反馈 |

也可以让 AI 助手按[安装与配置说明](../agent.md)完成设置。以下提示词适用于已安装 maa-cli 的情况：

```text
运行 maa --version，用对应的版本标签（Nightly 用 nightly）替换 <ref>，按照 https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/<ref>/docs/agent.md 帮我配置 maa-cli。
```
