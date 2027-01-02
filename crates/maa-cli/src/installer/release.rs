//! Manifests and packages of maa-cli and MaaCore releases.

use std::{
    fs::{self, File},
    path::Path,
};

use anyhow::{Context, Result, ensure};
use log::warn;
use maa_dirs::Ensure;
use maa_installer::{
    download::{Download, download, download_with_etag},
    verify::Verifier,
};
use maa_version::VersionManifest;
use serde::de::DeserializeOwned;

use super::download::{progress, proxied_url};
use crate::context::AppContext;

/// Fetches a manifest, which is cached as `name`.
pub(super) async fn manifest<T: DeserializeOwned>(
    cx: &AppContext,
    url: &str,
    name: &str,
) -> Result<VersionManifest<T>> {
    let path = cx.dirs().cache().ensure()?.join(name);
    let manifest = download_with_etag(cx.http()?, url, &path, None)
        .await
        .context("Failed to fetch version manifest")?;
    serde_json::from_reader(File::open(manifest.path())?)
        .context("Failed to parse version manifest")
}

/// Downloads a package to the cache directory.
pub(super) async fn package(
    cx: &AppContext,
    url: &str,
    name: &str,
    verifier: impl Verifier,
) -> Result<Download> {
    ensure!(
        Path::new(name).file_name() == Some(name.as_ref()) && !name.contains('\\'),
        "Invalid package name"
    );
    let dest = cx.dirs().cache().ensure()?.join(name);
    let url = proxied_url(cx, url)?;
    let bar = progress(name);
    let result = download(cx.http()?, &url, &dest, verifier, &bar).await;
    bar.finish_and_clear();
    Ok(result?)
}

/// Removes an installed package, which is not needed any more.
pub(super) fn remove_package(package: &Download) {
    let path = package.path();
    if let Err(err) = fs::remove_file(path) {
        warn!("Cannot remove {}: {err}", path.display());
    }
}
