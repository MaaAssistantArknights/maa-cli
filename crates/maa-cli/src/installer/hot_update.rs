use anyhow::Result;
use log::info;
use maa_dirs::Ensure;
use maa_resource::UpdateMode;
use rayon::prelude::{IndexedParallelIterator, ParallelIterator};

use crate::App;

impl App {
    pub(crate) fn hot_update(&self, mode: UpdateMode) -> Result<()> {
        let config = self.config()?.hot_update_config();
        let check_interval = match mode {
            UpdateMode::Automatic => config.check_interval(),
            UpdateMode::Force => None,
        };

        info!("Updating hot update files...");

        let downloads =
            rayon::iter::once((self.dirs().activity().to_owned(), config.activity_url())).chain(
                config
                    .resource_files(self.dirs().hot_update_resource())
                    .zip(config.resource_urls()),
            );

        download_with_etag(self.http()?, downloads, check_interval)?;

        info!("Hot update completed successfully");

        Ok(())
    }
}

/// Download multiple files with ETag-based caching.
///
/// Creates parent directories as needed and downloads files in parallel.
pub fn download_with_etag<P, U>(
    agent: &ureq::Agent,
    downloads: impl ParallelIterator<Item = (P, U)>,
    check_interval: Option<std::time::Duration>,
) -> Result<()>
where
    P: AsRef<std::path::Path>,
    U: AsRef<str>,
{
    downloads.try_for_each(|(dest, url)| -> anyhow::Result<()> {
        let dest = dest.as_ref();
        let url = url.as_ref();

        if let Some(parent) = dest.parent() {
            parent.ensure()?;
        }

        maa_installer::download::etag::download_with_etag(agent, url, dest, check_interval)?;

        Ok(())
    })?;

    Ok(())
}
