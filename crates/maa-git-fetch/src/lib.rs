//! Fetch a commit into a shallow bare repository.

#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

mod builtin;
mod system;

use std::{io, path::Path, process::ExitStatus, sync::atomic::AtomicBool};

#[cfg(target_os = "android")]
pub use builtin::android_tls;
use maa_str_ext::ToUtf8String;

// Keep the existing ref so an upgraded cache does not retain a stale second tip.
const FETCHED: &str = "refs/maa/resource";

/// Transport used to fetch a commit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backend {
    /// Run the system Git executable (2.41 or later).
    Git,
    /// Use gix directly.
    Gix,
}

/// Remote repository and the branch to fetch.
pub struct Remote<'a> {
    pub url: &'a str,
    /// A short branch name, or `None` for the remote's HEAD.
    pub branch: Option<&'a str>,
    /// An expanded private key path. Without a key, SSH uses its usual settings.
    pub ssh_key: Option<&'a Path>,
}

impl Remote<'_> {
    fn ssh_command(&self) -> Result<Option<String>, Error> {
        let Some(key) = self.ssh_key else {
            return Ok(None);
        };
        if self.url.starts_with("https://") || self.url.starts_with("http://") {
            return Ok(None);
        }
        let key = key.to_utf8_string()?;
        Ok(Some(format!(
            "ssh -i {}",
            gix::quote::single(key.as_str().into())
        )))
    }
}

/// Fetches a single commit without tags into a bare repository, creating it when absent.
///
/// The built-in backend observes `interrupt` during transfer. System Git handles signals itself.
/// Returns the commit reported by this fetch, even if a later fetch moves the cache ref.
///
/// # Errors
///
/// Returns an error if the repository cannot be opened or initialized, the fetch fails,
/// or the requested branch cannot be resolved to a commit.
pub fn fetch(
    cache: &Path,
    remote: &Remote<'_>,
    backend: Backend,
    interrupt: &AtomicBool,
) -> Result<(gix::Repository, gix::ObjectId), Error> {
    let source = match remote.branch {
        Some(branch) => {
            let name = format!("refs/heads/{branch}");
            gix::validate::reference::branch_name(name.as_str().into())?;
            name
        }
        None => "HEAD".to_owned(),
    };
    let refspec = format!("+{source}:{FETCHED}");
    let ssh = remote.ssh_command()?;
    let mut repository = if cache.try_exists().map_err(Error::Cache)? {
        gix::open(cache)?
    } else {
        gix::init_bare(cache)?
    };
    if !repository.is_bare() {
        return Err(Error::NotBare);
    }

    let id = match backend {
        Backend::Gix => builtin::fetch(&mut repository, remote.url, &refspec, ssh, interrupt)?,
        Backend::Git => system::fetch(cache, remote.url, &refspec, ssh)?,
    };
    let commit = repository.find_object(id)?.peel_to_commit()?.id;
    Ok((repository, commit))
}

/// Errors reported when preparing or fetching a repository.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Failed to access the Git cache")]
    Cache(#[source] io::Error),
    #[error("The Git cache is not a bare repository")]
    NotBare,
    #[error("Invalid Git branch")]
    Branch(#[from] gix::validate::reference::name::Error),
    #[error("Invalid SSH key path")]
    Key(#[from] maa_str_ext::Error),
    #[error("Failed to execute system Git (requires Git 2.41 or later)")]
    Execute(#[source] io::Error),
    #[error("git fetch failed ({0})")]
    Git(ExitStatus),
    #[error("git fetch did not report the requested object ID")]
    MissingId,
    #[error(transparent)]
    Gix(#[from] gix::Error),
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn fetches_only_the_requested_tip_without_tags() {
        let root = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let output = Command::new("git")
                .current_dir(root.path())
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                ])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "-b", "main"]);
        git(&["commit", "--allow-empty", "-m", "first"]);
        let first = git(&["rev-parse", "HEAD"]);
        git(&["branch", "other"]);
        git(&["commit", "--allow-empty", "-m", "second"]);
        let second = git(&["rev-parse", "HEAD"]);
        git(&["tag", "skip"]);

        let interrupt = AtomicBool::new(false);
        for backend in [Backend::Git, Backend::Gix] {
            let cache = root.path().join(format!("{backend:?}.git"));
            let mut remote = Remote {
                url: root.path().to_str().unwrap(),
                branch: None,
                ssh_key: None,
            };
            if backend == Backend::Gix {
                let cancelled = AtomicBool::new(true);
                assert!(fetch(&cache, &remote, backend, &cancelled).is_err());
                assert!(!cache.join("shallow.lock").exists());
            }
            let (repo, id) = fetch(&cache, &remote, backend, &interrupt).unwrap();
            assert_eq!(id.to_string(), second);
            assert!(repo.is_bare());
            assert!(repo.is_shallow().unwrap());
            assert!(repo.find_reference("refs/tags/skip").is_err());
            assert!(
                repo.find_commit(first.parse::<gix::ObjectId>().unwrap())
                    .is_err()
            );
            drop(repo);
            assert_eq!(fetch(&cache, &remote, backend, &interrupt).unwrap().1, id);

            remote.branch = Some("other");
            let (repo, id) = fetch(&cache, &remote, backend, &interrupt).unwrap();
            assert_eq!(id.to_string(), first);
            assert_eq!(
                repo.find_commit(id).unwrap().message_raw().unwrap(),
                "first\n"
            );
            drop(repo);

            // Both commits are now cached. A concurrent ref update may be rejected by
            // Git, but a successful fetch must always report its own branch's tip.
            let start = std::sync::Barrier::new(2);
            let run = |branch, expected: &str| {
                let request = Remote { branch, ..remote };
                start.wait();
                let result = fetch(&cache, &request, backend, &interrupt);
                if let Ok((_, id)) = &result {
                    assert_eq!(id.to_string(), expected);
                }
                result.is_ok()
            };
            std::thread::scope(|threads| {
                let other = threads.spawn(|| run(Some("other"), &first));
                let main = run(None, &second);
                assert!(other.join().unwrap() || main);
            });

            remote.branch = Some("missing");
            let error = fetch(&cache, &remote, backend, &interrupt).unwrap_err();
            assert!(matches!(
                (backend, error),
                (Backend::Git, Error::Git(_)) | (Backend::Gix, Error::Gix(_))
            ));
        }
    }

    #[test]
    fn ssh_key_is_one_shell_argument_and_ignored_for_https() {
        let mut remote = Remote {
            url: "git@example.com:repo.git",
            branch: None,
            ssh_key: Some(Path::new("my key's name")),
        };
        assert_eq!(
            remote.ssh_command().unwrap().as_deref(),
            Some(r"ssh -i 'my key'\''s name'")
        );
        remote.url = "https://example.com/repo.git";
        assert_eq!(remote.ssh_command().unwrap(), None);
    }
}
