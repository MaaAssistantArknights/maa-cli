//! The installed MaaCore.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use maa_dirs::{Dirs, MAA_CORE_LIB};
use maa_snapshot::Snapshot;
use semver::Version;

use crate::worker;

/// The names of the directories in every version of MaaCore.
///
/// Before 0.8, they were in the data directory.
pub(super) const LIBRARY: &str = "lib";
pub(super) const RESOURCE: &str = "resource";

pub(super) type Store = maa_snapshot::Store<Version>;

pub(super) fn store(dirs: &Dirs) -> Store {
    Store::new(dirs.data().join("core"))
}

fn library_dir(root: &Path) -> Option<PathBuf> {
    let dir = root.join(LIBRARY);
    dir.join(MAA_CORE_LIB).is_file().then_some(dir)
}

fn resource_dir(root: &Path) -> Option<PathBuf> {
    let dir = root.join(RESOURCE);
    dir.join("config.json").is_file().then_some(dir)
}

/// Checks both parts before publishing a snapshot or removing the previous installation.
pub(super) fn check_package(root: &Path) -> Result<()> {
    library_dir(root).with_context(|| format!("The package is missing {MAA_CORE_LIB}"))?;
    resource_dir(root).context("The package is missing resource/config.json")?;
    Ok(())
}

/// The library and the basic resources of MaaCore, which stay on disk until this is dropped.
pub struct CoreFiles {
    library: Option<PathBuf>,
    resource: Option<PathBuf>,
    snapshot: Option<Snapshot>,
}

impl CoreFiles {
    /// Finds the installed MaaCore.
    ///
    /// [`Dirs`] finds what `maa install` did not install or what it installed before 0.8.
    pub fn find(dirs: &Dirs) -> Result<Self> {
        let snapshot = store(dirs).current()?.map(|(_, snapshot)| snapshot);
        let root = snapshot.as_ref().map(Snapshot::path);
        Ok(Self {
            library: root
                .and_then(library_dir)
                .or_else(|| dirs.find_library().map(|dir| dir.into_owned())),
            resource: root
                .and_then(resource_dir)
                .or_else(|| dirs.find_resource().map(|dir| dir.into_owned())),
            snapshot,
        })
    }

    /// Returns the directory of the library.
    pub fn library(&self) -> Option<&Path> {
        self.library.as_deref()
    }

    /// Returns the library to load, which the system searches for if it was not found.
    pub fn library_file(&self) -> PathBuf {
        match &self.library {
            Some(dir) => dir.join(MAA_CORE_LIB),
            None => MAA_CORE_LIB.into(),
        }
    }

    /// Returns the version of the library, for example `v6.0.0`.
    ///
    /// The library is loaded in another process for this.
    pub async fn version(&self) -> Result<String> {
        let launcher = worker::launcher()?;
        launcher
            .core_version(&self.library_file())
            .await
            .context("Failed to get the version of MaaCore")
    }

    /// Returns the directory of the basic resources.
    pub fn resource(&self) -> Option<&Path> {
        self.resource.as_deref()
    }

    /// Returns the version that was installed as a snapshot.
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }
}
