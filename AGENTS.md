# Repository Guidelines

## Agent Checklist (Do This)

- Run `cargo +nightly fmt` first to normalize formatting.
- Run `cargo clippy` early to catch lint failures.
- Quick: `cargo test -p <crate>` for the edited crate(s).
- Local verification: `cargo x test` (build + tests).

## Architecture Overview (Understand This)

### Crate Map (Pick The Right Crate First)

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

**Application Layer:**

- `maa-cli`: CLI entry point, command routing, task orchestration, config handling, and installers. **Use when**: Adding commands, task presets, or installer logic.

**Core / FFI Layer:**

- `maa-worker`: Runs MaaCore in a separate process: the process itself, the client that owns it, and the locks on the device and the installed files. Used by `maa-daemon`. **Use when**: Changing how MaaCore is hosted outside the current process.
- `maa-core`: Safe wrapper over MaaCore. **Use when**: Changing `Assistant`, callback handling, MaaCore-facing error conversion, or other Rust-friendly MaaCore APIs.
- `maa-sys`: Raw MaaCore FFI bindings only. **Use when**: Adding new MaaCore API calls, updating signatures, or fixing linker / loader behavior. Keep `unsafe` here.
- `maa-types`: Shared enums/primitives (TaskType, ClientType, TouchMode, etc.). **Use when**: Adding new task types or MaaCore options.
- `maa-ffi-types`: Primitive FFI aliases (`AsstBool`, `AsstId`, `AsstSize`, ...). **Use when**: Adjusting low-level MaaCore ABI-facing types.
- `maa-ffi-string`: UTF-8 `CString` helpers for FFI. **Use when**: Passing Rust strings to MaaCore C API.

**Domain Layer:**

- `maa-dirs`: OS-specific path resolution with XDG support. **Use when**: Accessing config/cache/state/resource directories or finding the MaaCore library.
- `maa-installer`: Download/extract/verify with manifest support. Shares unchanged files with the installed version. **Use when**: Adding update sources or improving download reliability.
- `maa-resource`: Fetches MaaResource with Git or MirrorChyan and publishes it as snapshots, which stay on disk while they are in use. **Use when**: Changing how MaaResource is fetched, validated or selected.
- `maa-version`: Version manifest parsing and comparison. **Use when**: Handling version checks or update logic.
- `maa-json-ext` provides ordered JSON construction, field conversion and merging with `object!`, `insert!` and `MapOps`.
- `maa-question`: Typed questions and resolvers for CLI commands and config v2. **Use when**: Changing ordinary CLI prompts or answer resolution.
- `maa-task-params-v1`: Config v1 task parameter templates. **Use when**: Handling legacy inputs, `deps` conditions, and v1 template merging and resolution.
- `maa-task-params`: Config v2 task parameter templates. **Use when**: Parsing `input` and `if` or resolving v2 task parameters to JSON.
- `maa-config`: Config v2. Parses profiles and task files and turns them into the `DeviceSpec` and `RunPlan` of `maa-daemon`. The JSON Schemas in `crates/maa-cli/schemas/v2` are generated from its types; run `UPDATE_SCHEMAS=1 cargo test -p maa-config schema` after changing the format. **Use when**: Changing the format or evaluation of v2 config files.
- `maa-daemon`: Executes runs on devices for config v2: a queue for each device, the external environment, the worker, the state and results of runs, and reports. It never reads config files. **Use when**: Changing how runs are executed or how their progress and result are reported.

**Utils Layer:**

- `maa-str-ext`: UTF-8 conversion for `OsStr`/`Path`/bytes. **Use when**: Dealing with strings that might not be UTF-8. This is a generic utility crate, not a MaaCore-specific abstraction.
- `maa-atomic-fs`: Atomic single-file replacement (same-directory staging, fsync, rename). **Use when**: Writing or replacing a file that must never be left partially written, such as configs, caches, or release metadata.
- `maa-snapshot`: Versions of a directory that stay on disk while they are in use, with a pointer to the current one. Holds the installed MaaCore and MaaResource. **Use when**: Replacing files that running tasks or other processes may be reading.

**Tooling Layer:**

- `x-lib`: Shared environment, command, log grouping, and workspace path helpers.
- `x-build`: Build automation. **Use when**: Changing builds or license generation.
- `x-test`: Test automation. **Use when**: Changing workspace test orchestration.
- `x-channel`: Release index channel selection using SemVer. **Use when**: Changing channel promotion rules.
- `x-package`: Release artifact packaging and manifest generation. **Use when**: Changing release archives or manifests.
- `x-tag`: Pushes the next Stable or Beta version tag. **Use when**: Changing how maintainers create release tags.
- `x`: Dependency-free launcher for the xtask crates. **Use when**: Adjusting `cargo x ...` forwarding behavior.

## Critical Patterns

- **Paths**: Always use `maa-dirs` for directory resolution. Never hardcode paths like `/usr/local/share` or `C:\Program Files`. The crate handles platform differences and environment overrides (`MAA_CONFIG_DIR`, etc.).
- **FFI Boundary**: Keep `unsafe` confined to `maa-sys`. `maa-core` is the safe wrapper layer. Other crates should never call MaaCore directly.
- **Error Handling**: `maa-cli` uses `anyhow::Result` for application errors. Libraries use `thiserror` for structured errors. Never use `unwrap()` without a safety comment.
- **File Replacement**: Use `maa-atomic-fs` instead of `fs::write`/`File::create` when overwriting configs, caches, or other files that readers rely on. It does not lock or coordinate multiple files.
- **String Conversions**: Use `maa-str-ext` for `OsStr`/`Path` ↔ UTF-8, and `maa-ffi-string` for MaaCore FFI `CString` conversion. Handle non-UTF-8 gracefully.
- **String Formatting**: When using `format!` and related macros (`write!`, `log::info!`, `bail!`, etc.), always inline variables into `{}` placeholders. Example: use `format!("Error: {error}")` instead of `format!("Error: {}", error)`.

## Code Quality & Safety

- Formatting and linting are required; follow the checklist.
- Clippy warnings fail CI; use `#[allow]` or `#[expect]` with a short reason when unavoidable.
- Errors: `maa-cli` uses `anyhow`; libraries use `thiserror` or explicit error types.
- Avoid `unwrap`/`expect` and `unsafe`; if used, add a brief justification comment.

## Testing Rules

- All changes must be covered by tests，except FFI or external network access.
- Prefer unit tests with `#[test]`; add regression tests for bug fixes.
- Mark tests `#[ignore]` only when they require external network access or read/write system or user home directories.
- Tests using local `test_server` helpers or writing under `temp_dir()` are OK and should not be ignored.
- Run ignored tests explicitly with `cargo test -- --ignored` when needed.

## Documentation Rules

- Update docs when commands or config behavior changes.
- Primary language is Simplified Chinese; add English when practical.
- One paragraph per line; use `<br>` for line breaks only when needed; no trailing spaces.
- Markdown is linted by `markdownlint-cli2`.

## Contributing on Behalf of a Human (Follow This)

If you are an agent helping someone prepare a PR, follow [CONTRIBUTING.md](CONTRIBUTING.md). In particular:

- **Check for an agreed design first.** For a new feature, command, config option, config format change, or anything likely to exceed about 500 lines, confirm there is an issue where a maintainer agreed on the approach. If there is none, stop and tell your human to open one instead of implementing.
- **Stay in scope.** Implement only what the task needs. Do not add unrequested flags, subcommands, options or refactors. Report unrelated problems to your human instead of fixing them in the same PR.
- **Keep the diff lean.** No explanatory comment blocks, no speculative defensive code, no design notes or conversation summaries committed to the repo.
- **Follow existing patterns.** Look for how the codebase already solves a problem (tests included) before inventing a new mechanism.
- **Your human reviews before anything is published.** Do not open or push a PR until your human has read the whole diff. Never tick the self-review checkbox in the PR template for them; instead, tell them explicitly that ticking it is their own confirmation, and that maintainers may deprioritize or close AI-generated PRs that the author has not reviewed.
- **Write the PR description from the template.** Keep it short, fill in the AI assistance section honestly, and do not paste long generated summaries.
- **Do not ghost-write review replies.** Help your human understand review feedback; the reply on GitHub should be in their own words.

## MISC

- Use conventional commits: `feat: ...`, `fix: ...`, `refactor: ...`, `perf: ...`, `docs: ...`, `test: ...`, etc.
- For changes with no user-visible effect on maa-cli, add `[no changelog]` to both commit and PR titles, e.g. `refactor(core): simplify callback dispatch [no changelog]`. Keep using scopes for the affected modules, or omit the scope for cross-cutting changes. Breaking changes still appear in the changelog.
