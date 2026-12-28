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

/// Returns the directories installed by 0.7 that a newer installation has replaced.
pub fn replaced_dirs(dirs: &Dirs) -> Vec<PathBuf> {
    let core = core_files::store(dirs).current().ok().flatten();
    let core_has = |name| {
        core.as_ref()
            .is_some_and(|(_, snapshot)| snapshot.path().join(name).is_dir())
    };
    let has_resource = matches!(resource::store(dirs).current(), Ok(Some(_)));
    [
        (core_has(core_files::LIBRARY), dirs.library().to_owned()),
        (core_has(core_files::RESOURCE), dirs.resource().to_owned()),
        (has_resource, dirs.maa_resource().to_owned()),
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

    #[test]
    fn only_installed_components_replace_the_directories_of_older_versions() {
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
        assert_eq!(replaced(), [PathBuf::from("lib")]);

        let store = resource::store(&dirs);
        let writer = store.lock().unwrap();
        let staging = writer.stage().unwrap();
        writer
            .publish(staging, resource::Version::Git("id".to_owned()))
            .unwrap();
        assert_eq!(
            replaced(),
            ["lib", "MaaResource", "MirrorChyan"].map(PathBuf::from)
        );
    }
}
