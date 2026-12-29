//! Installation of MaaResource, the resources that change between the releases of MaaCore.

use std::path::{Path, PathBuf};

use anyhow::Result;
pub(crate) use git::gc;
use log::warn;
use maa_config::cli::resource::ResourceSource;
use maa_dirs::Dirs;
use maa_snapshot::Snapshot;
use serde::{Deserialize, Serialize};

use super::{
    core_files,
    index::{self, ArchiveFiles, Sources},
};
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

pub(crate) const GIT_CACHE: &str = "MaaResource.git";

impl Version {
    pub(super) fn index(&self, dirs: &Dirs, root: &Path) -> Option<index::Index> {
        match self {
            Self::Git(id) => {
                let repo = gix::open(dirs.cache().join(GIT_CACHE)).ok()?;
                let tree = repo.find_tree(id.parse::<gix::ObjectId>().ok()?).ok()?;
                index::tree_index(root, &tree)
            }
            Self::MirrorChyan(_) => Some(index::read_index(root)?.resources),
        }
    }
}

pub(super) type Store = maa_snapshot::Store<Version>;
type Writer<'a> = maa_snapshot::Writer<'a, Version>;

/// Returns the store of MaaResource, which all sources share.
pub(super) fn store(dirs: &Dirs) -> Store {
    Store::new(dirs.data().join("resources"))
}

/// A missing or unreadable MaaCore must not prevent a standalone resource update.
fn core_snapshot(dirs: &Dirs) -> Option<Snapshot> {
    let (_, snapshot) = core_files::store(dirs).current().ok()??;
    Some(snapshot)
}

fn sources(dirs: &Dirs, previous: Option<(Version, PathBuf)>, core: Option<&Snapshot>) -> Sources {
    let resource = previous.and_then(|(version, root)| version.index(dirs, &root));
    Sources::new(resource, core.map(Snapshot::path))
}

/// Keeps the installed MaaResource on disk while it is in use.
pub fn installed(dirs: &Dirs) -> Result<Option<Snapshot>> {
    Ok(store(dirs).current()?.map(|(_, snapshot)| snapshot))
}

/// Returns the directory that `maa dir hot-update` prints.
pub fn root(dirs: &Dirs) -> Result<PathBuf> {
    Ok(match installed(dirs)? {
        Some(snapshot) => snapshot.path().to_owned(),
        None => store(dirs).root().to_owned(),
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
