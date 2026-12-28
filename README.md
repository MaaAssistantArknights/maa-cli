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

- **预定义任务**：一条命令执行一个任务，例如 `maa fight 1-7` 进行理智作战，`maa copilot prts://12345` 按照作业自动战斗。
- **自定义任务**：将日常任务写在一个文件中，用 `maa run daily` 依次执行。支持条件、运行时输入和多个账号。
- **多种设备**：支持 Windows 上的 MuMu 和雷电模拟器、macOS 上的 MuMu 模拟器 Pro 和 PlayCover、Linux 上的 Waydroid，以及 Android Emulator，也可以通过 ADB 连接其他模拟器和真机。
- **安装和更新**：安装和更新 MaaCore、资源以及 maa-cli 自身。

## 快速开始

以下命令适用于 Linux 和 macOS，其中 Linux 需要 glibc 2.39 或更高版本。Windows 和其他安装方式见[安装](docs/zh-CN/01-install.md)。

```bash
# 安装 maa-cli
curl -fsSL https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/install.sh | bash
# 安装 MaaCore 和资源
maa install
# 创建 profile，这里以 macOS 上的 MuMu 模拟器 Pro 为例
maa init MuMuPro
# 启动游戏并登录
maa startup
```

`maa init` 后面是设备类型，按你的设备选择。完整的设备列表和接下来的步骤见[快速开始](docs/zh-CN/02-quickstart.md)。

如果你使用 AI agent，可以复制以下内容发送给它，让它按照[这份说明](docs/agent.md)帮你完成设置：

```text
阅读 https://raw.githubusercontent.com/MaaAssistantArknights/maa-cli/main/docs/agent.md，帮我设置 maa-cli。
```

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
