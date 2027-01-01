//! Streaming package downloads and conditional requests for small cached files.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub use etag::download_with_etag;
use indicatif::ProgressBar;
use reqwest::{Client, Response, StatusCode, header};
use same_file::Handle;
use sha2::{Digest, Sha256};

use crate::{
    error::{Error, ErrorKind, Result, WithDesc},
    verify::Verifier,
};

mod etag;

/// Keeps the downloaded file locked until the caller has finished using it.
#[derive(Debug)]
pub struct Download {
    path: PathBuf,
    _lock: Handle,
}

impl Download {
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(dest: &Path, acquire: TryLock) -> Result<Self> {
        let lock = lock_file(&dest.with_added_extension("download.lock"), acquire)
            .then_with_desc(|| format!("Cannot lock download destination {}", dest.display()))?;
        Ok(Self {
            path: dest.to_owned(),
            _lock: lock,
        })
    }
}

/// Downloads a package and atomically replaces `dest` after verification.
///
/// Hold the returned guard through extraction and removal. Another download to the same
/// destination fails while the lock is held. Interrupted transfers can resume with a strong
/// `ETag` for the same URL.
/// The caller owns the progress bar's style, message and lifetime.
///
/// # Errors
///
/// Returns an error if the request, transfer, file operations or verification fail.
/// A failed download leaves an existing destination intact.
pub async fn download(
    client: &Client,
    url: &str,
    dest: &Path,
    mut verifier: impl Verifier,
    progress: &ProgressBar,
) -> Result<Download> {
    let download = Download::lock(dest, File::try_lock)?;
    let partial = dest.with_added_extension("partial");
    let metadata = partial.with_added_extension("etag");
    let (mut response, offset, total) = request(client, url, &partial, &metadata).await?;

    let mut file = if offset == 0 {
        // Truncate before replacing the validator. A crash must never associate
        // a previous file's nonempty prefix with the new response.
        let file = File::create(&partial)?;
        if let Some(tag) = response
            .headers()
            .get(header::ETAG)
            .filter(|tag| strong(tag.as_bytes()))
        {
            // ETags are scoped to a URL. Keep signed URLs out of the sidecar.
            let mut record = Sha256::digest(url).to_vec();
            record.extend_from_slice(tag.as_bytes());
            maa_fs::atomic::write(&metadata, record)?;
        } else {
            remove_if_present(&metadata)?;
        }
        file
    } else {
        let mut file = File::options().read(true).append(true).open(&partial)?;
        verifier.update_reader(&mut file)?;
        file
    };

    if let Some(length) = total {
        progress.set_length(length);
    } else {
        progress.unset_length();
    }
    progress.set_position(offset);
    let mut written = offset;
    while let Some(chunk) = response.chunk().await? {
        file.write_all(&chunk)?;
        verifier.update(&chunk);
        written += chunk.len() as u64;
        progress.set_position(written);
    }
    file.flush()?;
    drop(file);

    remove_if_present(&metadata)?;
    if total.is_some_and(|total| written != total) {
        fs::remove_file(&partial)?;
        return Err(Error::new(ErrorKind::Network).with_desc("Incorrect response body length"));
    }
    if let Err(error) = verifier.verify() {
        fs::remove_file(&partial)?;
        return Err(error);
    }
    fs::rename(partial, dest).with_desc("Failed to publish downloaded package")?;
    Ok(download)
}

/// Removes one cached file or sidecar under the corresponding download lock.
///
/// # Errors
///
/// Returns `WouldBlock` if the destination is in use, or an I/O error on failure.
pub fn remove_cached_file(path: &Path) -> io::Result<()> {
    // Atomic writes use random temporary names. A live temporary file must
    // already have a download lock in the same directory.
    if path
        .file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b".tmp"))
        && let Some(parent) = path.parent()
    {
        for entry in parent.read_dir()? {
            let sibling = entry?.path();
            if is_lock(&sibling) {
                let _lock = lock_file(&sibling, File::try_lock)?;
            }
        }
    }
    let lock_path = cache_lock_path(path);
    let _lock = lock_file(&lock_path, File::try_lock)?;
    if path != lock_path {
        remove_if_present(path)?;
    }
    remove_if_present(&lock_path)
}

fn is_lock(path: &Path) -> bool {
    path.as_os_str()
        .as_encoded_bytes()
        .ends_with(b".download.lock")
}

fn cache_lock_path(path: &Path) -> PathBuf {
    if is_lock(path) {
        return path.to_owned();
    }
    let mut dest = path.to_owned();
    for ext in ["etag", "partial"] {
        if dest.extension().is_some_and(|e| e == ext) {
            dest.set_extension("");
        }
    }
    dest.with_added_extension("download.lock")
}

type TryLock = fn(&File) -> std::result::Result<(), fs::TryLockError>;

fn lock_file(path: &Path, acquire: TryLock) -> io::Result<Handle> {
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    acquire(&lock).map_err(io::Error::from)?;
    // Cleanup can unlink a lock file between open and try_lock.
    let lock = Handle::from_file(lock)?;
    match Handle::from_path(path) {
        Ok(current) if current == lock => Ok(lock),
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Err(io::ErrorKind::WouldBlock.into()),
    }
}

/// Returns the response, the number of bytes already on disk and the full file size.
async fn request(
    client: &Client,
    url: &str,
    partial: &Path,
    metadata: &Path,
) -> Result<(Response, u64, Option<u64>)> {
    // Range offsets refer to the encoded representation, so never request gzip.
    let get = || client.get(url).header(header::ACCEPT_ENCODING, "identity");
    let response = if let Some((offset, tag)) = resume_from(url, partial, metadata) {
        let response = get()
            .header(header::RANGE, format!("bytes={offset}-"))
            .header(header::IF_RANGE, &tag)
            .send()
            .await?;
        match response.status() {
            StatusCode::PARTIAL_CONTENT => {
                if let Some(total) = valid_range(&response, offset, &tag) {
                    return Ok((response, offset, Some(total)));
                }
                drop(response);
                get().send().await?
            }
            StatusCode::RANGE_NOT_SATISFIABLE => get().send().await?,
            // A server without range support or with a new version sends the full body.
            _ => response,
        }
    } else {
        get().send().await?
    };
    let response = response.error_for_status()?;
    if response.status() != StatusCode::OK {
        return Err(Error::new(ErrorKind::Network)
            .with_desc(format!("Unexpected download status {}", response.status())));
    }
    let total = response.content_length();
    Ok((response, 0, total))
}

fn resume_from(url: &str, partial: &Path, metadata: &Path) -> Option<(u64, header::HeaderValue)> {
    let length = partial.metadata().ok()?.len();
    if length == 0 {
        return None;
    }
    let record = fs::read(metadata).ok()?;
    let tag = record.strip_prefix(Sha256::digest(url).as_slice())?;
    if !strong(tag) {
        return None;
    }
    Some((length, header::HeaderValue::from_bytes(tag).ok()?))
}

fn strong(tag: &[u8]) -> bool {
    matches!(tag, [b'"', value @ .., b'"'] if value.iter().all(|byte| matches!(byte, 0x21 | 0x23..=0x7e | 0x80..=0xff)))
}

fn valid_range(response: &Response, offset: u64, tag: &header::HeaderValue) -> Option<u64> {
    let headers = response.headers();
    if headers.get(header::ETAG)? != tag {
        return None;
    }
    let range = headers.get(header::CONTENT_RANGE)?.to_str().ok()?;
    let (range, total) = range.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let total = total.parse::<u64>().ok()?;
    if start.parse::<u64>().ok()? != offset
        || total <= offset
        || end.parse::<u64>().ok()? != total - 1
        || response
            .content_length()
            .is_some_and(|n| n != total - offset)
    {
        return None;
    }
    Some(total)
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests;
