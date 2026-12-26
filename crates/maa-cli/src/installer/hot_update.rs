use anyhow::Result;
use futures_util::future::try_join_all;
use log::{info, warn};
use maa_dirs::Ensure;

use crate::context::AppContext;

pub async fn update(cx: &AppContext, is_auto: bool) -> Result<()> {
    let config = cx.config()?.hot_update_config();

    info!("Updating hot update files...");

    let dirs = cx.dirs();
    let downloads = std::iter::once((dirs.activity().to_owned(), config.activity_url())).chain(
        config
            .resource_files(dirs.hot_update_resource())
            .zip(config.resource_urls()),
    );

    let http = cx.http()?;
    let result = try_join_all(downloads.map(|(dest, url)| async move {
        if let Some(parent) = dest.parent() {
            parent.ensure()?;
        }
        maa_installer::download::etag::download_with_etag(
            http,
            &url,
            &dest,
            config.check_interval(),
        )
        .await?;
        anyhow::Ok(())
    }))
    .await;
    // Most tasks do not need these files, and those of the last update are usually good enough.
    if is_auto && let Err(error) = &result {
        warn!("Failed to update hot update files, the existing ones are used: {error:#}");
        return Ok(());
    }
    result?;

    info!("Hot update completed successfully");

    Ok(())
}
