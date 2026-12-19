use std::path::PathBuf;

use super::*;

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

fn init(root: &Path) -> Result<(PathBuf, GitConfig)> {
    let repo = root.join("source");
    fs::create_dir_all(repo.join("resource"))?;
    git(&repo, &["init", "-b", BRANCH])?;
    commit(&repo, "base")?;
    fs::write(repo.join("resource/.gitattributes"), "data export-ignore\n")?;
    commit(&repo, "v1")?;
    let url = repo.as_path().to_utf8_string()?;
    Ok((repo, toml::from_str(&format!("url = {url:?}"))?))
}

#[test]
fn default_branch_is_pinned_and_cold_cache_checks_published_history() -> Result<()> {
    for backend in [
        GitBackend::Git,
        #[cfg(feature = "gix")]
        GitBackend::Gix,
        #[cfg(feature = "git2")]
        GitBackend::Libgit2,
    ] {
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
    }
    Ok(())
}

#[cfg(feature = "gix")]
#[test]
fn transports_share_shallow_cache_and_retry_unpublished_commits() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (repo, config) = init(tmp.path())?;
    let cache = tmp.path().join("objects.git");
    let config = GitConfig {
        remote: toml::from_str(&format!(
            "url = {:?}\nbranch = '{BRANCH}'",
            config.remote.url()
        ))?,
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
    let ssh: GitConfig = toml::from_str("url = 'git@example.invalid:resource.git'")?;
    assert!(preflight(&ssh).is_err_and(|err| err.to_string().contains("Certificate")));
    for branch in ["", "*", "foo:bar", "../main", "-bad"] {
        assert!(validate_branch(branch).is_err());
    }
    Ok(())
}

#[test]
fn encrypted_ssh_keys_keep_the_libgit2_authentication_path() -> Result<()> {
    let mut config: GitConfig = toml::from_str(
        "url='git@example.invalid:repo'\nbackend='git'\nssh_key='my key'\npassphrase={env='TEST_KEY'}",
    )?;
    assert!(preflight(&config).is_err_and(|err| err.to_string().contains("libgit2")));
    #[cfg(feature = "gix")]
    {
        config.backend = GitBackend::Gix;
        assert!(preflight(&config).is_err_and(|err| err.to_string().contains("libgit2")));
    }
    #[cfg(feature = "git2")]
    {
        config.backend = GitBackend::Libgit2;
        assert_eq!(preflight(&config)?, GitBackend::Libgit2);
    }
    config.remote = toml::from_str("url='git@example.invalid:repo'\nuse_ssh_agent=true")?;
    assert!(ssh_command(&config.remote)?.is_none());
    Ok(())
}

#[test]
fn manager_publishes_once_per_tree_and_never_advances_on_invalid_data() -> Result<()> {
    use crate::resource::Manager;
    let tmp = tempfile::tempdir()?;
    let (repo, git_config) = init(tmp.path())?;
    let source = format!(
        "[source]\ntype='git'\nbackend='git'\nurl={:?}",
        git_config.remote.url()
    );
    let config = toml::from_str(&format!("check_interval=600\n{source}"))?;
    let cache = tmp.path().join("cache");
    let manager = Manager::at(&config, tmp.path(), &cache)?;
    manager.update(false)?;
    let v1 = manager.store.current()?.context("installed")?;
    let old = manager.acquire()?.context("reader")?;
    git(&repo, &["commit", "--allow-empty", "-m", "metadata"])?;
    manager.update(true)?;
    assert_eq!(
        manager.store.current()?.context("cached")?.revision,
        v1.revision
    );
    manager.update(false)?;
    let metadata = manager.store.current()?.context("metadata")?;
    assert_ne!(metadata.revision, v1.revision);
    assert_eq!(metadata.snapshot, v1.snapshot);

    fs::write(repo.join("resource/version.json"), "broken")?;
    commit(&repo, "broken")?;
    assert!(manager.update(false).is_err());
    assert_eq!(
        manager.store.current()?.context("unchanged")?.revision,
        metadata.revision
    );
    fs::write(
        repo.join("resource/version.json"),
        r#"{"last_updated":"2"}"#,
    )?;
    commit(&repo, "v2")?;
    manager.update(false)?;
    let new = manager.acquire()?.context("new")?;
    assert_eq!(fs::read(old.resource_dir().join("data"))?, b"v1");
    assert_eq!(fs::read(new.resource_dir().join("data"))?, b"v2");

    fs::rename(&repo, tmp.path().join("offline"))?;
    let warn = toml::from_str(&format!("warn_on_update_failure=true\n{source}"))?;
    let fallback = Manager::at(&warn, tmp.path(), &cache)?;
    assert!(manager.update(false).is_err());
    fallback.update(false)?;
    assert!(
        Manager::at(&warn, &tmp.path().join("other"), &cache)?
            .update(false)
            .is_err()
    );
    let old_path = old.resource_dir().to_owned();
    drop(old);
    fs::remove_file(new.resource_dir().join("version.json"))?;
    assert!(fallback.update(false).is_err());
    assert!(!old_path.exists());
    Ok(())
}

#[test]
fn reuses_only_matching_files_from_the_published_snapshot() -> Result<()> {
    use crate::resource::Manager;
    let tmp = tempfile::tempdir()?;
    let (repo, git_config) = init(tmp.path())?;
    let config = toml::from_str(&format!(
        "[source]\ntype='git'\nbackend='git'\nurl={:?}",
        git_config.remote.url()
    ))?;
    let manager = Manager::at(&config, tmp.path(), &tmp.path().join("cache"))?;
    let source = repo.join("resource/nested");
    fs::create_dir(&source)?;
    for name in ["stable", "edited", "missing", "removed"] {
        fs::write(source.join(name), name)?;
    }
    commit(&repo, "before")?;
    manager.update(false)?;
    let old = manager.acquire()?.context("first snapshot")?;
    let before = old.resource_dir().join("nested");
    fs::write(before.join("edited"), "broken")?;
    fs::remove_file(before.join("missing"))?;
    fs::remove_file(source.join("removed"))?;
    fs::write(source.join("added"), "new")?;
    commit(&repo, "after")?;
    manager.update(false)?;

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
    manager.update(false)?;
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
        Err(err) if err.downcast_ref::<rustix::io::Errno>() == Some(&rustix::io::Errno::NOTSUP) => {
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
    use crate::resource::git_id;
    let plain = git_id(&toml::from_str("url='https://example.org/repo'")?)?;
    assert_eq!(
        plain,
        git_id(&toml::from_str(
            "url='https://user:secret@example.org/repo'"
        )?)?
    );
    assert_ne!(
        plain,
        git_id(&toml::from_str(
            "url='https://example.org/repo'\nbranch='main'"
        )?)?
    );
    assert_ne!(
        plain,
        git_id(&toml::from_str("url='https://example.org/other'")?)?
    );
    Ok(())
}

#[test]
fn legacy_checkout_is_only_used_for_a_matching_source_and_is_left_intact() -> Result<()> {
    use crate::resource::Manager;
    let tmp = tempfile::tempdir()?;
    let (repo, git_config) = init(tmp.path())?;
    let url = git_config.remote.url();
    git(tmp.path(), &["clone", url, "MaaResource"])?;
    let source = format!("[source]\ntype='git'\nurl={url:?}");
    let config = toml::from_str(&source)?;
    let other = toml::from_str(&format!("{source}\nbranch='other'"))?;
    let cache = tmp.path().join("cache");
    let manager = Manager::at(&config, tmp.path(), &cache)?;
    assert!(
        Manager::at(&other, tmp.path(), &cache)?
            .acquire()?
            .is_none()
    );
    let legacy = manager.acquire()?.context("legacy")?;
    fs::write(legacy.resource_dir().join("data"), "local changes")?;
    commit(&repo, "v2")?;
    manager.update(false)?;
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
