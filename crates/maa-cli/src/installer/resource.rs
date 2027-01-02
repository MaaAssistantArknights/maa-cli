//! Installation of MaaResource, the resources that change between the releases of MaaCore.

use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

use anyhow::{Context, Result};
use log::warn;
use maa_config::cli::resource::ResourceSource;
use maa_dirs::Dirs;
use maa_snapshot::{Snapshot, Store};

use super::core_files;
use crate::context::AppContext;

mod git;
mod mirrorchyan;

pub(crate) use git::gc;

pub(crate) const GIT_CACHE: &str = "MaaResource.git";

/// Returns the store of MaaResource, which all sources share.
pub(super) fn store(dirs: &Dirs) -> Store {
    Store::new(dirs.data().join("resources"))
}

/// Keeps the installed MaaResource on disk while it is in use.
pub fn installed(dirs: &Dirs) -> Result<Option<Snapshot>> {
    Ok(store(dirs).current()?)
}

/// Returns the directory that `maa dir hot-update` prints.
pub fn root(dirs: &Dirs) -> Result<PathBuf> {
    Ok(match installed(dirs)? {
        Some(snapshot) => snapshot.path().to_owned(),
        None => store(dirs).root().to_owned(),
    })
}

pub(super) async fn update(
    cx: &AppContext,
    is_auto: bool,
    interrupt: Arc<AtomicBool>,
) -> Result<()> {
    let config = cx.config()?.resource_config();
    if is_auto && !config.auto_update() {
        return Ok(());
    }
    let store = store(cx.dirs());
    let result = match config.source() {
        ResourceSource::Git(git) => {
            let git = git.clone();
            let cache = cx.dirs().cache().join(GIT_CACHE);
            let core = core_files::store(cx.dirs());
            tokio::task::spawn_blocking(move || {
                git::update(&git, &cache, &store, &core, &interrupt)
            })
            .await
            .context("Git resource update task failed")?
        }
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

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use super::*;

    #[tokio::test]
    async fn failures_can_be_downgraded_to_warnings() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        fs::create_dir(tmp.path().join("config"))?;
        let missing = tmp.path().join("missing");
        for warn in [false, true] {
            let config = format!(
                "[resource]\nauto_update = true\nwarn_on_update_failure = {warn}\n\
                 [resource.source]\ntype = 'git'\nurl = '{}'\n",
                missing.display()
            );
            fs::write(tmp.path().join("config/cli.toml"), config)?;
            let cx = AppContext::for_test_at(tmp.path());
            assert_eq!(update(&cx, true, Default::default()).await.is_ok(), warn);
        }
        Ok(())
    }
}
