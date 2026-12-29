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
    Installed {
        version: Version,
        snapshot: Snapshot,
    },
    /// Package managers, system paths and installations from before 0.8.
    External {
        library: Option<PathBuf>,
        resource: Option<PathBuf>,
    },
}

impl CoreFiles {
    /// Locates the installation even when a snapshot needs repair.
    pub(super) fn locate(dirs: &Dirs) -> Result<Self> {
        Ok(match store(dirs).current()? {
            Some((version, snapshot)) => Self::Installed { version, snapshot },
            None => Self::External {
                library: dirs.find_library().map(|dir| dir.into_owned()),
                resource: dirs.find_resource().map(|dir| dir.into_owned()),
            },
        })
    }

    /// Finds the files for a run without mixing a partial snapshot with external files.
    pub fn find(dirs: &Dirs) -> Result<Self> {
        let files = Self::locate(dirs)?;
        if let Self::Installed { version, snapshot } = &files {
            check_package(snapshot.path()).with_context(|| {
                format!("Incomplete MaaCore v{version} installation, run `maa update` to repair it")
            })?;
        }
        Ok(files)
    }

    /// Only maa-cli installations can be updated in place.
    #[cfg(feature = "core_installer")]
    pub(super) async fn update_version(&self, dirs: &Dirs) -> Result<Option<Version>> {
        let (library, resource) = match self {
            Self::Installed { version, .. } => return Ok(Some(version.clone())),
            Self::External { library, resource } => (library, resource),
        };
        for (name, dir) in [("MaaCore", library), ("MaaCore resource", resource)] {
            if let Some(dir) = dir {
                ensure!(
                    dir.starts_with(dirs.data()),
                    "{name} found at {} but not installed by maa, aborting",
                    dir.display()
                );
            }
        }
        // Before 0.8, the version was not recorded.
        Ok(self
            .version()
            .await
            .ok()
            .and_then(|version| Version::parse(version.strip_prefix('v').unwrap_or(&version)).ok()))
    }

    pub fn library(&self) -> Option<PathBuf> {
        match self {
            Self::Installed { snapshot, .. } => Some(snapshot.path().join(LIBRARY)),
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
            Self::Installed { snapshot, .. } => Some(snapshot.path().join(RESOURCE)),
            Self::External { resource, .. } => resource.clone(),
        }
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        match self {
            Self::Installed { snapshot, .. } => Some(snapshot),
            Self::External { .. } => None,
        }
    }
}
