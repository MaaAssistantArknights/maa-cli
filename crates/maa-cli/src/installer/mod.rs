#[cfg(feature = "cli_installer")]
pub mod maa_cli;
#[cfg(feature = "core_installer")]
pub mod maa_core;

pub mod core_files;
pub mod hot_update;
pub mod modavd;
pub mod resource;

use std::path::PathBuf;

use maa_dirs::Dirs;

pub async fn update_resources(cx: &crate::context::AppContext) -> anyhow::Result<()> {
    hot_update::update(cx, false).await?;
    resource::update(cx, false).await?;
    print_cleanup_hint(cx.dirs());
    Ok(())
}

/// Deletes a downloaded package that has been installed.
///
/// The installation is complete at this point, so a failure is only a warning.
#[cfg(any(feature = "cli_installer", feature = "core_installer"))]
fn remove_package(path: &std::path::Path) {
    if let Err(error) = std::fs::remove_file(path) {
        log::warn!("Failed to remove {}: {error}", path.display());
    }
}

/// Returns files and directories replaced by the current installation.
pub fn replaced_dirs(dirs: &Dirs) -> Vec<PathBuf> {
    let has_core = core_files::store(dirs)
        .current()
        .ok()
        .flatten()
        .is_some_and(|(_, snapshot)| core_files::check_package(snapshot.path()).is_ok());
    let has_resource = matches!(resource::store(dirs).current(), Ok(Some(_)));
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

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use super::*;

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
        let writer = core.lock().unwrap();
        let staging = writer.stage().unwrap();
        fs::create_dir(staging.path().join("lib")).unwrap();
        writer
            .publish(staging, semver::Version::new(1, 0, 0))
            .unwrap();
        assert!(replaced_dirs(&dirs).is_empty());

        let store = resource::store(&dirs);
        let writer = store.lock().unwrap();
        let staging = writer.stage().unwrap();
        writer
            .publish(staging, resource::Version::Git("id".to_owned()))
            .unwrap();
        let expected = [
            "data/MaaResource",
            "data/MirrorChyan",
            "old/resources",
            "old-cache/git",
        ];
        assert_eq!(replaced_dirs(&dirs), expected.map(path));

        let writer = core.lock().unwrap();
        let staging = writer.stage().unwrap();
        for (dir, file) in [("lib", maa_dirs::MAA_CORE_LIB), ("resource", "config.json")] {
            fs::create_dir(staging.path().join(dir)).unwrap();
            fs::write(staging.path().join(dir).join(file), "").unwrap();
        }
        writer
            .publish(staging, semver::Version::new(2, 0, 0))
            .unwrap();
        let paths = replaced_dirs(&dirs);
        assert_eq!(paths.len(), 9);
        assert!(!paths.contains(&path("old/config")));

        dirs.old_data = Some(path("data"));
        assert!(!replaced_dirs(&dirs).contains(&path("data/core")));
    }
}
