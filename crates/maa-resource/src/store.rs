use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::{Revision, validate};

pub(super) type Store = maa_snapshot::Store<Installed>;
pub(super) type Writer<'a> = maa_snapshot::Writer<'a, Installed>;
pub(super) type Published = maa_snapshot::Published<Installed>;

#[derive(Serialize, Deserialize)]
pub(super) struct Installed {
    pub revision: Revision,
    pub resource_version: Option<String>,
}

/// The directory stays readable until the last reader drops its handle.
pub struct Snapshot {
    resource: PathBuf,
    pinned: Option<maa_snapshot::Snapshot>,
}

impl Snapshot {
    pub(super) fn legacy(resource: PathBuf) -> Self {
        Self {
            resource,
            pinned: None,
        }
    }

    pub(super) fn new(pinned: maa_snapshot::Snapshot) -> Result<Self> {
        let resource = pinned.path().join("resource");
        ensure!(
            resource.is_dir() && !resource.is_symlink(),
            "Missing resource snapshot"
        );
        Ok(Self {
            resource,
            pinned: Some(pinned),
        })
    }

    /// Keep this handle alive while using the returned directory. Never edit its files in place.
    pub fn resource_dir(&self) -> &Path {
        &self.resource
    }

    /// See [`maa_snapshot::Snapshot::lock_path`]. Legacy resources have no lock.
    pub fn lock_path(&self) -> Option<PathBuf> {
        self.pinned.as_ref().map(maa_snapshot::Snapshot::lock_path)
    }
}

pub(super) struct Staging {
    inner: maa_snapshot::Staging,
    pub resource: PathBuf,
}

impl Staging {
    pub fn new(writer: &Writer<'_>) -> Result<Self> {
        let inner = writer.stage()?;
        let resource = inner.path().join("resource");
        fs::create_dir(&resource).context("Cannot create resource snapshot")?;
        Ok(Self { inner, resource })
    }

    pub fn publish(self, writer: &Writer<'_>, revision: Revision, full: bool) -> Result<()> {
        let resource_version = validate_resource(&self.resource, &revision, full)?;
        Ok(writer.publish(self.inner, Installed {
            revision,
            resource_version,
        })?)
    }
}

pub(super) fn validate_resource(
    resource: &Path,
    revision: &Revision,
    full: bool,
) -> Result<Option<String>> {
    if let Revision::MirrorChyan { version } = revision {
        validate::full(resource, version)?;
        return Ok(Some(version.clone()));
    }
    validate::git(resource, full)
}
