# maa-cli 开发文档

## 许可证

本项目采用 AGPL-3.0-only 许可证。您的所有贡献都将被纳入本项目，并遵循相同的许可证。

## 贡献指南

### 贡献流程

1. **Fork 本仓库**：在 GitHub 上 fork 本项目到你的个人账户。

2. **创建分支**：从主分支（`main` 或 `master`）拉取最新代码，并基于此创建分支（如 `feature/xxx`、`fix/xxx`）。

3. **开发与提交**：按照[代码规范](#代码规范)进行开发，确保代码格式、质量和测试覆盖率达标。建议每次提交前运行 `cargo +nightly fmt` 和 `cargo clippy`。

4. **推送分支并发起 PR**：将你的分支推送到 fork 仓库，并发起 Pull Request（PR）。PR 标题和描述需遵循 [Conventional Commits](https://www.conventionalcommits.org/zh-hans/) 规范，简明扼要说明变更内容和动机，并在 PR 中关联相关 Issue。

5. **代码评审与修改**：项目维护者会尽快进行代码评审，并提出修改建议。

6. **合并与发布**：通过评审后，PR 会以 squash 方式合并。git-cliff 根据合并后的提交信息生成更新日志。

### 注意事项

- 避免直接向主分支提交代码，始终通过 PR 进行贡献。
- 提交 PR 前，确保自己的分支已经与主分支同步，避免合并冲突。
- 如果改动对 maa-cli 用户没有可见影响，请在提交和 PR 标题末尾添加 `[no changelog]`，例如 `refactor(core): simplify callback dispatch [no changelog]`。作用域仍用于标明相关模块，跨模块改动可以省略；破坏性变更仍会列入更新日志。
- 新功能、新命令、新配置项或影响范围广的变更，请先在 Issue 中讨论方案。
- PR 的范围和使用 AI 工具的要求见 [贡献指南](CONTRIBUTING.md)。
- 如对现有代码有任何疑问，可以在 Issue 中提出，以获得帮助和反馈。
- 欢迎任何形式的贡献，包括文档、测试、CI 配置等。

## 开发环境

### 环境要求

- **Rust 工具链**：构建 maa-cli 需要 Rust 1.95 或更高版本。推荐使用 [rustup](https://rustup.rs/) 安装。
  - 安装 nightly 版本的 `rustfmt`：`rustup component add rustfmt --toolchain nightly`
- **C 编译器**：TLS 依赖的 aws-lc-sys 需要本地编译。Git 后端不再依赖 libgit2 或 OpenSSL。

### Nix（可选）

仓库提供了 `flake.nix`，`nix develop` 会进入不依赖 rustup 的开发环境，包含 stable Rust（含 clippy 和 llvm-tools）、nightly rustfmt、cargo-deny、cargo-llvm-cov、typos、markdownlint-cli2。环境中没有 `+nightly` 工具链，格式化直接运行 `cargo fmt` 即可（会使用 nightly rustfmt）；环境变量 `MAA_LLVM_COV_NIGHTLY` 被设为 `false`，`cargo x test --coverage` 因此在 stable 上运行覆盖率。已有 Rust 环境时，也可以用 `nix profile add .` 只安装 cargo-deny 等工具。

### 构建项目

```bash
# 调试构建
cargo build

# 发布构建
cargo build --release

# 构建特定 crate
cargo build -p maa-cli
```

### 运行测试

```bash
# 运行所有测试
cargo test

# 运行特定 crate 的测试
cargo test -p maa-cli
cargo test -p maa-resource --features gix

# 运行特定测试
cargo test <测试名称>
```

## Workspace 架构

### 分层概览

```mermaid
graph TD
    CLI["maa-cli"]

    subgraph Domain
        DIRS["maa-dirs"]
        VERSION["maa-version"]
        INSTALLER["maa-installer"]
        PARAMS_V1["maa-task-params-v1"]
        QUESTION["maa-question"]
        PARAMS["maa-task-params"]
        DAEMON["maa-daemon"]
        CONFIG["maa-config"]
        RESOURCE["maa-resource"]
    end

    subgraph Core["Core / FFI"]
        WORKER["maa-worker"]
        CORE["maa-core"]
        SYS["maa-sys"]
        FFISTR["maa-ffi-string"]
        TYPES["maa-types"]
        FFITYPES["maa-ffi-types"]
    end

    subgraph Utils
        JSON["maa-json-ext"]
        STREXT["maa-str-ext"]
        ATOMICFS["maa-atomic-fs"]
        SNAPSHOT["maa-snapshot"]
    end
    
    subgraph Xtask
        XLIB["x-lib"]
        BUILD["x-build"]
        TEST["x-test"]
        CHANNEL["x-channel"]
        PACKAGE["x-package"]
        TAG["x-tag"]
        X["x"]
    end

    CLI --> CORE
    CLI --> DIRS
    CLI --> INSTALLER
    CLI --> RESOURCE
    CLI --> TYPES
    CLI --> PARAMS_V1
    CLI --> JSON
    CLI --> QUESTION
    CLI --> VERSION
    CLI --> WORKER
    CLI --> CONFIG
    CLI --> DAEMON
    CLI --> ATOMICFS
    CLI --> SNAPSHOT

    WORKER --> CORE
    WORKER --> TYPES
    DAEMON --> TYPES
    DAEMON --> WORKER
    CONFIG --> DAEMON
    CONFIG --> DIRS
    CONFIG --> STREXT
    CONFIG --> PARAMS
    CONFIG --> QUESTION
    CONFIG --> TYPES

    CORE --> SYS
    CORE --> TYPES
    CORE --> FFISTR
    CORE --> FFITYPES

    SYS --> FFITYPES
    TYPES --> FFISTR

    FFISTR --> STREXT
    PARAMS_V1 --> STREXT
    PARAMS_V1 --> JSON
    JSON --> STREXT
    PARAMS --> QUESTION
    INSTALLER --> ATOMICFS
    RESOURCE --> INSTALLER
    RESOURCE --> SNAPSHOT
    RESOURCE --> STREXT
    SNAPSHOT --> ATOMICFS
    
    BUILD --> XLIB
    TEST --> XLIB
    CHANNEL --> XLIB
    PACKAGE --> XLIB
    TAG --> XLIB
    TEST --> DIRS
    TEST --> SNAPSHOT
    PACKAGE --> VERSION
    X -.shells out to.-> BUILD
    X -.shells out to.-> TEST
    X -.shells out to.-> CHANNEL
    X -.shells out to.-> PACKAGE
    X -.shells out to.-> TAG
```

### 各 crate 的职责

- `maa-cli`：最终的 CLI 应用，负责命令解析、任务编排、配置加载、安装更新入口，以及把各个库拼装成面向用户的行为。
- `maa-worker`：在独立进程中运行 MaaCore，包括 worker 进程本身、持有它的客户端，以及设备和已安装文件的锁。由 `maa-daemon` 使用。
- `maa-core`：MaaCore 的安全 Rust 封装，提供 `Assistant`、错误类型和 callback 抽象。
- `maa-sys`：MaaCore 的原始 FFI bindings，只负责暴露 C API 和链接行为，不提供高层接口。
- `maa-types`：共享类型定义层，包含任务类型、客户端类型、消息类型、Option key 等可被 CLI 和封装层共同使用的枚举与基础类型。
- `maa-ffi-types`：最底层的 FFI primitive aliases，如 `AsstBool`、`AsstId`、`AsstSize` 等。
- `maa-ffi-string`：面向 MaaCore FFI 的字符串转换层，把 Rust 字符串安全地转成 `CString`。
- `maa-str-ext`：通用 UTF-8 / `OsStr` / `Path` 字符串工具 crate，属于基础工具层。
- `maa-atomic-fs`：单文件原子替换工具（同目录暂存、fsync 后 rename），供 CLI、安装器和 xtask 写入配置、缓存与发布元数据。
- `maa-snapshot`：按版本保存目录。更新时发布新版本并切换指针，正在使用的旧版本保留到不再使用为止，用于 MaaCore 和 MaaResource。
- `maa-task-params-v1`：处理 v1 配置的模板合并、条件参数和用户输入。`MAAValueTemplate::resolve()` 返回 `serde_json::Value`。
- `maa-json-ext` 提供 `object!` 和 `insert!` 声明式宏，支持 JSON 对象构造、字段转换和递归合并。
- `maa-question`：为 `init`、`cleanup`、`copilot`、`ssscopilot`、`migrate wpf` 和配置 v2 提供交互、默认值和预设答案。凭据输入单独使用 `rpassword`。
- `maa-task-params`：解析配置 v2 的任务参数模板，通过 `maa-question` 获取输入并求值，生成 JSON 参数对象。尚未接入 `maa-cli`。
- `maa-config`：解析 v2 的 profile 和任务文件，生成 `maa-daemon` 的 `DeviceSpec` 和 `RunPlan`。`crates/maa-cli/schemas/v2` 里的 JSON Schema 由它的类型生成，修改格式后运行 `UPDATE_SCHEMAS=1 cargo test -p maa-config schema` 更新。
- `maa-daemon`：为 config v2 执行任务，包括每台设备的队列、外部环境的启停、worker、运行状态和结果，以及上报。不读取配置文件。
- `maa-dirs`：路径定位层，负责配置目录、缓存目录、资源目录、MaaCore 库目录等平台相关路径逻辑。
- `maa-installer`：下载、解压、校验、安装等通用能力，主要服务于 CLI 的安装与更新流程。
- `maa-resource`：负责 Git 和 MirrorChyan 的 MaaResource 获取、校验、快照发布和回收。CLI 传入数据目录、缓存目录和来源，按需提供凭据，决定是否自动检查及更新失败时能否继续。`App` 持有 `Snapshot` 直到进程结束，保证运行中的资源不会被回收。
- `maa-version`：版本号与 manifest 解析、比较逻辑。
- `x-lib`：共享的环境变量、命令执行、日志分组和工作区路径工具。
- `x-build`：构建二进制并生成许可证到指定目录。
- `x-test`：运行测试、准备 MaaCore 环境及收集覆盖率；默认 workspace 测试通过 `--exclude x --exclude 'x-*'` 排除全部工具包，仍可用 `--package <包名>` 单独指定。
- `x-channel`：通过 SemVer 比较选择发布索引渠道。
- `x-package`：打包发布产物并生成版本清单。
- `x-tag`：为 Stable 或 Beta 推送下一个版本 tag。
- `x`：零依赖的启动器，将 `cargo x <command>` 转发到 `cargo run -p x-<command> -- ...`。GitHub Actions 中直接输出编译分组标记，各命令在入口调用 `x_lib::group::finish_prepare()` 结束该分组。

## 代码规范

- **格式化**：使用 nightly 版 `rustfmt` 格式化代码。提交前请运行 `cargo +nightly fmt` 保证格式一致。
- **质量检查**：使用 `cargo clippy` 检查代码质量。任何警告都会导致 CI 失败。不可避免的警告请用 `#[allow]` 或 `#[expect]` 注明原因。
- **Unsafe**：尽量避免 `unsafe`。如必须使用，请添加注释解释原因。
- **错误处理**：
  - `maa-cli` 使用 `anyhow`。
  - 其他组件使用 `thiserror` 或者自行编写错误类型来处理错误。
  - 避免 `unwrap` 和 `expect`，如必须使用请注释说明原因。
- **测试规范**：
  - 新代码应尽量编写测试，修复旧代码时请添加相关 bug 测试。
  - MaaCore FFI 功能可省略测试，但需本地实际运行验证。
  - 需网络或读写系统/用户文件的测试请用 `#[ignore]` 标记，避免在本地和沙盒环境运行。可用 `cargo test -- --ignored` 运行这些测试。
  - 项目用 `cargo llvm-cov` 生成测试覆盖率报告，并通过 `codecov` 跟踪。PR 会自动生成覆盖率报告，不建议本地运行。
- **依赖管理**：如需新增依赖，请优先考虑社区活跃、维护良好的库，并在 PR 说明中注明用途。

## 文档规范

- 命令及配置的新增或修改需同步更新文档。
- 文档以简体中文为主，英文为辅，其他语言（繁体、韩文、日文）尽量翻译，无法翻译时可用简体中文占位。
- 所有文档为 Markdown 格式，使用 [markdownlint-cli2](https://github.com/DavidAnson/markdownlint-cli2) 检查。
- 段落内不换行，每段仅一行，段落间空行分隔。非段落换行请用 `<br>`，不要用尾随空格。
