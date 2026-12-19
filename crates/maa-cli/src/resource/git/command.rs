use std::{
    path::Path,
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};
use maa_str_ext::ToUtf8String;

use super::{Remote, refspec, ssh_command, validate_branch};

fn command(remote: &Remote) -> Result<Command> {
    let mut cmd = Command::new("git");
    if let Some(ssh) = ssh_command(remote)? {
        cmd.env("GIT_SSH_COMMAND", ssh);
    }
    // Git can include credentials from a URL in diagnostics.
    cmd.stderr(Stdio::null());
    Ok(cmd)
}

fn default_branch(remote: &Remote) -> Result<String> {
    let out = command(remote)?
        .args(["ls-remote", "--symref", "--", remote.url(), "HEAD"])
        .output()?;
    ensure!(
        out.status.success(),
        "Failed to query the default resource branch"
    );
    out.stdout
        .to_utf8_string()?
        .lines()
        .find_map(|line| {
            line.strip_prefix("ref: refs/heads/")?
                .strip_suffix("\tHEAD")
                .map(str::to_owned)
        })
        .context("Remote HEAD does not name a branch")
}

pub(super) fn fetch(
    cache: &Path,
    remote: &Remote,
    branch: Option<&str>,
    shallow: bool,
) -> Result<String> {
    let branch = match branch {
        Some(branch) => branch.to_owned(),
        None => default_branch(remote)?,
    };
    validate_branch(&branch)?;
    let mut cmd = command(remote)?;
    cmd.arg("--git-dir")
        .arg(cache)
        .args(["fetch", "--no-tags", "--no-write-fetch-head"]);
    if shallow {
        cmd.arg("--depth=1");
    }
    let status = cmd
        .args(["--", remote.url(), &refspec(Some(&branch))])
        .status()?;
    ensure!(status.success(), "Git resource fetch failed ({status})");
    Ok(branch)
}
