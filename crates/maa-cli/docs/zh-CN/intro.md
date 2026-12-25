# 介绍

maa-cli 是 [MAA][maa-home] 的命令行工具，通过 MaaCore 自动完成明日方舟的日常任务。它不需要图形界面，可以在 Linux、macOS 和 Windows 上使用，也可以放进脚本或者定时任务中运行。

## 功能

- **预定义任务**：一条命令执行一个任务，例如 `maa fight 1-7` 刷理智，`maa copilot prts://12345` 抄作业。
- **自定义任务**：将日常任务写在一个文件中，用 `maa run daily` 依次执行。可以根据星期、时间和活动决定执行哪些任务，在运行时输入关卡等参数，并依次登录多个账号。
- **多种设备**：支持安卓模拟器和真机、macOS 上的 PlayCover、Linux 上的 Waydroid。可以自动启动游戏，在掉线后重新登录。
- **安装和更新**：安装和更新 MaaCore、资源以及 maa-cli 自身。

## 快速预览

```bash
maa install                # 安装 MaaCore 和资源
maa init                   # 选择游戏客户端和连接方式
maa startup                # 启动游戏并登录
maa fight 1-7 --times 1    # 刷一次 1-7
```

## 文档

- [安装](install.md)：安装 maa-cli 和 MaaCore，运行第一个任务
- [使用](usage.md)：运行任务，查看结果和日志，更新
- [配置](config.md)：配置目录和 profile，包括客户端、设备和上报
- [自定义任务](tasks.md)：编写任务文件，包括条件、输入和多个账号
- [CLI 配置](cli-config.md)：更新通道、下载地址和资源更新方式
- [从 0.7 升级](migration.md)：不兼容的变化，迁移 v1 配置和 WPF GUI 的任务
- [常见问题](faq.md)

[maa-home]: https://github.com/MaaAssistantArknights/MaaAssistantArknights/
