use std::{path::PathBuf, time::Duration};

use super::*;
use crate::{Error, Manager, Source, Ssh, UpdateMode, git_id};

const BRANCH: &str = "custom/resources";

fn git(path: &Path, args: &[&str]) -> Result<()> {
    let out = Command::new("git")
        .current_dir(path)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()?;
    ensure!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(())
}

fn commit(repo: &Path, data: &str) -> Result<()> {
    fs::write(repo.join("resource/data"), data)?;
    git(repo, &["add", "."])?;
    git(repo, &["commit", "-m", data])
}

fn init(root: &Path) -> Result<(PathBuf, Git)> {
    let repo = root.join("source");
    fs::create_dir_all(repo.join("resource"))?;
    git(&repo, &["init", "-b", BRANCH])?;
    commit(&repo, "base")?;
    fs::write(repo.join("resource/.gitattributes"), "data export-ignore\n")?;
    commit(&repo, "v1")?;
    let url = repo.as_path().to_utf8_string()?;
    Ok((repo, Git {
        url,
        backend: GitBackend::Git,
        ..Git::default()
    }))
}

#[test]
fn default_branch_is_pinned_and_cold_cache_checks_published_history() -> Result<()> {
    fn check(backend: GitBackend) -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (repo, config) = init(tmp.path())?;
        let cache = tmp.path().join("objects.git");
        let first = fetch(&config, backend, &cache, None)?;
        assert_eq!(first.branch, BRANCH);
        let old = first.revision();
        let dest = tmp.path().join("dest");
        fs::create_dir(&dest)?;
        first.materialize(&dest, None)?;
        assert_eq!(fs::read_to_string(dest.join("data"))?, "v1");

        commit(&repo, "v2")?;
        commit(&repo, "v3")?;
        git(&repo, &["switch", "-c", "other"])?;
        commit(&repo, "other")?;
        let cold = tmp.path().join("cold.git");
        let update = fetch(&config, backend, &cold, Some(&old))?;
        assert_eq!(update.branch, BRANCH);
        let current = update.revision();
        let updated = tmp.path().join("updated");
        fs::create_dir(&updated)?;
        update.materialize(&updated, Some(&dest))?;
        assert_eq!(fs::read_to_string(updated.join("data"))?, "v3");

        git(&repo, &["branch", "-f", BRANCH, "HEAD~3"])?;
        let result = fetch(&config, backend, &cold, Some(&current));
        assert!(result.is_err_and(|err| err.to_string().contains("fast-forward")));
        git(&repo, &["branch", "-D", BRANCH])?;
        assert!(fetch(&config, backend, &cold, Some(&current)).is_err());
        Ok(())
    }

    check(GitBackend::Git)?;
    #[cfg(feature = "gix")]
    check(GitBackend::Gix)?;
    Ok(())
}

#[cfg(feature = "gix")]
#[test]
fn transports_share_shallow_cache_and_retry_unpublished_commits() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (repo, config) = init(tmp.path())?;
    let cache = tmp.path().join("objects.git");
    let config = Git {
        branch: Some(BRANCH.into()),
        ..config
    };
    let first = fetch(&config, GitBackend::Git, &cache, None)?;
    assert!(first.repository.is_shallow()?);
    let published = first.revision();
    commit(&repo, "v2")?;
    commit(&repo, "v3")?;
    let failed = fetch(&config, GitBackend::Gix, &cache, Some(&published))?;
    assert_ne!(first.commit, failed.commit);
    let retry = fetch(&config, GitBackend::Git, &cache, Some(&published))?;
    assert_eq!(retry.commit, failed.commit);
    let other = tmp.path().join("fresh.git");
    let native = fetch(&config, GitBackend::Gix, &other, None)?;
    assert!(native.repository.is_shallow()?);
    commit(&repo, "v4")?;
    let updated = fetch(&config, GitBackend::Git, &other, Some(&native.revision()))?;
    assert_ne!(native.commit, updated.commit);
    Ok(())
}

#[test]
fn rejects_unsafe_entries_and_existing_destination_files() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (repo, config) = init(tmp.path())?;
    let cache = tmp.path().join("objects.git");
    let out = tmp.path().join("dest");
    fs::create_dir(&out)?;
    fs::write(out.join("data"), "original")?;
    assert!(
        fetch(&config, GitBackend::Git, &cache, None)?
            .materialize(&out, Some(&repo.join("resource")))
            .is_err()
    );
    assert_eq!(fs::read_to_string(out.join("data"))?, "original");
    let blob = gix::open(&repo)?.write_blob(b"data")?.to_string();
    git(&repo, &[
        "update-index",
        "--add",
        "--cacheinfo",
        "120000",
        &blob,
        "resource/link",
    ])?;
    git(&repo, &["commit", "-m", "symlink"])?;
    let clean = tempfile::tempdir()?;
    assert!(
        fetch(&config, GitBackend::Git, &cache, None)?
            .materialize(clean.path(), None)
            .is_err()
    );
    Ok(())
}

#[test]
fn preflight_rejects_missing_ssh_authentication_and_bad_refspecs() -> Result<()> {
    let ssh = Git {
        url: "git@example.invalid:resource.git".into(),
        ..Git::default()
    };
    assert!(preflight(&ssh).is_err_and(|err| err.to_string().contains("Certificate")));
    for branch in ["", "*", "foo:bar", "../main", "-bad"] {
        assert!(validate_branch(branch).is_err());
    }
    Ok(())
}

#[cfg(not(feature = "gix"))]
#[test]
fn explicit_gix_without_transport_still_reads_installed_resources() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let cache = tmp.path().join("cache");
    let (_, mut git) = init(tmp.path())?;
    Manager::new(tmp.path(), &cache, Source::Git(git.clone()))?.update(UpdateMode::Force)?;
    git.backend = GitBackend::Gix;
    let manager = Manager::new(tmp.path(), &cache, Source::Git(git))?;
    assert!(manager.acquire()?.is_some());
    assert!(matches!(
        manager.update(UpdateMode::Force),
        Err(Error::Source(_))
    ));
    Ok(())
}

#[test]
fn ssh_prompts_are_scoped_to_the_requested_authentication() -> Result<()> {
    let mut config = Git {
        url: "git@example.invalid:repo".into(),
        backend: GitBackend::Git,
        ssh: Some(Ssh::default()),
        ..Git::default()
    };
    assert!(ssh_command(&config)?.is_none());
    config.ssh = Some(Ssh {
        batch: true,
        ..Ssh::default()
    });
    assert_eq!(
        ssh_command(&config)?.as_deref(),
        Some("ssh -o BatchMode=yes")
    );
    config.ssh = Some(Ssh {
        identity: Some("my key".into()),
        ..Ssh::default()
    });
    assert_eq!(ssh_command(&config)?.as_deref(), Some("ssh -i 'my key'"));
    config.ssh = Some(Ssh {
        identity: Some("my key".into()),
        askpass: Some("my helper".into()),
        batch: true,
    });
    let cmd = ssh_command(&config)?.context("SSH with askpass")?;
    assert!(cmd.contains("SSH_ASKPASS='my helper' SSH_ASKPASS_REQUIRE=force"));
    assert!(cmd.contains("PreferredAuthentications=publickey"));
    assert!(cmd.contains("StrictHostKeyChecking=yes"));
    config.url = "https://example.invalid/repo".into();
    assert!(ssh_command(&config)?.is_none());
    Ok(())
}

#[test]
fn manager_publishes_once_per_tree_and_never_advances_on_invalid_data() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (repo, git_config) = init(tmp.path())?;
    let cache = tmp.path().join("cache");
    let manager = Manager::new(tmp.path(), &cache, Source::Git(git_config.clone()))?
        .with_check_interval(Duration::from_secs(600));
    manager.update(UpdateMode::Force)?;
    let v1 = manager.store.current()?.context("installed")?;
    let old = manager.acquire()?.context("reader")?;
    git(&repo, &["commit", "--allow-empty", "-m", "metadata"])?;
    manager.update(UpdateMode::Automatic)?;
    assert_eq!(
        manager.store.current()?.context("cached")?.info.revision,
        v1.info.revision
    );
    manager.update(UpdateMode::Force)?;
    let metadata = manager.store.current()?.context("metadata")?;
    assert_ne!(metadata.info.revision, v1.info.revision);
    assert_eq!(metadata.name(), v1.name());

    fs::write(repo.join("resource/version.json"), "broken")?;
    commit(&repo, "broken")?;
    assert!(manager.update(UpdateMode::Force).is_err());
    assert_eq!(
        manager.store.current()?.context("unchanged")?.info.revision,
        metadata.info.revision
    );
    fs::write(
        repo.join("resource/version.json"),
        r#"{"last_updated":"2"}"#,
    )?;
    commit(&repo, "v2")?;
    manager.update(UpdateMode::Force)?;
    let new = manager.acquire()?.context("new")?;
    assert_eq!(fs::read(old.resource_dir().join("data"))?, b"v1");
    assert_eq!(fs::read(new.resource_dir().join("data"))?, b"v2");

    fs::rename(&repo, tmp.path().join("offline"))?;
    manager.update(UpdateMode::Automatic)?;
    let always = Manager::new(tmp.path(), &cache, Source::Git(git_config.clone()))?;
    assert!(matches!(
        always.update(UpdateMode::Automatic),
        Err(Error::UpdateWithFallback(_))
    ));
    assert!(matches!(
        manager.update(UpdateMode::Force),
        Err(Error::UpdateWithFallback(_))
    ));
    let other = Manager::new(&tmp.path().join("other"), &cache, Source::Git(git_config))?;
    assert!(matches!(
        other.update(UpdateMode::Force),
        Err(Error::Update(_))
    ));
    let old_path = old.resource_dir().to_owned();
    drop(old);
    fs::remove_file(new.resource_dir().join("version.json"))?;
    assert!(matches!(
        manager.update(UpdateMode::Force),
        Err(Error::Update(_))
    ));
    assert!(!old_path.exists());
    Ok(())
}

#[test]
fn reuses_only_matching_files_from_the_published_snapshot() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (repo, git_config) = init(tmp.path())?;
    let manager = Manager::new(
        tmp.path(),
        &tmp.path().join("cache"),
        Source::Git(git_config),
    )?;
    let source = repo.join("resource/nested");
    fs::create_dir(&source)?;
    for name in ["stable", "edited", "missing", "removed"] {
        fs::write(source.join(name), name)?;
    }
    commit(&repo, "before")?;
    manager.update(UpdateMode::Force)?;
    let old = manager.acquire()?.context("first snapshot")?;
    let before = old.resource_dir().join("nested");
    fs::write(before.join("edited"), "broken")?;
    fs::remove_file(before.join("missing"))?;
    fs::remove_file(source.join("removed"))?;
    fs::write(source.join("added"), "new")?;
    commit(&repo, "after")?;
    manager.update(UpdateMode::Force)?;

    let new = manager.acquire()?.context("second snapshot")?;
    let after = new.resource_dir().join("nested");
    assert_eq!(fs::read(old.resource_dir().join("data"))?, b"before");
    assert_eq!(fs::read(new.resource_dir().join("data"))?, b"after");
    assert_eq!(fs::read(before.join("edited"))?, b"broken");
    assert_eq!(fs::read(after.join("edited"))?, b"edited");
    assert_eq!(fs::read(after.join("missing"))?, b"missing");
    assert!(!after.join("removed").exists());
    assert_eq!(fs::read(after.join("added"))?, b"new");

    // An in-place edit is visible through a hard link, but not through a clone.
    #[cfg(target_os = "macos")]
    let shared = false;
    #[cfg(not(target_os = "macos"))]
    let shared = fs::hard_link(before.join("removed"), tmp.path().join("probe")).is_ok();
    fs::write(before.join("stable"), "edited")?;
    assert_eq!(
        fs::read(after.join("stable"))?,
        if shared { b"edited" } else { b"stable" }
    );
    fs::write(before.join("stable"), "stable")?;
    drop(old);
    manager.update(UpdateMode::Force)?;
    assert!(!before.exists());
    assert_eq!(fs::read(after.join("stable"))?, b"stable");
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn reuses_verified_blob_as_a_clone() -> Result<()> {
    use std::os::unix::fs::MetadataExt;

    let tmp = tempfile::tempdir()?;
    let src = tmp.path().join("source");
    let dest = tmp.path().join("clone");
    let data = b"unchanged";
    fs::write(&src, data)?;
    let id = gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::objs::Kind::Blob, data)?;
    match try_reuse(&src, &dest, id) {
        Err(err)
            if err
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::Unsupported) =>
        {
            return Ok(());
        }
        result => assert!(result?),
    }
    assert_ne!(fs::metadata(&src)?.ino(), fs::metadata(&dest)?.ino());
    assert_eq!(fs::read(&dest)?, data);
    assert!(try_reuse(&src, &dest, id).is_err());
    fs::write(&dest, "modified")?;
    assert_eq!(fs::read(&src)?, data);
    Ok(())
}

#[cfg(unix)]
#[test]
fn reuse_does_not_follow_symlinks_in_previous_snapshot() -> Result<()> {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir()?;
    let (repo, config) = init(tmp.path())?;
    let source = repo.join("resource");
    fs::create_dir(source.join("nested"))?;
    fs::write(source.join("nested/child"), "original")?;
    commit(&repo, "v2")?;
    let old = tmp.path().join("old");
    fs::create_dir(&old)?;
    symlink(source.join("data"), old.join("data"))?;
    symlink(source.join("nested"), old.join("nested"))?;
    let dest = tmp.path().join("new");
    fs::create_dir(&dest)?;
    fetch(&config, GitBackend::Git, &tmp.path().join("cache"), None)?
        .materialize(&dest, Some(&old))?;
    fs::write(source.join("data"), "modified")?;
    fs::write(source.join("nested/child"), "modified")?;
    assert!(fs::symlink_metadata(dest.join("data"))?.is_file());
    assert_eq!(fs::read(dest.join("data"))?, b"v2");
    assert_eq!(fs::read(dest.join("nested/child"))?, b"original");
    Ok(())
}

#[test]
fn source_identity_ignores_http_credentials_and_separates_branches() -> Result<()> {
    let git = Git {
        url: "https://example.org/repo".into(),
        ..Git::default()
    };
    let plain = git_id(&git)?;
    assert_eq!(
        plain,
        git_id(&Git {
            url: "https://user:secret@example.org/repo".into(),
            ..git.clone()
        })?
    );
    assert_ne!(
        plain,
        git_id(&Git {
            branch: Some("main".into()),
            ..git.clone()
        })?
    );
    assert_ne!(
        plain,
        git_id(&Git {
            url: "https://example.org/other".into(),
            ..git
        })?
    );
    Ok(())
}

#[test]
fn legacy_checkout_is_only_used_for_a_matching_source_and_is_left_intact() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (repo, git_config) = init(tmp.path())?;
    git(tmp.path(), &["clone", &git_config.url, "MaaResource"])?;
    let other = Git {
        branch: Some("other".into()),
        ..git_config.clone()
    };
    let cache = tmp.path().join("cache");
    let manager = Manager::new(tmp.path(), &cache, Source::Git(git_config))?;
    assert!(
        Manager::new(tmp.path(), &cache, Source::Git(other))?
            .acquire()?
            .is_none()
    );
    let legacy = manager.acquire()?.context("legacy")?;
    fs::write(legacy.resource_dir().join("data"), "local changes")?;
    commit(&repo, "v2")?;
    manager.update(UpdateMode::Force)?;
    let published = manager.acquire()?.context("published")?;
    assert_eq!(fs::read(published.resource_dir().join("data"))?, b"v2");
    fs::write(legacy.resource_dir().join(".gitattributes"), "local")?;
    assert_eq!(
        fs::read(published.resource_dir().join(".gitattributes"))?,
        b"data export-ignore\n"
    );
    assert_eq!(
        fs::read(legacy.resource_dir().join("data"))?,
        b"local changes"
    );
    Ok(())
}
