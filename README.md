<!-- markdownlint-disable MD033 MD041 -->
<div align="center">

# maa-cli

![CI](https://img.shields.io/github/actions/workflow/status/MaaAssistantArknights/maa-cli/ci.yml?logo=GitHub&label=CI)
![Codecov](https://img.shields.io/codecov/c/github/MaaAssistantArknights/maa-cli?logo=codecov)
<br>
![License](https://img.shields.io/badge/license-AGPL--3.0--only-blueviolet)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-blueviolet)
<br>
![Stable Release Version](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fgithub.com%2FMaaAssistantArknights%2Fmaa-cli%2Fraw%2Fversion%2Fstable.json&query=%24.version&prefix=v&label=stable)
![Beta Release Version](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fgithub.com%2FMaaAssistantArknights%2Fmaa-cli%2Fraw%2Fversion%2Fbeta.json&query=%24.version&prefix=v&label=beta)
![Nightly Release Version](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fgithub.com%2FMaaAssistantArknights%2Fmaa-cli%2Fraw%2Fversion%2Falpha.json&query=%24.version&prefix=v&label=nightly)

[![Ask DeepWiki](https://img.shields.io/badge/-Ask_DeepWiki-blue?logo=readthedocs&logoColor=white&labelColor=black)](https://deepwiki.com/MaaAssistantArknights/maa-cli)

[简体中文](docs/zh-CN/README.md)
| [繁體中文](docs/zh-TW/README.md)
| [English](docs/en-US/README.md)
| [日本語](docs/ja-JP/README.md)
| [한국어](docs/ko-KR/README.md)

[MAA][maa-home] 的命令行工具，自动完成明日方舟的日常任务。

</div>

<!-- markdownlint-enable MD033 MD041 -->

## 功能

maa-cli 支持 Windows、macOS 和 Linux。除了在命令行执行理智作战、自动战斗等单项任务，还可以将基建换班、作战、公开招募和领取奖励编排为一份日常任务，按日期、活动或账号调整执行内容。

- [设备管理](docs/zh-CN/04-devices.md)支持安卓真机、模拟器和 PlayCover。Windows 版 MuMu、雷电模拟器及 Android Emulator 提供专用控制器，支持截图加速。
- [定时计划](docs/zh-CN/07-background.md#定时运行)可在每天指定的时间执行任务，配合模拟器自动启停实现无人值守运行。
- [后台服务](docs/zh-CN/07-background.md#后台服务)支持同一设备上的任务排队、多设备并行和设备连接复用。任务提交后可在其他终端查看进度或取消执行。
- [安装和更新](docs/zh-CN/08-update.md)支持分别更新 maa-cli 和 MaaCore，也可以单独更新资源和活动数据。

## 快速开始

[安装 maa-cli 和 MaaCore](docs/zh-CN/01-install.md) 后，根据设备类型[创建 profile](docs/zh-CN/02-quickstart.md#创建-profile)。例如，在 Windows 版 MuMu 模拟器中运行官服客户端，已开启本地 ADB 调试并手动登录过游戏时，可执行以下命令：

```sh
maa init MuMu
maa startup
maa fight 1-7 --times 1
```

`maa startup` 启动模拟器并登录游戏，`maa fight` 在 1-7 作战一次。关卡须已解锁代理指挥。

[快速开始](docs/zh-CN/02-quickstart.md#自定义任务)还介绍了如何把作战和领取奖励写入 `tasks/daily.yaml`，以后通过 `maa run daily` 一次执行。使用 AI 助手时，可将[安装与配置说明](docs/agent.md)交给助手。

## 文档

1. [安装](docs/zh-CN/01-install.md)
2. [快速开始](docs/zh-CN/02-quickstart.md)
3. [配置](docs/zh-CN/03-profile.md)
4. [设备](docs/zh-CN/04-devices.md)
5. [命令](docs/zh-CN/05-commands.md)
6. [自定义任务](docs/zh-CN/06-tasks.md)
7. [定时运行和后台服务](docs/zh-CN/07-background.md)
8. [更新](docs/zh-CN/08-update.md)
9. [从 0.7 升级](docs/zh-CN/09-migration.md)
10. [常见问题](docs/zh-CN/10-faq.md)

## 参与开发

请参考[贡献指南](CONTRIBUTING.md)和[开发文档](DEVELOPMENT.md)。

[maa-home]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/
