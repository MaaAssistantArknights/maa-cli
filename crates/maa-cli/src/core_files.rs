//! Where MaaCore's library and base resources are.
//!
//! `maa install` and `maa update` publish every version of MaaCore as a snapshot, so that an update
//! never changes the files of a running task. Files that maa-cli did not install, or that a version
//! before 0.8 installed, are found by [`Dirs`](maa_dirs::Dirs) and have no snapshot.

use std::path::PathBuf;

use anyhow::{Context, Result};
use maa_dirs::MAA_CORE_LIB;
use maa_snapshot::{Snapshot, Store};
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::App;

/// Directories in a snapshot, with the same names as in the data directory before 0.8.
pub(crate) const LIBRARY: &str = "lib";
pub(crate) const RESOURCE: &str = "resource";

#[derive(Serialize, Deserialize)]
pub(crate) struct CoreInfo {
    pub version: Version,
}

pub(crate) struct CoreFiles {
    /// `None` leaves the search to the system.
    pub library: Option<PathBuf>,
    pub resource: Option<PathBuf>,
    _snapshot: Option<Snapshot>,
}

impl CoreFiles {
    pub(crate) fn find(app: &App) -> Result<Self> {
        let snapshot = app
            .core_store()
            .acquire()
            .context("Cannot read the installed MaaCore, repair it with `maa install --force`")?;
        let installed = |dir: &str, file: &str| {
            let dir = snapshot.as_ref()?.path().join(dir);
            dir.join(file).exists().then_some(dir)
        };
        let dirs = app.dirs();
        Ok(Self {
            library: installed(LIBRARY, MAA_CORE_LIB)
                .or_else(|| Some(dirs.installed_library()?.into_owned())),
            resource: installed(RESOURCE, "")
                .or_else(|| Some(dirs.installed_resource()?.into_owned())),
            _snapshot: snapshot,
        })
    }
}

impl App {
    pub(crate) fn core_store(&self) -> Store<CoreInfo> {
        Store::new(self.dirs().core().to_owned())
    }

    /// The MaaCore used by this process. It stays on disk until the process ends.
    pub(crate) fn core_files(&self) -> Result<&CoreFiles> {
        self.core_files.get_or_try_init(|| CoreFiles::find(self))
    }

    /// Whether `maa install` or `maa update` created this directory.
    #[cfg(feature = "core_installer")]
    pub(crate) fn installed_by_maa(&self, dir: &std::path::Path) -> bool {
        let dirs = self.dirs();
        dir.starts_with(dirs.core()) || dir == dirs.library() || dir == dirs.resource()
    }
}
