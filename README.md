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

[简体中文](crates/maa-cli/docs/zh-CN/intro.md)
| [繁體中文](crates/maa-cli/docs/zh-TW/intro.md)
| [English](crates/maa-cli/docs/en-US/intro.md)
| [日本語](crates/maa-cli/docs/ja-JP/intro.md)
| [한국어](crates/maa-cli/docs/ko-KR/intro.md)

[MAA][maa-home] 的命令行工具，自动完成明日方舟的日常任务。

</div>

<!-- markdownlint-enable MD033 MD041 -->

## 功能

- **预定义任务**：一条命令执行一个任务，例如 `maa fight 1-7` 刷理智，`maa copilot prts://12345` 抄作业。
- **自定义任务**：将日常任务写在一个文件中，用 `maa run daily` 依次执行。支持条件、运行时输入和多个账号。
- **多种设备**：支持安卓模拟器和真机、macOS 上的 PlayCover、Linux 上的 Waydroid。
- **安装和更新**：安装和更新 MaaCore、资源以及 maa-cli 自身。

## 快速开始

在 macOS 上使用 Homebrew 安装，其他系统参见[安装](crates/maa-cli/docs/zh-CN/install.md)。Linux 的预编译版本需要 glibc 2.39 或更高版本。

```bash
brew install MaaAssistantArknights/tap/maa-cli
maa install                # 安装 MaaCore 和资源
maa init                   # 选择游戏客户端和连接方式
maa startup                # 启动游戏并登录
maa fight 1-7 --times 1    # 刷一次 1-7
```

## 文档

- [安装](crates/maa-cli/docs/zh-CN/install.md)
- [使用](crates/maa-cli/docs/zh-CN/usage.md)
- [配置](crates/maa-cli/docs/zh-CN/config.md)
- [自定义任务](crates/maa-cli/docs/zh-CN/tasks.md)
- [CLI 配置](crates/maa-cli/docs/zh-CN/cli-config.md)
- [从 0.7 升级](crates/maa-cli/docs/zh-CN/migration.md)
- [常见问题](crates/maa-cli/docs/zh-CN/faq.md)

[![Ask DeepWiki](https://img.shields.io/badge/-Ask_DeepWiki-blue?logo=readthedocs&logoColor=white&labelColor=black)](https://deepwiki.com/MaaAssistantArknights/maa-cli)

## 参与开发

请参考[贡献指南](CONTRIBUTING.md)和[开发文档](DEVELOPMENT.md)。

由于本项目当前维护者不具备 Windows 环境，对 Windows 平台及相关功能的支持较为有限，**因此我们非常欢迎并迫切需要对 Windows 相关部分的贡献**。

[maa-home]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/
