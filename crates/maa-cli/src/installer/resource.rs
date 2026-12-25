use std::path::PathBuf;

use anyhow::Result;
use log::warn;

use crate::{config::cli::resource::ResourceSource, context::AppContext};

mod git;
mod mirrorchyan;

pub fn update(cx: &AppContext, is_auto: bool) -> Result<()> {
    let config = cx.config()?.resource_config();
    if is_auto && !config.auto_update() {
        return Ok(());
    }
    match config.source() {
        ResourceSource::Git(git) => self::git::update(
            git,
            cx.dirs().maa_resource(),
            config.warn_on_update_failure(),
        ),
        ResourceSource::MirrorChyan(mirror) => mirror_result(
            mirrorchyan::update(cx, mirror, is_auto),
            config.warn_on_update_failure(),
            mirrorchyan::usable_snapshot(cx.dirs()),
        ),
    }
}

/// The resource layer owns source selection and the order of overlays.
pub fn resource_dirs(cx: &AppContext) -> Result<[PathBuf; 2]> {
    let dirs = cx.dirs();
    let resource_dir = match cx.config()?.resource_config().source() {
        ResourceSource::Git(_) => dirs.maa_resource().join("resource"),
        ResourceSource::MirrorChyan(_) => mirrorchyan::resource_dir(dirs).join("resource"),
    };
    Ok([resource_dir, dirs.hot_update_resource().to_path_buf()])
}

fn mirror_result(result: Result<()>, warn_only: bool, usable: bool) -> Result<()> {
    if warn_only && usable {
        if let Err(error) = result {
            warn!("Failed to update MirrorChyan resources: {error}");
        }
        Ok(())
    } else {
        result
    }
}

#[cfg(test)]
mod mirror_tests {
    use super::*;

    #[test]
    fn warning_mode_requires_a_usable_mirror_snapshot() {
        assert!(mirror_result(Err(anyhow::anyhow!("download failed")), true, false).is_err());
        assert!(mirror_result(Err(anyhow::anyhow!("download failed")), true, true).is_ok());
        assert!(mirror_result(Err(anyhow::anyhow!("download failed")), false, true).is_err());
        assert!(mirror_result(Ok(()), true, false).is_ok());
    }
}
