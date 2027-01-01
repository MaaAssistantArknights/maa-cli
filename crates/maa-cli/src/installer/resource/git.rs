//! MaaResource from a Git repository.

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result, bail, ensure};
use gix::{Tree, bstr::ByteSlice, objs::tree::EntryKind};
use log::debug;
use maa_config::cli::{
    resource::{Certificate, GitBackend, GitConfig, Remote},
    secret::Secret,
};
use maa_git_fetch::Backend;
use maa_snapshot::{Blob, Snapshot, Store, Writer};

use crate::installer::create_snapshot;

pub(super) fn update(
    config: &GitConfig,
    cache: &Path,
    store: &Store,
    core: &Store,
    interrupt: &AtomicBool,
) -> Result<()> {
    let previous = store.current()?;
    let key = ssh_key(&config.remote)?;
    let remote = maa_git_fetch::Remote {
        url: config.remote.url(),
        branch: config.remote.branch(),
        ssh_key: key.as_deref(),
    };
    let backend = match config.backend {
        GitBackend::Git => Backend::Git,
        GitBackend::Gix => Backend::Gix,
    };
    let (repository, commit) = maa_git_fetch::fetch(cache, &remote, backend, interrupt)
        .context("Failed to fetch the resource repository")?;
    ensure!(!interrupt.load(Ordering::Relaxed), "Interrupted by user!");
    let resource = repository
        .find_commit(commit)?
        .tree()?
        .lookup_entry_by_path("resource")?
        .context("The resource repository has no directory `resource`")?
        .object()?
        .try_into_tree()?;
    let name = format!("git-{}", resource.id);
    if let Some(snapshot) = &previous
        && snapshot.name() == name
    {
        debug!("The resources are up to date");
        return Ok(store.confirm(snapshot)?);
    }

    let core = core.current().ok().flatten();
    let mut writer = create_snapshot(store, previous.as_ref())?;
    let sources = previous.iter().chain(core.as_ref()).collect::<Vec<_>>();
    export(
        &resource,
        Path::new("resource"),
        &mut writer,
        &sources,
        interrupt,
    )
    .context("Failed to write the resources")?;
    ensure!(!interrupt.load(Ordering::Relaxed), "Interrupted by user!");
    Ok(writer.publish(&name)?)
}

/// Keeps the fetched objects for the next incremental resource update.
pub(crate) fn gc(cache: &Path) -> Result<()> {
    if !cache.symlink_metadata()?.is_dir() {
        return Ok(());
    }
    match Command::new("git")
        .arg("--git-dir")
        .arg(cache)
        .args(["-c", "gc.autoDetach=false", "gc", "--auto"])
        .status()
    {
        Ok(status) if !status.success() => bail!("git gc --auto failed ({status})"),
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn ssh_key(remote: &Remote) -> Result<Option<PathBuf>> {
    match remote.certificate() {
        _ if remote.url().starts_with("https://") || remote.url().starts_with("http://") => {
            Ok(None)
        }
        None | Some(Certificate::SshAgent) => Ok(None),
        Some(Certificate::SshKey { path, passphrase }) => {
            ensure!(
                matches!(passphrase, Secret::Prompt(_)),
                "The passphrase of an SSH key cannot be configured, please use ssh-agent instead"
            );
            Ok(Some(maa_dirs::expand_tilde(path).into_owned()))
        }
    }
}

fn export(
    tree: &Tree<'_>,
    dest: &Path,
    writer: &mut Writer<'_>,
    sources: &[&Snapshot],
    interrupt: &AtomicBool,
) -> Result<()> {
    for entry in tree.iter() {
        ensure!(!interrupt.load(Ordering::Relaxed), "Interrupted by user!");
        let entry = entry?;
        let name = gix::validate::path::component(
            entry.filename(),
            None,
            gix::validate::path::component::Options::default(),
        )?;
        let name = name.to_str()?;
        let path = dest.join(name);
        match entry.kind() {
            EntryKind::Tree => export(
                &entry.object()?.try_into_tree()?,
                &path,
                writer,
                sources,
                interrupt,
            )?,
            EntryKind::Blob | EntryKind::BlobExecutable => {
                writer
                    .write(&path, GitBlob(entry.id()), sources)
                    .with_context(|| format!("Failed to write {}", path.display()))?;
            }
            EntryKind::Link | EntryKind::Commit => {
                bail!("Symbolic links and submodules are not supported: {name}")
            }
        }
    }
    Ok(())
}

/// Resolves the object only when no snapshot can supply the file.
struct GitBlob<'repo>(gix::Id<'repo>);

impl Blob for GitBlob<'_> {
    fn id(&self) -> io::Result<gix::ObjectId> {
        Ok(self.0.detach())
    }

    fn write_to(self, writer: &mut impl Write) -> io::Result<()> {
        let blob = self
            .0
            .object()
            .and_then(gix::Object::try_into_blob)
            .map_err(io::Error::other)?;
        writer.write_all(&blob.data)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use super::*;
    use crate::{
        context::AppContext,
        installer::resource::{self, installed},
    };

    async fn update(cx: &AppContext, is_auto: bool) -> Result<()> {
        resource::update(cx, is_auto, Default::default()).await
    }

    fn git(repo: &Path, args: &[&str]) -> String {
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
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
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
        let old = installed(cx.dirs()).unwrap().unwrap();
        let index = old.index().unwrap();
        assert_eq!(index.len(), 2);
        assert!(
            index
                .values()
                .any(|path| path == Path::new("resource/dir/b"))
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

        // A forced branch update cannot replace an in-use directory.
        git(&repo, &["reset", "--hard", "HEAD~3"]);
        assert!(update(cx, false).await.is_err());
        assert_eq!(installed(cx.dirs()).unwrap().unwrap().path(), current);
        assert_eq!(fs::read(old.path().join("resource/a")).unwrap(), b"a1");

        // The snapshot's index remains usable even when the Git cache disappears.
        fs::remove_dir_all(cx.dirs().cache()).unwrap();
        assert_eq!(Snapshot::open(old.path()).unwrap().index(), old.index());
        drop(old);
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
    async fn migrates_legacy_git_snapshot_without_an_index() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        init(tmp.path());
        let repo = tmp.path().join("repo");
        let cx = context(tmp.path(), "");
        let store = super::super::store(cx.dirs());
        let root = store.root();
        let legacy = root.join("versions/old");
        fs::create_dir_all(legacy.join("resource/dir"))?;
        fs::write(legacy.join("usage.lock"), [])?;
        fs::write(legacy.join("resource/a"), "a1")?;
        fs::write(legacy.join("resource/dir/b"), "b1")?;
        let tree = git(&repo, &["rev-parse", "HEAD:resource"]);
        let record = root.join("current.json");
        let old = serde_json::json!({"directory": "old", "info": {"git": tree}});
        fs::write(&record, old.to_string())?;

        let running = installed(cx.dirs())?.unwrap();
        assert_eq!(running.path(), legacy);
        assert!(running.index().is_none());
        update(&cx, false).await?;
        let migrated = installed(cx.dirs())?.unwrap();
        assert_eq!(migrated.name(), format!("git-{tree}"));
        assert_eq!(migrated.index().unwrap().len(), 2);
        assert!(!record.exists());

        commit(&repo, "resource/a", "a2");
        update(&cx, false).await?;
        let tree = git(&repo, &["rev-parse", "HEAD:resource"]);
        let current = installed(cx.dirs())?.unwrap();
        assert_eq!(current.path(), root.join(format!("snapshots/git-{tree}")));
        assert_eq!(current.index().unwrap().len(), 2);
        assert_eq!(read(&cx, "a").as_deref(), Some("a2"));
        assert_eq!(read(&cx, "dir/b").as_deref(), Some("b1"));
        assert!(!record.exists());
        assert_eq!(fs::read(running.path().join("resource/a"))?, b"a1");

        drop(running);
        update(&cx, false).await?;
        assert!(!root.join("versions").exists());
        Ok(())
    }

    #[test]
    fn reuses_a_renamed_blob_without_loading_it_from_git() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let core = Store::new(tmp.path().join("core"));
        let data = b"shared".as_slice();
        let mut writer = core.create()?;
        writer.write(Path::new("resource/old"), data, &[])?;
        writer.publish("core")?;
        let source = core.current()?.unwrap();

        // The repository has the tree but not its blob. Only reuse can succeed.
        let repo = gix::init_bare(tmp.path().join("cache"))?;
        let id = repo.write_object(gix::objs::Tree {
            entries: vec![gix::objs::tree::Entry {
                mode: EntryKind::Blob.into(),
                filename: "new".into(),
                oid: data.id()?,
            }],
        })?;
        let tree = repo.find_tree(id)?;
        let resources = Store::new(tmp.path().join("resources"));
        let mut writer = resources.create()?;
        export(
            &tree,
            Path::new("resource"),
            &mut writer,
            &[&source],
            &AtomicBool::new(false),
        )?;
        writer.publish("resources")?;
        let snapshot = resources.current()?.unwrap();
        let dest = Path::new("resource/new");
        assert_eq!(snapshot.index().unwrap()[&data.id()?], dest);
        assert_eq!(fs::read(snapshot.path().join(dest))?, data);
        Ok(())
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
        const URL: &str = "url = 'git@example.com:repo.git'\n";
        const KEY: &str = "ssh_key = 'my key'\n";
        let key = |options: &str| ssh_key(&toml::from_str(options).unwrap());
        assert_eq!(key(URL).unwrap(), None);
        assert_eq!(key(&format!("{URL}use_ssh_agent = true")).unwrap(), None);
        for passphrase in ["", "passphrase = true"] {
            assert_eq!(
                key(&format!("{URL}{KEY}{passphrase}")).unwrap().as_deref(),
                Some(Path::new("my key"))
            );
        }
        let passphrase = "passphrase = 'secret'";
        let error = key(&format!("{URL}{KEY}{passphrase}")).unwrap_err();
        assert!(error.to_string().contains("ssh-agent"));
        // The default URL uses HTTPS.
        assert_eq!(key(&format!("{KEY}{passphrase}")).unwrap(), None);
    }
}
