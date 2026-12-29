//! MaaResource from a Git repository.

use std::{fs, path::Path, process::Command};

use anyhow::{Context, Result, bail, ensure};
use gix::{Tree, bstr::ByteSlice, objs::tree::EntryKind};
use log::debug;
use maa_config::cli::{
    resource::{Certificate, GitBackend, GitConfig, Remote},
    secret::Secret,
};
use maa_installer::index::{FileId, Index, RESOURCE, relative_path};
use maa_str_ext::ToUtf8String;

use super::{Sources, Store, Version};
use crate::context::AppContext;

mod builtin;

/// The reference in the cache that points to the fetched commit.
const FETCHED: &str = "refs/maa/resource";

pub(super) fn index(cache: &Path, root: &Path, id: &str) -> Option<Index> {
    let repo = gix::open(cache).ok()?;
    let tree = repo.find_tree(id.parse::<gix::ObjectId>().ok()?).ok()?;
    let dir = root.join(RESOURCE);
    let mut index = Index::new();
    for entry in tree.traverse().breadthfirst.files().ok()? {
        if entry.mode.is_blob() {
            index.insert(
                FileId::Resource(entry.oid),
                dir.join(relative_path(entry.filepath.as_bytes())?),
            );
        }
    }
    Some(index)
}

pub(super) fn update(cx: &AppContext, config: &GitConfig, store: &Store) -> Result<()> {
    let writer = store.lock()?;
    let cache = cx.dirs().cache().join(super::GIT_CACHE);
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
    let core = super::core_snapshot(cx.dirs());
    let sources = super::sources(cx.dirs(), current, core.as_ref());
    export(&resource, &staging.path().join("resource"), &sources)
        .context("Failed to write the resources")?;
    Ok(writer.publish(staging, Version::Git(version))?)
}

/// Keep the fetched objects for the next incremental resource update.
pub(crate) fn gc(dirs: &maa_dirs::Dirs, cache: &Path) -> Result<()> {
    if !cache.symlink_metadata()?.is_dir() {
        return Ok(());
    }
    // Keep maintenance under the same lock as fetch, including when Git would detach.
    let _writer = super::store(dirs).lock()?;
    match Command::new("git")
        .arg("--git-dir")
        .arg(cache)
        .args(["-c", "gc.autoDetach=false", "gc", "--auto"])
        .status()
    {
        Ok(status) if !status.success() => bail!("git gc --auto failed ({status})"),
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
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
                matches!(passphrase, Secret::Prompt(_)),
                "The passphrase of an SSH key cannot be configured, please use ssh-agent instead"
            );
            let path = maa_dirs::expand_tilde(path).to_utf8_string()?;
            Ok(Some(format!("ssh -i '{path}'")))
        }
    }
}

/// Creates the directory `dest` with the files of `tree`.
fn export(tree: &Tree<'_>, dest: &Path, sources: &Sources) -> Result<()> {
    fs::create_dir(dest)?;
    for entry in tree.iter() {
        let entry = entry?;
        // Rejects names like `..`, which would refer to a file outside of `dest`.
        let name = gix::validate::path::component(entry.filename(), None, Default::default())?;
        let name = name.to_str()?;
        let path = dest.join(name);
        match entry.kind() {
            EntryKind::Tree => export(&entry.object()?.into_tree(), &path, sources)?,
            EntryKind::Blob | EntryKind::BlobExecutable => {
                sources
                    .write_blob(&path, FileId::Resource(entry.object_id()), None, || {
                        Ok(entry.object().map_err(std::io::Error::other)?.detach().data)
                    })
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
        let resource = installed(cx.dirs()).unwrap()?;
        fs::read_to_string(resource.path().join("resource").join(file)).ok()
    }

    async fn check_updates(options: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        init(tmp.path());
        let cx = &context(tmp.path(), options);
        assert!(installed(cx.dirs()).unwrap().is_none());
        update(cx, false).await.unwrap();
        assert_eq!(read(cx, "a").as_deref(), Some("a1"));

        // Other processes keep using the old version.
        let (version, old) = super::super::store(cx.dirs()).current().unwrap().unwrap();
        assert!(!old.path().join("files.index").exists());
        let index = version.index(cx.dirs(), old.path()).unwrap();
        assert_eq!(index.len(), 2);
        assert!(
            index
                .values()
                .any(|path| path == &old.path().join("resource/dir/b"))
        );
        commit(&repo, "resource/a", "a2");
        fs::remove_file(repo.join("resource/dir/b")).unwrap();
        commit(&repo, "resource/c", "c1");
        update(cx, false).await.unwrap();
        assert_eq!(read(cx, "a").as_deref(), Some("a2"));
        assert_eq!(read(cx, "c").as_deref(), Some("c1"));
        assert_eq!(read(cx, "dir/b"), None);
        assert_eq!(fs::read(old.path().join("resource/a")).unwrap(), b"a1");
        assert_eq!(fs::read(old.path().join("resource/dir/b")).unwrap(), b"b1");

        // Commits that do not change the resources keep the version.
        let current = installed(cx.dirs()).unwrap().unwrap().path().to_owned();
        commit(&repo, "README.md", "readme");
        update(cx, false).await.unwrap();
        assert_eq!(installed(cx.dirs()).unwrap().unwrap().path(), current);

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
