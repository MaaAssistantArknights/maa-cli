# maa-cli 开发指南

开始贡献前请阅读[贡献指南](CONTRIBUTING.md)，了解哪些改动需要先在 issue 里讨论。项目和贡献均采用 [AGPL-3.0-only](LICENSE) 许可证。

## 运行项目

需要 Rust 工具链、C 编译器和链接器。Rust 最低版本见工作区 [Cargo.toml](Cargo.toml) 的 `rust-version`。使用 rustup 时，用 `rustup component add rustfmt --toolchain nightly` 安装项目使用的格式化工具。

```sh
cargo run -- --help
```

工作区默认只构建 `maa-cli`。修改其他 crate 时，用 `-p` 指定包名。依赖关系可以直接查看各包的 `Cargo.toml`，也可以用 `cargo tree -i maa-config --workspace` 查看哪些包依赖 `maa-config`。

## 工程约定

Rust 模块内的代码按阅读顺序自顶向下组织。先写主要的类型、函数或宏，再写它们用到的辅助类型、函数或宏。类型定义后紧跟它的 `impl`，公开方法放在私有方法之前。文件内的测试模块放在最后。

trait 方法的参数名会出现在 rustdoc 中，IDE 补全实现时也会沿用这些名称。默认实现未使用某个参数时，保留有意义的参数名，在方法上标注 `#[expect(unused_variables, reason = "...")]`。具体 `impl` 中未使用的参数可以加 `_` 前缀。

CLI 用 `anyhow` 给错误补充操作上下文，库用 `thiserror` 等方式定义调用方可以匹配的错误。使用 `unwrap`、`expect` 或 `unsafe` 时说明安全依据。格式字符串直接引用变量名。

`maa-sys` 提供 MaaCore 的原始 FFI 绑定，`maa-core` 封装调用这些绑定所需的 `unsafe` 代码，其他 crate 通过 `maa-core` 的安全接口调用 MaaCore。与 C 接口交换字符串时使用 `maa-ffi-string`。

目录通过 `maa-dirs` 解析，以尊重用户的环境变量设置。路径与 UTF-8 字符串之间的转换使用 `maa-str-ext`，处理非 UTF-8 路径的转换错误。替换其他进程可能正在读取的文件时使用 `maa_fs::atomic`。它只保证单个文件的原子替换，不提供锁或跨文件事务。

配置 v1 在 0.9 移除前只接受缺陷修复。新配置功能在 v2 中实现。

新增依赖时优先选择维护活跃的库，并在 PR 中说明用途。

## 验证改动

代码改动应有测试覆盖，优先使用单元测试。修复缺陷时添加能复现原问题的回归测试。涉及 MaaCore FFI 或外部网络的部分可以省略自动化测试，修改 FFI 时应使用真实的 MaaCore 验证调用。

只有访问外部网络或读写真实系统目录、用户目录的测试才标记 `#[ignore]`。使用本地测试服务器或临时目录的测试应正常运行。

在仓库根目录运行 `cargo test` 只测试默认包。`cargo test -p <crate> <filter>` 按包和测试名筛选。`cargo x test` 执行项目的构建和测试流程，`--no-core-tests` 跳过依赖 MaaCore 的测试，`--install-core` 会安装 Beta 版 MaaCore。各平台的测试组合见 [CI 配置](.github/workflows/ci.yml)。

使用 rustup 时运行 `cargo +nightly fmt` 格式化。CI 通过 `cargo x test --clippy` 将 rustc 警告和 Clippy 默认规则的诊断视为错误。额外开启的 `pedantic` 等规则默认只提示。用 `#[expect]` 或 `#[allow]` 时简短说明原因。

## 文档规范

修改命令或配置行为时，同步更新用户文档。以简体中文为主，英文为辅。其他语言尽量同步翻译，暂时无法翻译时可用简体中文占位。Markdown 每段写在一行，段内换行用 `<br>`，避免行尾空格。使用 `markdownlint-cli2` 检查。

### 用户指南

按读者的用途组织章节。同一个概念在一处完整说明，其他章节只交代与当前内容有关的部分，链接到对应小节。

- 安装和快速开始按操作顺序编写，说明前提、命令和预期结果。多种做法并列时，先说明如何选择。
- 配置和命令参考先介绍概念之间的关系，再说明默认行为、可选项和限制。例如，先说明设备类型与控制器各自决定什么，再列出支持的组合。
- 涉及多项设置时，说明它们的生效时间和优先级。例如，任务在提交前判断条件，排队时不会重新判断。
- 迁移指南按旧用法列出对应的新配置或命令，说明哪些文件可以沿用、哪些默认行为有变化。常见问题按错误信息或可观察到的现象组织，给出判断原因和验证修复的方法。

正文应能独立说明规则。示例选用日常作战、基建换班、领取奖励等常见操作，只引入说明当前规则所需的设置。区分程序默认值和示例中的取值。引用其他章节的示例时，保持文件名、输入标识和预期结果一致。

配置示例应标明文件位置或所属字段。完整的任务文件可用 `maa run <任务名> --dry-run` 验证，定时运行的示例还要加上 `--batch`。预览可以验证任务计划，设备连接和实际游戏操作需要另行验证。

稳定版发布后由工作流自动更新 [`schemas` 分支](https://github.com/MaaAssistantArknights/maa-cli/tree/schemas)上的 JSON Schema。可用 `cargo x schema` 在本地的 `schemas/` 目录查看生成结果，无需提交。

### 契约与设计

复杂 crate 的 `SPEC.md` 记录对调用方的保证和要求，替换实现后这些约定仍应成立。修改契约前先与维护者达成一致。`DESIGN.md` 解释整体实现机制和选型理由。改动代码时同步更新相关文档，每项内容只在一处维护。局部细节写在相关代码旁。

标题用名词短语，同一概念使用统一术语。先说明机制，再解释原因。省略对话、问答、讨论中未采用的方案和写作进度。

### Rust API 文档

首行独立概括用途，空一行后再展开。函数用第三人称单数动词开头，说明它做什么。返回 `None` 或失败的条件放在后文。

按需在 `# Errors`、`# Panics` 和 `# Cancel safety` 中说明出错、触发 panic 的条件和丢弃 future 的影响。公开类型的成员应逐一说明。如果所有成员的名称都能表明用途，可以全部省略。`thiserror` 枚举的变体已有 `#[error]` 说明，触发条件写在返回该错误的函数上。

## 提交改动

提交和 PR 标题遵循 [Conventional Commits](https://www.conventionalcommits.org/zh-hans/)。作用域标明受影响的模块，跨模块改动可以省略作用域。项目使用 squash 合并，git-cliff 根据合并后的提交生成更新日志。

更新日志默认收录 `feat`、`fix`、`perf`、`security` 和面向用户的回退。只有这些改动对 maa-cli 用户不可见时，才需要在提交和 PR 标题末尾加上 `[no changelog]`。`chore`、`refactor`、`docs`、`test` 等默认跳过。破坏性变更始终收录。
