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
        let installed = |name| {
            let dir = snapshot.as_ref()?.path().join(name);
            dir.is_dir().then_some(dir)
        };
        Ok(Self {
            library: installed(LIBRARY).or_else(|| Some(dirs.find_library()?.into_owned())),
            resource: installed(RESOURCE).or_else(|| Some(dirs.find_resource()?.into_owned())),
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
