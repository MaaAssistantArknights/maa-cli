//! Test automation for CI.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};
use tempfile::TempDir;
use x_lib::{
    command::{CommandExt, EnvVars, cargo, rustup_up},
    group::Group,
};

use crate::{CoverageMode, TestOptions};

const LLVM_COV_ARGS: &[&str] = &["+nightly", "llvm-cov"];

/// Run tests with optional core installation and coverage.
pub fn run_tests(opts: TestOptions) -> Result<()> {
    let coverage = opts.coverage.unwrap_or(CoverageMode::None);
    // Build environment variables map
    let mut env_vars = EnvVars::new();
    let test_root = TempDir::new().context("Failed to create isolated test directory")?;

    Group::new("Setup Environment Variables").run(|| {
        let config_dir = x_lib::workspace::root().join("examples");
        env_vars.push("MAA_CONFIG_DIR", config_dir.display().to_string());
        env_vars.push(
            "MAA_CACHE_DIR",
            test_root.path().join("cache").display().to_string(),
        );
        env_vars.push(
            "MAA_STATE_DIR",
            test_root.path().join("state").display().to_string(),
        );
        env_vars.push("MAA_EXTRA_SHARE_NAME", "maa-test".to_string());
    });

    let package_flags = opts.package_flags();

    if env::var_os("CI").is_some() {
        Group::new("Update Stable Toolchain")
            .run(|| rustup_up("stable").run().context("Failed to update Rust"))?;
    }

    if coverage.report() && env::var_os("CI").is_some() {
        Group::new("Install Nightly Toolchain").run(|| {
            rustup_up("nightly")
                .args(["--profile=minimal", "-cllvm-tools"])
                .run()
                .context("Failed to install nightly")
        })?;
    }

    // The program and its first arguments instead of a `Command`, which cannot be cloned, because
    // maa-cli runs twice: to install MaaCore and to find it.
    let mut maa = None;
    if opts.package.is_none() && !coverage.coverage_test() {
        Group::new("Build Tests").run(|| {
            let mut cmd = cargo();
            cmd.args(["test", "--locked", "--no-run"]);
            cmd.args(&package_flags);
            cmd.args(opts.test_args.iter().take_while(|arg| *arg != "--"));
            cmd.env_vars(&env_vars);
            cmd.run().context("Failed to build the tests")
        })?;
        // This also builds `maa`, which `cargo run` would build again with other features.
        let name = format!("maa{}", env::consts::EXE_SUFFIX);
        let program = env::current_exe()?.with_file_name(name);
        maa = Some((program.into_os_string(), vec![]));
    }
    let (program, args) = maa.unwrap_or_else(|| {
        let mut args = vec![];
        if coverage.coverage_run() {
            args.extend(LLVM_COV_ARGS);
            args.push("--no-report");
        }
        args.extend(["run", "--package", "maa-cli", "--"]);
        ("cargo".into(), args)
    });

    if opts.install_core {
        Group::new("Install MaaCore").run(|| {
            let mut cmd = Command::new(&program);
            cmd.args(&args).args(["install", "beta"]);
            cmd.env_vars(&env_vars);
            cmd.run().context("Failed to install MaaCore")
        })?;
    }

    if opts.no_core_tests {
        Group::new("Skip Core Test").run(|| {
            env_vars.push("SKIP_CORE_TEST", "true".to_owned());
        });
    } else {
        Group::new("Find MaaCore").run(|| -> Result<()> {
            let mut cmd = Command::new(&program);
            cmd.args(&args).args(["dir", "library"]);
            cmd.env_vars(&env_vars);
            let output = cmd.stderr(Stdio::inherit()).output()?;
            ensure!(output.status.success(), "Failed to find MaaCore");
            let core_dir = PathBuf::from(String::from_utf8(output.stdout)?.trim_end());
            env_vars.push("MAA_CORE_DIR", core_dir.display().to_string());
            if opts.runtime_library_path {
                push_runtime_library_path(&mut env_vars, &core_dir)?;
            }
            Ok(())
        })?;
    }

    if opts.clippy {
        Group::new("Clippy").run(|| {
            let mut cmd = cargo();
            cmd.args(["clippy", "--locked", "--all-targets"]);
            cmd.args(&package_flags);
            if !opts.no_all_features {
                cmd.arg("--all-features");
            }
            cmd.args(["--", "-D", "warnings"]);
            // The additional lints of the workspace are only hints.
            cmd.args(["-A", "clippy::pedantic"]);
            cmd.args(["-A", "clippy::undocumented_unsafe_blocks"]);
            cmd.env_vars(&env_vars);
            cmd.run()
        })?;
    }

    // Run tests
    Group::new("Tests").run(|| {
        let mut cmd = cargo();
        if coverage.coverage_test() {
            cmd.args(LLVM_COV_ARGS);
            cmd.arg("--no-report");
        }
        cmd.args(["test", "--locked", "--no-fail-fast"]);
        cmd.args(&package_flags);
        cmd.args(&opts.test_args);
        if !opts.no_ignored_tests {
            if !opts.test_args.iter().any(|arg| arg == "--") {
                cmd.arg("--");
            }
            cmd.arg("--include-ignored");
        }
        cmd.env_vars(&env_vars);
        cmd.run().context("Failed to run cargo test")
    })?;

    // Collect coverage data
    if coverage.report() {
        Group::new("Coverage").run(|| {
            cargo()
                .args(LLVM_COV_ARGS)
                .args(["report", "--codecov", "--output-path", "codecov.json"])
                .run()
        })?;
    }
    Ok(())
}

fn push_runtime_library_path(env_vars: &mut EnvVars<'_>, core_dir: &Path) -> Result<()> {
    let value = join_runtime_library_path(
        core_dir,
        #[cfg(target_os = "windows")]
        env::var_os("PATH"),
        #[cfg(target_os = "linux")]
        env::var_os("LD_LIBRARY_PATH"),
        #[cfg(target_os = "macos")]
        env::var_os("DYLD_LIBRARY_PATH"),
    )?;

    #[cfg(target_os = "windows")]
    env_vars.push("PATH", value);
    #[cfg(target_os = "linux")]
    env_vars.push("LD_LIBRARY_PATH", value);
    #[cfg(target_os = "macos")]
    env_vars.push("DYLD_LIBRARY_PATH", value);

    Ok(())
}

fn join_runtime_library_path(core_dir: &Path, current: Option<OsString>) -> Result<String> {
    let mut paths = vec![core_dir.to_path_buf()];
    if let Some(current) = current {
        paths.extend(env::split_paths(&current));
    }

    let joined = env::join_paths(paths).context("Failed to join runtime library path")?;
    Ok(joined.to_string_lossy().into_owned())
}
