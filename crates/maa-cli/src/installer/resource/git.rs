//! MaaResource from a Git repository.

use std::{fs, path::Path, process::Command};

use anyhow::{Context, Result, bail, ensure};
use gix::{Tree, bstr::ByteSlice, objs::tree::EntryKind};
use log::debug;
use maa_installer::reuse;
use maa_str_ext::ToUtf8String;

use super::{Store, Version};
use crate::{
    config::cli::{
        resource::{Certificate, GitBackend, GitConfig, Remote},
        secret::Secret,
    },
    context::AppContext,
};

mod builtin;

/// The reference in the cache that points to the fetched commit.
const FETCHED: &str = "refs/maa/resource";

pub(super) fn update(cx: &AppContext, config: &GitConfig, store: &Store) -> Result<()> {
    let writer = store.lock()?;
    let cache = cx.dirs().cache().join("MaaResource.git");
    if !cache.exists() {
        gix::init_bare(&cache).context("Failed to create the cache of the resource repository")?;
    }
    fetch(config, &cache).context("Failed to fetch the resource repository")?;

    let repository = gix::open(&cache)?;
    let resource = repository
        .find_reference(FETCHED)?
        .peel_to_commit()?
        .tree()?
        .lookup_entry_by_path("resource")?
        .context("The resource repository has no directory `resource`")?
        .object()?
        .peel_to_tree()?;
    let version = resource.id.to_string();
    let current = writer.current()?;
    if let Some((Version::Git(installed), _)) = &current
        && *installed == version
    {
        debug!("The resources are up to date");
        return Ok(writer.confirm()?);
    }

    let staging = writer.stage()?;
    let previous = current.map(|(_, path)| path.join("resource"));
    export(
        &resource,
        &staging.path().join("resource"),
        previous.as_deref(),
    )
    .context("Failed to write the resources")?;
    Ok(writer.publish(staging, Version::Git(version))?)
}

/// Fetches the latest commit of the configured branch, or of the default branch, to [`FETCHED`].
fn fetch(config: &GitConfig, cache: &Path) -> Result<()> {
    let remote = &config.remote;
    let source = match remote.branch() {
        Some(branch) => format!("refs/heads/{branch}"),
        None => "HEAD".to_owned(),
    };
    let refspec = format!("+{source}:{FETCHED}");
    let ssh_command = ssh_command(remote)?;

    match config.backend {
        GitBackend::Git => {
            let mut command = Command::new("git");
            command.arg("--git-dir").arg(cache).args([
                "fetch",
                "--depth=1",
                "--no-tags",
                remote.url(),
                &refspec,
            ]);
            if let Some(ssh_command) = &ssh_command {
                command.env("GIT_SSH_COMMAND", ssh_command);
            }
            match command.status() {
                Ok(status) => ensure!(status.success(), "git failed ({status})"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    log::warn!("Git is not installed, using the built-in implementation");
                    builtin::fetch(remote.url(), &refspec, ssh_command, cache)?;
                }
                Err(e) => {
                    return Err(e)
                        .context("Failed to execute git, please check your `git` installation");
                }
            }
        }
        GitBackend::Gix => builtin::fetch(remote.url(), &refspec, ssh_command, cache)?,
    }
    Ok(())
}

/// Returns the command that Git runs instead of `ssh`, or `None` if `ssh` needs no options.
fn ssh_command(remote: &Remote) -> Result<Option<String>> {
    match remote.certificate() {
        // HTTPS does not use the key.
        _ if remote.url().starts_with("http") => Ok(None),
        None | Some(Certificate::SshAgent) => Ok(None),
        Some(Certificate::SshKey { path, passphrase }) => {
            ensure!(
                matches!(passphrase, Secret::None | Secret::Prompt),
                "The passphrase of an SSH key cannot be configured, please use ssh-agent instead"
            );
            let path = maa_dirs::expand_tilde(path).to_utf8_string()?;
            Ok(Some(format!("ssh -i '{path}'")))
        }
    }
}

/// Creates the directory `dest` with the files of `tree`.
///
/// Files that have the same content in the directory `previous` are not written again.
fn export(tree: &Tree<'_>, dest: &Path, previous: Option<&Path>) -> Result<()> {
    fs::create_dir(dest)?;
    for entry in tree.iter() {
        let entry = entry?;
        // Rejects names like `..`, which would refer to a file outside of `dest`.
        let name = gix::validate::path::component(entry.filename(), None, Default::default())?;
        let name = name.to_str()?;
        let path = dest.join(name);
        let previous = previous.map(|previous| previous.join(name));
        match entry.kind() {
            EntryKind::Tree => export(&entry.object()?.into_tree(), &path, previous.as_deref())?,
            EntryKind::Blob | EntryKind::BlobExecutable => {
                reuse::write(&path, &entry.object()?.data, previous.as_deref())
                    .with_context(|| format!("Failed to write {}", path.display()))?;
            }
            EntryKind::Link | EntryKind::Commit => {
                bail!("Symbolic links and submodules are not supported: {name}")
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::installer::resource::{installed, update};

    fn git(repo: &Path, args: &[&str]) {
        let output = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "user.name=Test"])
            .args(["-c", "user.email=test@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn commit(repo: &Path, file: &str, content: &str) {
        let path = repo.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        git(repo, &["add", "."]);
        git(repo, &["commit", "-m", content]);
    }

    /// Creates a repository on the branch `main` with `resource/a` and `resource/dir/b`.
    fn init(root: &Path) {
        let repo = root.join("repo");
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(root.join("config")).unwrap();
        git(&repo, &["init", "-b", "main"]);
        commit(&repo, "resource/a", "a1");
        commit(&repo, "resource/dir/b", "b1");
    }

    fn context(root: &Path, options: &str) -> AppContext {
        let repo = root.join("repo");
        let config = format!(
            "[resource.source]\ntype = 'git'\nurl = '{}'\n",
            repo.display()
        );
        fs::write(root.join("config/cli.toml"), config + options).unwrap();
        AppContext::for_test_at(root)
    }

    fn read(cx: &AppContext, file: &str) -> Option<String> {
        let resource = installed(cx).unwrap()?;
        fs::read_to_string(resource.root().join("resource").join(file)).ok()
    }

    async fn check_updates(options: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        init(tmp.path());
        let cx = &context(tmp.path(), options);
        assert!(installed(cx).unwrap().is_none());
        update(cx, false).await.unwrap();
        assert_eq!(read(cx, "a").as_deref(), Some("a1"));

        // Other processes keep using the old version.
        let old = installed(cx).unwrap().unwrap();
        commit(&repo, "resource/a", "a2");
        fs::remove_file(repo.join("resource/dir/b")).unwrap();
        commit(&repo, "resource/c", "c1");
        update(cx, false).await.unwrap();
        assert_eq!(read(cx, "a").as_deref(), Some("a2"));
        assert_eq!(read(cx, "c").as_deref(), Some("c1"));
        assert_eq!(read(cx, "dir/b"), None);
        assert_eq!(fs::read(old.root().join("resource/a")).unwrap(), b"a1");
        assert_eq!(fs::read(old.root().join("resource/dir/b")).unwrap(), b"b1");

        // Commits that do not change the resources keep the version.
        let current = installed(cx).unwrap().unwrap().root().to_owned();
        commit(&repo, "README.md", "readme");
        update(cx, false).await.unwrap();
        assert_eq!(installed(cx).unwrap().unwrap().root(), current);

        // The history may be rewritten.
        git(&repo, &["reset", "--hard", "HEAD~3"]);
        update(cx, false).await.unwrap();
        assert_eq!(read(cx, "a").as_deref(), Some("a1"));

        // The cache may be deleted.
        fs::remove_dir_all(cx.dirs().cache()).unwrap();
        commit(&repo, "resource/a", "a3");
        update(cx, false).await.unwrap();
        assert_eq!(read(cx, "a").as_deref(), Some("a3"));

        // A configured branch replaces the default branch, also if it does not exist.
        git(&repo, &["switch", "-c", "other"]);
        commit(&repo, "resource/a", "other");
        git(&repo, &["switch", "main"]);
        let cx = &context(tmp.path(), &format!("branch = 'other'\n{options}"));
        update(cx, false).await.unwrap();
        assert_eq!(read(cx, "a").as_deref(), Some("other"));
        let cx = &context(tmp.path(), &format!("branch = 'missing'\n{options}"));
        assert!(update(cx, false).await.is_err());
        assert_eq!(read(cx, "a").as_deref(), Some("other"));
    }

    #[tokio::test]
    async fn updates_with_git() {
        check_updates("backend = 'git'").await;
    }

    #[tokio::test]
    async fn updates_with_gix() {
        check_updates("backend = 'gix'").await;
    }

    #[tokio::test]
    async fn resources_of_older_versions_are_used_until_the_first_update() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        let cx = &context(tmp.path(), "");
        let legacy = cx.dirs().maa_resource().join("resource");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("a"), "legacy").unwrap();
        assert_eq!(read(cx, "a").as_deref(), Some("legacy"));
        update(cx, false).await.unwrap();
        assert_eq!(read(cx, "a").as_deref(), Some("a1"));
        assert_eq!(fs::read(legacy.join("a")).unwrap(), b"legacy");
    }

    #[tokio::test]
    async fn failures_can_be_downgraded_to_warnings() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("config")).unwrap();
        for (warn, succeeds) in [(false, false), (true, true)] {
            let cx = context(
                tmp.path(),
                &format!("[resource]\nauto_update = true\nwarn_on_update_failure = {warn}"),
            );
            assert_eq!(update(&cx, true).await.is_ok(), succeeds);
        }
    }

    #[tokio::test]
    async fn links_are_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        let repo = tmp.path().join("repo");
        let repository = gix::open(&repo).unwrap();
        let id = repository.write_blob("a").unwrap();
        let entry = format!("120000,{id},resource/link");
        git(&repo, &["update-index", "--add", "--cacheinfo", &entry]);
        git(&repo, &["commit", "-m", "link"]);
        let error = update(&context(tmp.path(), ""), false).await.unwrap_err();
        assert!(
            format!("{error:#}").contains("not supported: link"),
            "{error:#}"
        );
    }

    #[test]
    fn ssh_options() {
        let command = |options: &str| ssh_command(&toml::from_str(options).unwrap());
        const URL: &str = "url = 'git@example.com:repo.git'\n";
        const KEY: &str = "ssh_key = 'my key'\n";
        assert_eq!(command(URL).unwrap(), None);
        assert_eq!(
            command(&format!("{URL}use_ssh_agent = true")).unwrap(),
            None
        );
        for passphrase in ["", "passphrase = true"] {
            assert_eq!(
                command(&format!("{URL}{KEY}{passphrase}"))
                    .unwrap()
                    .as_deref(),
                Some("ssh -i 'my key'")
            );
        }
        let passphrase = "passphrase = 'secret'";
        let error = command(&format!("{URL}{KEY}{passphrase}")).unwrap_err();
        assert!(error.to_string().contains("ssh-agent"));
        // The default URL uses HTTPS.
        assert_eq!(command(&format!("{KEY}{passphrase}")).unwrap(), None);
    }
}
