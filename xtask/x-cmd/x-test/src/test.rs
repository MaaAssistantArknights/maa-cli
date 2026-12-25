//! Test automation for CI.

use std::{env, ffi::OsString, path::Path, thread, time::Duration};

use anyhow::{Context, Result};
use tempfile::TempDir;
use x_lib::{
    command::{CommandExt, EnvVars, cargo, rustup_up},
    group::Group,
};

use crate::{CoverageMode, TestOptions};

/// Coverage runs on nightly unless `MAA_LLVM_COV_NIGHTLY=false`, e.g. in the Nix dev shell.
fn llvm_cov_args(nightly: bool) -> &'static [&'static str] {
    if nightly {
        &["+nightly", "llvm-cov"]
    } else {
        &["llvm-cov"]
    }
}

/// Repeats an operation that uses the network if it fails, up to three attempts in total.
fn retry(delay: Duration, mut operation: impl FnMut() -> Result<()>) -> Result<()> {
    for _ in 0..2 {
        match operation() {
            Ok(()) => return Ok(()),
            Err(error) => eprintln!("{error:#}\nTrying again in {delay:?}"),
        }
        thread::sleep(delay);
    }
    operation()
}

/// Run tests with optional core installation and coverage.
pub fn run_tests(opts: TestOptions) -> Result<()> {
    let coverage = opts.coverage.unwrap_or(CoverageMode::None);
    // Build environment variables map
    let mut env_vars = EnvVars::new();
    let test_root = TempDir::new().context("Failed to create isolated test directory")?;

    Group::new("Setup Environment Variables").run(|| {
        let config_dir = x_lib::workspace::root().join("crates/maa-cli/config_examples");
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
    let llvm_cov_args = llvm_cov_args(x_lib::env::read_or("MAA_LLVM_COV_NIGHTLY", true)?);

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

    if opts.install_core {
        Group::new("Install MaaCore").run(|| {
            let mut cmd = cargo();
            if coverage.coverage_run() {
                cmd.args(llvm_cov_args);
                cmd.arg("--no-report");
            }
            cmd.args(["run", "--package", "maa-cli", "--"]);
            // MaaCore may already be installed if a later download has failed.
            cmd.args(["install", "--force", "beta"]);
            cmd.env_vars(&env_vars);
            retry(Duration::from_secs(10), || cmd.run()).context("Failed to install MaaCore")
        })?;
    }

    if opts.no_core_tests {
        Group::new("Skip Core Test").run(|| {
            env_vars.push("SKIP_CORE_TEST", "true".to_owned());
        });
    } else {
        Group::new("Find MaaCore").run(|| -> Result<()> {
            let core_dir = maa_dirs::find_library()
                .ok_or_else(|| anyhow::anyhow!("Failed to find MaaCore"))?;
            env_vars.push("MAA_CORE_DIR", core_dir.display().to_string());
            if opts.runtime_library_path {
                push_runtime_library_path(&mut env_vars, &core_dir)?;
            }
            Ok(())
        })?;
    }

    if opts.clippy {
        // Build first if we run clippy
        Group::new("Build").run(|| {
            let mut cmd = cargo();
            cmd.args(["build", "--locked"]);
            cmd.args(&package_flags);
            if !opts.no_all_features {
                cmd.arg("--all-features");
            }
            cmd.env_vars(&env_vars);
            cmd.run()
        })?;

        Group::new("Clippy").run(|| {
            let mut cmd = cargo();
            cmd.args(["clippy", "--all-targets"]);
            cmd.args(&package_flags);
            if !opts.no_all_features {
                cmd.arg("--all-features");
            }
            cmd.args(["--", "-D", "warnings"]);
            cmd.env_vars(&env_vars);
            cmd.run()
        })?;
    }

    // Run tests
    Group::new("Tests").run(|| {
        let mut cmd = cargo();
        if coverage.coverage_test() {
            cmd.args(llvm_cov_args);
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
                .args(llvm_cov_args)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_until_success_or_third_failure() {
        for (failures, attempts, succeeds) in [(0, 1, true), (2, 3, true), (3, 3, false)] {
            let mut count = 0;
            let result = retry(Duration::ZERO, || {
                count += 1;
                anyhow::ensure!(count > failures, "attempt {count} failed");
                Ok(())
            });
            assert_eq!((count, result.is_ok()), (attempts, succeeds));
        }
    }

    #[test]
    fn llvm_cov_uses_nightly_unless_disabled() {
        assert_eq!(llvm_cov_args(true), ["+nightly", "llvm-cov"]);
        assert_eq!(llvm_cov_args(false), ["llvm-cov"]);
    }
}
