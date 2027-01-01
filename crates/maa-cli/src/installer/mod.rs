#[cfg(feature = "cli_installer")]
pub mod maa_cli;
#[cfg(feature = "core_installer")]
pub mod maa_core;

pub mod core_files;
mod hot_update;
pub mod modavd;
pub mod resource;

use std::{
    io::Read,
    path::{Path, PathBuf},
    pin::pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context, Result};
use futures_util::{
    FutureExt,
    future::{FusedFuture, join},
};
use indicatif::{ProgressBar, ProgressStyle};
use maa_config::cli::resource::ResourceSource;
use maa_dirs::Dirs;
use maa_installer::extract::{Archive, EntryKind};

const LIBRARY: &str = "lib";
const RESOURCE: &str = "resource";

pub async fn update_resources(cx: &crate::context::AppContext, is_auto: bool) -> Result<()> {
    let interrupt = Arc::new(AtomicBool::new(false));
    let mut resources = pin!(resource::update(cx, is_auto, interrupt.clone()).fuse());
    let (hot, resource) = tokio::select! {
        biased;
        () = crate::signal::interrupted() => {
            interrupt.store(true, Ordering::Relaxed);
            // Only Git runs on a blocking thread. Let it release its locks before exiting.
            if !resources.is_terminated()
                && matches!(cx.config()?.resource_config().source(), ResourceSource::Git(_))
            {
                let _ = resources.await;
            }
            anyhow::bail!("Interrupted by user!");
        }
        result = join(hot_update::update(cx, is_auto), &mut resources) => result,
    };
    hot?;
    resource?;
    if !is_auto {
        print_cleanup_hint(cx.dirs());
    }
    Ok(())
}

/// Returns files and directories replaced by the current installation.
pub fn replaced_dirs(dirs: &Dirs) -> Vec<PathBuf> {
    let has_core = core_files::store(dirs)
        .current()
        .ok()
        .flatten()
        .is_some_and(|snapshot| core_files::check_package(snapshot.path()).is_ok());
    let has_resource = matches!(resource::installed(dirs), Ok(Some(_)));
    let mut paths: Vec<_> = [
        (has_core, dirs.data().join("lib")),
        (has_core, dirs.data().join("resource")),
        (has_resource, dirs.data().join("MaaResource")),
        (has_resource, dirs.data().join("MirrorChyan")),
    ]
    .into_iter()
    .filter(|(replaced, dir)| *replaced && dir.is_dir())
    .map(|(_, dir)| dir)
    .collect();

    let in_use = [dirs.data(), dirs.config(), dirs.cache(), dirs.state()]
        .into_iter()
        .filter_map(|dir| dir.canonicalize().ok())
        .collect::<Vec<_>>();
    for root in dirs.old_data.iter().chain(&dirs.old_cache) {
        let Ok(target) = root.canonicalize() else {
            continue;
        };
        // An override or a symbolic link may still use the old location.
        if in_use.iter().any(|dir| dir.starts_with(&target)) {
            continue;
        }
        for entry in root.read_dir().into_iter().flatten().flatten() {
            let replaced = match entry.file_name().to_str() {
                Some("config") => false,
                Some("lib" | "resource" | "core") => has_core,
                _ => has_resource,
            };
            if replaced {
                paths.push(entry.path());
            }
        }
    }
    paths
}

/// Tells the user how to delete the [`replaced_dirs`].
fn print_cleanup_hint(dirs: &Dirs) {
    if !replaced_dirs(dirs).is_empty() {
        println!(
            "Some files installed by maa-cli 0.7 are no longer used, run `maa cleanup` to delete them"
        );
    }
}

#[cfg(feature = "__installer")]
async fn manifest<T: serde::de::DeserializeOwned>(
    cx: &crate::context::AppContext,
    url: &str,
    name: &str,
) -> Result<maa_version::VersionManifest<T>> {
    use maa_dirs::Ensure;
    let path = cx.dirs().cache().ensure()?.join(name);
    let manifest = maa_installer::download::download_with_etag(cx.http()?, url, &path, None)
        .await
        .context("Failed to fetch version manifest")?;
    serde_json::from_reader(std::fs::File::open(manifest.path())?)
        .context("Failed to parse version manifest")
}

#[cfg(feature = "__installer")]
async fn package(
    cx: &crate::context::AppContext,
    url: &str,
    name: &str,
    verifier: impl maa_installer::verify::Verifier,
) -> Result<maa_installer::download::Download> {
    use maa_dirs::Ensure;
    anyhow::ensure!(
        Path::new(name).file_name() == Some(name.as_ref()) && !name.contains('\\'),
        "Invalid package name"
    );
    let dest = cx.dirs().cache().ensure()?.join(name);
    let rewritten = cx
        .config()?
        .github_proxy()
        .and_then(|proxy| rewrite_github_url(url, proxy));
    let bar = progress(name);
    let result = maa_installer::download::download(
        cx.http()?,
        rewritten.as_deref().unwrap_or(url),
        &dest,
        verifier,
        &bar,
    )
    .await;
    bar.finish_and_clear();
    Ok(result?)
}

#[cfg(feature = "__installer")]
fn remove_package(path: &Path) {
    if let Err(err) = std::fs::remove_file(path) {
        log::warn!("Cannot remove {}: {err}", path.display());
    }
}

fn progress(name: &str) -> ProgressBar {
    ProgressBar::no_length()
        .with_message(name.to_owned())
        .with_style(
            ProgressStyle::with_template(
                "{msg} [{elapsed_precise}] [{bar:40}] {percent}% {bytes}/{total_bytes} ETA {eta}",
            )
            .expect("valid static progress template")
            .progress_chars("=> "),
        )
}

/// Recheck the snapshot used for the update decision after acquiring the write lock.
fn create_snapshot<'a>(
    store: &'a maa_snapshot::Store,
    previous: Option<&maa_snapshot::Snapshot>,
) -> Result<maa_snapshot::Writer<'a>> {
    let writer = store.create()?;
    anyhow::ensure!(
        writer.current()?.as_ref().map(|s| s.path()) == previous.map(|s| s.path()),
        "Installation changed during update, please retry"
    );
    Ok(writer)
}

/// Maps archive entries into the new snapshot before reading selected file contents.
fn extract(
    archive: &Path,
    writer: &mut maa_snapshot::Writer<'_>,
    sources: &[&maa_snapshot::Snapshot],
    map: impl Fn(&Path) -> Option<PathBuf>,
    links: bool,
) -> Result<()> {
    let mut archive = Archive::open(archive)?;
    let mut entries = archive.entries()?;
    let mut data = Vec::new();
    while let Some(mut entry) = entries.next_entry()? {
        let Some(path) = map(entry.path()) else {
            continue;
        };
        match entry.kind() {
            EntryKind::File => {
                data.clear();
                entry.read_to_end(&mut data)?;
                writer.write(&path, data.as_slice(), sources)
            }
            EntryKind::Symlink if links => {
                writer.symlink(&path, entry.link_target().context("Missing link target")?)
            }
            _ => continue,
        }
        .with_context(|| format!("Failed to install {}", path.display()))?;
    }
    Ok(())
}

/// Prefixes a GitHub release download URL with the proxy, returning `None` for other URLs or an
/// invalid proxy. The proxy prefix must omit trailing slashes.
fn rewrite_github_url(url: &str, proxy: &str) -> Option<String> {
    let rest = url.strip_prefix("https://github.com/")?;
    if !rest.contains("/releases/download/") {
        return None;
    }
    let url = format!("{proxy}/{url}");
    reqwest::Url::parse(&url).ok()?;
    Some(url)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn rewrite_github_release_url() {
        let url = "https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz";
        let result = rewrite_github_url(url, "https://hk.gh-proxy.org");
        assert_eq!(
            result,
            Some("https://hk.gh-proxy.org/https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz".to_string())
        );
    }

    #[test]
    fn non_github_url_unchanged() {
        let url = "https://example.com/file.tar.gz";
        assert_eq!(rewrite_github_url(url, "https://hk.gh-proxy.org"), None);
    }

    #[test]
    fn github_raw_url_unchanged() {
        let url = "https://github.com/MaaAssistantArknights/MaaRelease/raw/main/version.json";
        assert_eq!(rewrite_github_url(url, "https://hk.gh-proxy.org"), None);
    }

    #[test]
    fn invalid_proxy_is_ignored() {
        let url = "https://github.com/a/b/releases/download/v1/file";
        assert_eq!(rewrite_github_url(url, "invalid proxy"), None);
    }

    #[test]
    fn only_complete_snapshots_replace_older_installations() {
        let tmp = tempfile::tempdir().unwrap();
        let path = |name| tmp.path().join(name);
        let mut dirs = Dirs::from_roots(path("data"), path("config"), path("cache"), path("state"));
        dirs.old_data = Some(path("old"));
        dirs.old_cache = Some(path("old-cache"));
        for name in ["lib", "resource", "core", "resources", "config"] {
            fs::create_dir_all(path("old").join(name)).unwrap();
        }
        fs::create_dir_all(path("old-cache/git")).unwrap();
        for name in ["lib", "resource", "MaaResource", "MirrorChyan"] {
            fs::create_dir_all(dirs.data().join(name)).unwrap();
        }
        assert!(replaced_dirs(&dirs).is_empty());

        let core = core_files::store(&dirs);
        let staging = core.create().unwrap();
        fs::create_dir(staging.path().join("lib")).unwrap();
        staging.publish("1.0.0").unwrap();
        assert!(replaced_dirs(&dirs).is_empty());

        let store = resource::store(&dirs);
        let staging = store.create().unwrap();
        staging.publish("git-id").unwrap();
        let expected = [
            "data/MaaResource",
            "data/MirrorChyan",
            "old/resources",
            "old-cache/git",
        ];
        assert_eq!(replaced_dirs(&dirs), expected.map(path));

        let staging = core.create().unwrap();
        for (dir, file) in [("lib", maa_dirs::MAA_CORE_LIB), ("resource", "config.json")] {
            fs::create_dir(staging.path().join(dir)).unwrap();
            fs::write(staging.path().join(dir).join(file), "").unwrap();
        }
        staging.publish("2.0.0").unwrap();
        let paths = replaced_dirs(&dirs);
        assert_eq!(paths.len(), 9);
        assert!(!paths.contains(&path("old/config")));

        dirs.old_data = Some(path("data"));
        assert!(!replaced_dirs(&dirs).contains(&path("data/core")));
    }

    #[test]
    fn create_snapshot_rejects_stale_update_decision() {
        let tmp = tempfile::tempdir().unwrap();
        let store = maa_snapshot::Store::new(tmp.path());

        create_snapshot(&store, None)
            .unwrap()
            .publish("v1")
            .unwrap();
        assert!(create_snapshot(&store, None).is_err());

        let v1 = store.current().unwrap().unwrap();
        create_snapshot(&store, Some(&v1))
            .unwrap()
            .publish("v2")
            .unwrap();
        assert!(create_snapshot(&store, Some(&v1)).is_err());
        assert_eq!(store.current().unwrap().unwrap().name(), "v2");
    }
}
