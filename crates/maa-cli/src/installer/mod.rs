//! Installation and updates of maa-cli, MaaCore and the resources.

#[cfg(feature = "cli_installer")]
pub mod maa_cli;
#[cfg(feature = "core_installer")]
pub mod maa_core;

pub mod core_files;
pub mod modavd;
pub mod resource;

mod download;
mod hot_update;
#[cfg(feature = "__installer")]
mod release;

use std::{
    io::Read,
    path::{Path, PathBuf},
    pin::pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context, Result, bail};
use futures_util::{
    FutureExt,
    future::{FusedFuture, join},
};
use maa_config::cli::resource::ResourceSource;
use maa_installer::extract::{Archive, EntryKind};
use maa_snapshot::{Snapshot, Writer};

use crate::{context::AppContext, signal};

const LIBRARY: &str = "lib";
const RESOURCE: &str = "resource";

/// Updates the hot update files and MaaResource concurrently.
pub async fn update_resources(cx: &AppContext, is_auto: bool) -> Result<()> {
    let interrupt = Arc::new(AtomicBool::new(false));
    let mut resources = pin!(resource::update(cx, is_auto, interrupt.clone()).fuse());
    let (hot, resource) = tokio::select! {
        biased;
        () = signal::interrupted() => {
            interrupt.store(true, Ordering::Relaxed);
            // Only Git runs on a blocking thread. Let it release its locks before exiting.
            if !resources.is_terminated()
                && matches!(cx.config()?.resource_config().source(), ResourceSource::Git(_))
            {
                let _ = resources.await;
            }
            bail!("Interrupted by user!");
        }
        result = join(hot_update::update(cx, is_auto), &mut resources) => result,
    };
    hot?;
    resource
}

/// Writes the archive entries selected by `map`, reusing identical files of `sources`.
///
/// Symbolic links are skipped unless `links` is set.
fn extract(
    archive: &Path,
    writer: &mut Writer<'_>,
    sources: &[&Snapshot],
    map: impl Fn(&Path) -> Option<PathBuf>,
    links: bool,
) -> Result<()> {
    let mut archive = Archive::open(archive)?;
    let mut entries = archive.entries()?;
    let mut data = Vec::new();
    while let Some(mut entry) = entries.next_entry()? {
        let Some(path) = map(entry.path()) else {
            continue;
        };
        match entry.kind() {
            EntryKind::File => {
                data.clear();
                entry.read_to_end(&mut data)?;
                writer.write(&path, data.as_slice(), sources)
            }
            EntryKind::Symlink if links => {
                writer.symlink(&path, entry.link_target().context("Missing link target")?)
            }
            _ => continue,
        }
        .with_context(|| format!("Failed to install {}", path.display()))?;
    }
    Ok(())
}
