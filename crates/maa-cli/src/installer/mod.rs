#[cfg(feature = "cli_installer")]
pub mod maa_cli;
#[cfg(feature = "core_installer")]
pub mod maa_core;

pub mod core_files;
pub mod hot_update;
pub mod modavd;
pub mod resource;

use std::path::{Path, PathBuf};

use maa_dirs::Dirs;
use maa_installer::reuse::Sources;
use maa_snapshot::Snapshot;

/// Prefer the other snapshot so existing duplicates converge on the next update.
fn reuse_sources(root: &Path, other: Option<&Snapshot>, previous: Option<&Path>) -> Sources {
    let mut sources = Sources::default();
    if let Some(other) = other {
        sources.add(root.join("resource"), other.path().join("resource"));
    }
    if let Some(previous) = previous {
        sources.add(root, previous);
    }
    sources
}

pub async fn update_resources(cx: &crate::context::AppContext) -> anyhow::Result<()> {
    hot_update::update(cx, false).await?;
    resource::update(cx, false).await?;
    print_cleanup_hint(cx.dirs());
    Ok(())
}

/// Returns the directories installed by 0.7 that a newer installation has replaced.
pub fn replaced_dirs(dirs: &Dirs) -> Vec<PathBuf> {
    let has_core = core_files::store(dirs)
        .current()
        .ok()
        .flatten()
        .is_some_and(|(_, snapshot)| core_files::check_package(snapshot.path()).is_ok());
    let has_resource = matches!(resource::store(dirs).current(), Ok(Some(_)));
    [
        (has_core, dirs.data().join("lib")),
        (has_core, dirs.data().join("resource")),
        (has_resource, dirs.data().join("MaaResource")),
        (has_resource, dirs.data().join("MirrorChyan")),
    ]
    .into_iter()
    .filter(|(replaced, dir)| *replaced && dir.is_dir())
    .map(|(_, dir)| dir)
    .collect()
}

/// Tells the user how to delete the [`replaced_dirs`].
fn print_cleanup_hint(dirs: &Dirs) {
    if !replaced_dirs(dirs).is_empty() {
        println!(
            "Some files installed by maa-cli 0.7 are no longer used, run `maa cleanup` to delete them"
        );
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use super::*;

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn only_resources_prefer_the_other_snapshot_over_the_previous_version() {
        use std::os::unix::fs::MetadataExt;

        let tmp = tempfile::tempdir().unwrap();
        let store = maa_snapshot::Store::new(tmp.path().join("other"));
        let writer = store.lock().unwrap();
        let staging = writer.stage().unwrap();
        let previous = tmp.path().join("previous");
        let root = tmp.path().join("new");
        for dir in [staging.path(), &previous, &root] {
            fs::create_dir_all(dir.join("resource")).unwrap();
            fs::create_dir(dir.join("lib")).unwrap();
        }
        for name in ["resource/a", "resource/b", "lib/c"] {
            fs::write(previous.join(name), "same").unwrap();
            fs::write(
                staging.path().join(name),
                if name == "resource/b" { "diff" } else { "same" },
            )
            .unwrap();
        }
        writer.publish(staging, ()).unwrap();
        let (_, other) = store.current().unwrap().unwrap();
        let sources = reuse_sources(&root, Some(&other), Some(&previous));
        for (name, source) in [
            ("resource/a", other.path()),
            ("resource/b", previous.as_path()),
            ("lib/c", previous.as_path()),
        ] {
            let dest = root.join(name);
            sources.write(&dest, b"same", None).unwrap();
            assert_eq!(
                fs::metadata(dest).unwrap().ino(),
                fs::metadata(source.join(name)).unwrap().ino()
            );
        }
    }

    #[test]
    fn only_complete_snapshots_replace_older_installations() {
        let tmp = tempfile::tempdir().unwrap();
        let path = |name| tmp.path().join(name);
        let dirs = Dirs::from_roots(path("data"), path("config"), path("cache"), path("state"));
        for name in ["lib", "resource", "MaaResource", "MirrorChyan"] {
            fs::create_dir_all(dirs.data().join(name)).unwrap();
        }
        let replaced = || {
            replaced_dirs(&dirs)
                .iter()
                .map(|dir| dir.strip_prefix(dirs.data()).unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert!(replaced().is_empty());

        let store = core_files::store(&dirs);
        let writer = store.lock().unwrap();
        let staging = writer.stage().unwrap();
        fs::create_dir(staging.path().join("lib")).unwrap();
        writer
            .publish(staging, semver::Version::new(1, 0, 0))
            .unwrap();
        assert!(replaced().is_empty());

        let store = resource::store(&dirs);
        let writer = store.lock().unwrap();
        let staging = writer.stage().unwrap();
        writer
            .publish(staging, resource::Version::Git("id".to_owned()))
            .unwrap();
        assert_eq!(
            replaced(),
            ["MaaResource", "MirrorChyan"].map(PathBuf::from)
        );
    }
}
