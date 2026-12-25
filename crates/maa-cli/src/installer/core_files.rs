//! The installed MaaCore.

use std::path::{Path, PathBuf};

use anyhow::Result;
use maa_dirs::Dirs;
use maa_snapshot::Snapshot;
use semver::Version;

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

    /// Returns the directory of the basic resources.
    pub fn resource(&self) -> Option<&Path> {
        self.resource.as_deref()
    }

    /// Returns the version that was installed as a snapshot.
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }
}
