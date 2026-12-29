//! The installed MaaCore.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use maa_dirs::{Dirs, MAA_CORE_LIB};
use maa_snapshot::Snapshot;
use semver::Version;

use crate::worker;

pub(super) const LIBRARY: &str = "lib";
pub(super) const RESOURCE: &str = "resource";

pub(super) fn store(dirs: &Dirs) -> maa_snapshot::Store<Version> {
    maa_snapshot::Store::new(dirs.data().join("core"))
}

pub(super) fn check_package(root: &Path) -> Result<()> {
    for (dir, file) in [(LIBRARY, MAA_CORE_LIB), (RESOURCE, "config.json")] {
        ensure!(
            root.join(dir).join(file).is_file(),
            "The package is missing {dir}/{file}"
        );
    }
    Ok(())
}

/// Keeps the library and base resources of a run on the same snapshot.
pub enum CoreFiles {
    Installed(Snapshot),
    /// Package managers and system paths.
    External {
        library: Option<PathBuf>,
        resource: Option<PathBuf>,
    },
}

impl CoreFiles {
    /// Uses an external installation only when maa-cli has no snapshot.
    pub fn find(dirs: &Dirs) -> Result<Self> {
        Ok(match store(dirs).current()? {
            Some((_, snapshot)) => Self::Installed(snapshot),
            None => Self::External {
                library: dirs.find_library().map(|dir| dir.into_owned()),
                resource: dirs.find_resource().map(|dir| dir.into_owned()),
            },
        })
    }

    pub fn library(&self) -> Option<PathBuf> {
        match self {
            Self::Installed(snapshot) => Some(snapshot.path().join(LIBRARY)),
            Self::External { library, .. } => library.clone(),
        }
    }

    /// Falls back to the system library search path for external installations.
    pub fn library_file(&self) -> PathBuf {
        match self.library() {
            Some(dir) => dir.join(MAA_CORE_LIB),
            None => MAA_CORE_LIB.into(),
        }
    }

    /// Loads the library in another process to read its version.
    pub async fn version(&self) -> Result<String> {
        worker::launcher()?
            .core_version(&self.library_file())
            .await
            .context("Failed to get the version of MaaCore")
    }

    pub fn resource(&self) -> Option<PathBuf> {
        match self {
            Self::Installed(snapshot) => Some(snapshot.path().join(RESOURCE)),
            Self::External { resource, .. } => resource.clone(),
        }
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        match self {
            Self::Installed(snapshot) => Some(snapshot),
            Self::External { .. } => None,
        }
    }
}
