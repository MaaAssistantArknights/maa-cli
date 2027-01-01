//! Fetching with the system Git executable.

use std::{
    path::Path,
    process::{Command, Stdio},
};

use super::{Error, FETCHED};

pub(super) fn fetch(
    cache: &Path,
    url: &str,
    refspec: &str,
    ssh_command: Option<String>,
) -> Result<gix::ObjectId, Error> {
    let mut command = Command::new("git");
    command.arg("--git-dir").arg(cache).args([
        "fetch",
        "--porcelain",
        "--verbose",
        "--no-write-fetch-head",
        "--depth=1",
        "--no-tags",
        "--no-auto-gc",
        "--",
        url,
        refspec,
    ]);
    if let Some(ssh) = ssh_command {
        command.env("GIT_SSH_COMMAND", ssh);
    }
    let output = command
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
        .map_err(Error::Execute)?;
    if !output.status.success() {
        return Err(Error::Git(output.status));
    }
    parse_oid(&output.stdout)
}

fn parse_oid(output: &[u8]) -> Result<gix::ObjectId, Error> {
    // --porcelain prints "<flag> <old> <new> <ref>". A fast-forward flag is a space.
    std::str::from_utf8(output)
        .map_err(|_| Error::MissingId)?
        .lines()
        .find_map(|line| {
            let (_, rest) = line.get(2..)?.split_once(' ')?;
            let (id, name) = rest.split_once(' ')?;
            (name == FETCHED).then_some(id)
        })
        .and_then(|id| id.parse().ok())
        .ok_or(Error::MissingId)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn porcelain_uses_the_new_id_for_the_requested_ref() {
        let old = "1".repeat(40);
        let new = "2".repeat(40);
        let other = format!("* {new} {old} refs/heads/other\n");
        assert!(parse_oid(other.as_bytes()).is_err());
        for flag in [' ', '+', '*', '='] {
            let output = format!("{other}{flag} {old} {new} {FETCHED}\n");
            assert_eq!(parse_oid(output.as_bytes()).unwrap().to_string(), new);
        }
    }
}
