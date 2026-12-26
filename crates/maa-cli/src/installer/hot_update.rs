use anyhow::Result;
use log::{info, warn};
use maa_dirs::Ensure;
use rayon::prelude::{IndexedParallelIterator, ParallelIterator};

use crate::context::AppContext;

pub fn update(cx: &AppContext, is_auto: bool) -> Result<()> {
    let config = cx.config()?.hot_update_config();

    info!("Updating hot update files...");

    let dirs = cx.dirs();
    let downloads = rayon::iter::once((dirs.activity().to_owned(), config.activity_url())).chain(
        config
            .resource_files(dirs.hot_update_resource())
            .zip(config.resource_urls()),
    );

    let result = download_with_etag(cx.http()?, downloads, config.check_interval());
    // Most tasks do not need these files, and those of the last update are usually good enough.
    if is_auto && let Err(error) = &result {
        warn!("Failed to update hot update files, the existing ones are used: {error:#}");
        return Ok(());
    }
    result?;

    info!("Hot update completed successfully");

    Ok(())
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
