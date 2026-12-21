use std::path::PathBuf;

use anyhow::Result;
use log::warn;

use crate::{App, config::cli::resource::ResourceSource};

mod git;
mod mirrorchyan;

impl App {
    pub(crate) fn update_resources(&self, is_auto: bool) -> Result<()> {
        let config = self.config()?.resource_config();
        if is_auto && !config.auto_update() {
            return Ok(());
        }
        match config.source() {
            ResourceSource::Git(git) => {
                self::git::update(self, git, config.warn_on_update_failure())
            }
            ResourceSource::MirrorChyan(mirror) => mirror_result(
                mirrorchyan::update(self, mirror, is_auto),
                config.warn_on_update_failure(),
                mirrorchyan::usable_snapshot(self.dirs().data()),
            ),
        }
    }

    /// The resource layer owns source selection and the order of overlays.
    pub(crate) fn resource_overlays(&self) -> Result<[PathBuf; 2]> {
        let resource_dir = match self.config()?.resource_config().source() {
            ResourceSource::Git(_) => self.dirs().maa_resource().join("resource"),
            ResourceSource::MirrorChyan(_) => {
                mirrorchyan::resource_dir(self.dirs().data()).join("resource")
            }
        };
        Ok([
            resource_dir,
            self.dirs().hot_update_resource().to_path_buf(),
        ])
    }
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
