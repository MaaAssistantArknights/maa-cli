//! Installation of MaaResource, the resources that change between the releases of MaaCore.

use std::path::{Path, PathBuf};

use anyhow::Result;
use log::warn;
use maa_config::cli::resource::ResourceSource;
use maa_dirs::Dirs;
use maa_snapshot::Snapshot;
use serde::{Deserialize, Serialize};

use crate::context::AppContext;

mod git;
mod mirrorchyan;

/// The version of MaaResource, which tells whether an update would change it.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Version {
    /// The ID of the Git tree `resource`.
    Git(String),
    /// The version of the package.
    MirrorChyan(String),
}

pub(super) type Store = maa_snapshot::Store<Version>;
type Writer<'a> = maa_snapshot::Writer<'a, Version>;

/// Returns the store of MaaResource, which all sources share.
pub(super) fn store(dirs: &Dirs) -> Store {
    Store::new(dirs.data().join("resources"))
}

/// The installed MaaResource, which stays on disk until this is dropped.
pub struct MaaResource {
    root: PathBuf,
    snapshot: Option<Snapshot>,
}

impl MaaResource {
    /// Returns the directory that contains the directory `resource`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the version that was installed as a snapshot.
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }
}

/// Finds the installed MaaResource without updating it.
pub fn installed(cx: &AppContext) -> Result<Option<MaaResource>> {
    let dirs = cx.dirs();
    if let Some((_, snapshot)) = store(dirs).current()? {
        return Ok(Some(MaaResource {
            root: snapshot.path().to_owned(),
            snapshot: Some(snapshot),
        }));
    }
    // The resources installed by 0.7 are used until the next update.
    let root = match cx.config()?.resource_config().source() {
        ResourceSource::Git(_) => Some(dirs.maa_resource().to_owned()),
        ResourceSource::MirrorChyan(_) => mirrorchyan::legacy_root(dirs),
    };
    Ok(root
        .filter(|root| root.join("resource").is_dir())
        .map(|root| MaaResource {
            root,
            snapshot: None,
        }))
}

/// Returns the directory that `maa dir hot-update` prints.
pub fn root(cx: &AppContext) -> Result<PathBuf> {
    Ok(match installed(cx)? {
        Some(resource) => resource.root,
        None => store(cx.dirs()).root().to_owned(),
    })
}

pub async fn update(cx: &AppContext, is_auto: bool) -> Result<()> {
    let config = cx.config()?.resource_config();
    if is_auto && !config.auto_update() {
        return Ok(());
    }
    let store = store(cx.dirs());
    let result = match config.source() {
        ResourceSource::Git(git) => git::update(cx, git, &store),
        ResourceSource::MirrorChyan(mirror) => {
            mirrorchyan::update(cx, mirror, &store, is_auto).await
        }
    };
    if config.warn_on_update_failure()
        && let Err(error) = &result
    {
        warn!("Failed to update resources: {error:#}");
        return Ok(());
    }
    result
}
