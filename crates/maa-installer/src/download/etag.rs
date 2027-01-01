use std::{fs, io, path::Path, time};

use reqwest::{StatusCode, header};

use super::Download;
use crate::error::{Error, ErrorKind, Result, WithDesc};

/// Updates a small file using conditional GET and its sibling `.etag` file.
///
/// Fresh cache hits share a read lock. Updates hold an exclusive lock on both
/// files. Hold the return value until the file has been read.
///
/// # Errors
///
/// Returns an error for failed requests, unexpected responses or cache write failures.
pub async fn download_with_etag(
    agent: &reqwest::Client,
    url: &str,
    dest: &Path,
    check_interval: Option<time::Duration>,
) -> Result<Download> {
    let etag_file = dest.with_added_extension("etag");
    if let Some(interval) = check_interval {
        let cached = Download::lock(dest, fs::File::try_lock_shared)?;
        if dest.is_file()
            && let Ok(meta) = etag_file.metadata()
            && meta.is_file()
            && let Ok(modified) = meta.modified()
            && let Ok(age) = modified.elapsed()
            && age < interval
        {
            log::trace!("File {} is fresh", dest.display());
            return Ok(cached);
        }
    }

    let download = Download::lock(dest, fs::File::try_lock)?;
    let etag = if dest.is_file() && etag_file.is_file() {
        fs::read(&etag_file)
            .ok()
            .filter(|bytes| !bytes.is_empty())
            .and_then(|bytes| header::HeaderValue::from_bytes(&bytes).ok())
    } else {
        None
    };

    let mut request = agent.get(url);
    if let Some(etag) = &etag {
        request = request.header(header::IF_NONE_MATCH, etag);
    }
    let response = request.send().await?.error_for_status()?;

    match response.status() {
        StatusCode::OK => {
            log::trace!("Downloaded file {}", dest.display());
            let etag = response.headers().get(header::ETAG).cloned();
            maa_fs::atomic::write(dest, response.bytes().await?)
                .then_with_desc(|| format!("Failed to update file at {}", dest.display()))?;

            if let Some(etag) = etag.filter(|tag| !tag.is_empty()) {
                log::trace!("Updated ETag {}", etag_file.display());
                maa_fs::atomic::write(&etag_file, etag.as_bytes()).then_with_desc(|| {
                    format!("Failed to update ETag at {}", etag_file.display())
                })?;
            } else {
                super::remove_if_present(&etag_file)
                    .then_with_desc(|| format!("Failed to remove {}", etag_file.display()))?;
            }

            Ok(download)
        }
        StatusCode::NOT_MODIFIED if etag.is_some() && dest.is_file() => {
            log::trace!("File {} is up to date", dest.display());
            if set_modified(&etag_file, time::SystemTime::now()).is_ok() {
                log::trace!("Touched {}", etag_file.display());
            }
            Ok(download)
        }
        s => Err(Error::new(ErrorKind::Network).with_desc(format!("unexpected status code {s}"))),
    }
}

fn set_modified(path: &Path, modified: time::SystemTime) -> io::Result<()> {
    #[cfg(windows)]
    let file = fs::OpenOptions::new().write(true).open(path)?;
    #[cfg(not(windows))]
    let file = fs::File::open(path)?;

    file.set_modified(modified)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{fs, net::TcpListener, path::PathBuf, thread};

    use tempfile::{TempDir, tempdir};

    use super::*;

    /// A cached body and its `ETag` sidecar in a temporary directory.
    struct Cache {
        _dir: TempDir,
        dest: PathBuf,
        etag_file: PathBuf,
    }

    impl Cache {
        fn new(body: &str, etag: &str) -> Self {
            let dir = tempdir().unwrap();
            let dest = dir.path().join("manifest.json");
            let etag_file = dest.with_added_extension("etag");
            fs::write(&dest, body).unwrap();
            fs::write(&etag_file, etag).unwrap();
            Self {
                _dir: dir,
                dest,
                etag_file,
            }
        }

        async fn download(
            &self,
            url: &str,
            check_interval: Option<time::Duration>,
        ) -> Result<Download> {
            download_with_etag(&reqwest::Client::new(), url, &self.dest, check_interval).await
        }

        fn body(&self) -> String {
            fs::read_to_string(&self.dest).unwrap()
        }

        fn etag(&self) -> String {
            fs::read_to_string(&self.etag_file).unwrap()
        }
    }

    fn ok_response(body: &str, etag: Option<&str>) -> Vec<u8> {
        let etag = etag.map_or_else(String::new, |etag| format!("ETag: {etag}\r\n"));
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n{etag}Connection: close\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    /// Serves `response` to a single request and returns the raw request.
    fn serve_once(response: Vec<u8>) -> (String, thread::JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let handle = thread::spawn(move || crate::download::tests::exchange(&listener, &response));
        (format!("http://{address}/manifest"), handle)
    }

    #[tokio::test]
    async fn successful_download_replaces_body_and_etag() {
        let cache = Cache::new("old manifest", "\"old\"");
        let (url, server) = serve_once(ok_response("new manifest", Some("\"new\"")));

        let manifest = cache.download(&url, None).await.unwrap();
        server.join().unwrap();

        assert_eq!(
            super::super::remove_cached_file(manifest.path())
                .unwrap_err()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(cache.body(), "new manifest");
        assert_eq!(cache.etag(), "\"new\"");
        drop(manifest);
        super::super::remove_cached_file(&cache.dest).unwrap();
        assert!(!cache.dest.exists());
    }

    #[tokio::test]
    async fn failed_requests_keep_the_cache_and_hide_signed_urls() {
        let cache = Cache::new("old manifest", "\"old\"");
        for status in [302, 403, 500] {
            let (url, server) = serve_once(
                format!("HTTP/1.1 {status} SECRET\r\nContent-Length: 0\r\n\r\n").into_bytes(),
            );
            let error = cache
                .download(&format!("{url}?token=SECRET"), None)
                .await
                .unwrap_err();
            server.join().unwrap();
            assert_eq!(error.kind(), ErrorKind::Network);
            assert!(!format!("{error:?}").contains("SECRET"));
            assert_eq!(cache.body(), "old manifest");
            assert_eq!(cache.etag(), "\"old\"");
        }
    }

    #[tokio::test]
    async fn interrupted_download_keeps_body_and_etag() {
        let cache = Cache::new("old manifest", "\"old\"");
        // The header promises 20 bytes but the connection closes after 7.
        let (url, server) = serve_once(
            b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\nETag: \"new\"\r\nConnection: close\r\n\r\npartial"
                .to_vec(),
        );

        let result = cache.download(&url, None).await;
        server.join().unwrap();

        assert!(result.is_err());
        assert_eq!(cache.body(), "old manifest");
        assert_eq!(cache.etag(), "\"old\"");
    }

    #[tokio::test]
    async fn body_is_committed_before_etag() {
        let cache = Cache::new("old manifest", "\"old\"");
        // A directory at the ETag path makes only the ETag write fail.
        fs::remove_file(&cache.etag_file).unwrap();
        fs::create_dir(&cache.etag_file).unwrap();
        let (url, server) = serve_once(ok_response("new manifest", Some("\"new\"")));

        let result = cache.download(&url, None).await;
        server.join().unwrap();

        assert!(result.is_err());
        assert_eq!(cache.body(), "new manifest");
    }

    #[tokio::test]
    async fn response_without_etag_removes_stale_etag() {
        let cache = Cache::new("old manifest", "\"old\"");
        let (url, server) = serve_once(ok_response("new manifest", None));

        cache.download(&url, None).await.unwrap();
        server.join().unwrap();

        assert_eq!(cache.body(), "new manifest");
        assert!(!cache.etag_file.exists());
    }

    #[tokio::test]
    async fn request_sends_cached_etag() {
        let cache = Cache::new("cached manifest", "\"current\"");
        let (url, server) =
            serve_once(b"HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n".to_vec());

        cache.download(&url, None).await.unwrap();
        let request = String::from_utf8(server.join().unwrap()).unwrap();

        assert!(
            request
                .to_ascii_lowercase()
                .contains("if-none-match: \"current\"\r\n")
        );
    }

    #[tokio::test]
    async fn missing_body_forces_an_unconditional_request() {
        let cache = Cache::new("deleted", "\"current\"");
        fs::remove_file(&cache.dest).unwrap();
        let (url, server) =
            serve_once(b"HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n".to_vec());

        let error = cache
            .download(&url, Some(time::Duration::from_hours(1)))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Network);
        let request = String::from_utf8(server.join().unwrap()).unwrap();
        assert!(!request.to_ascii_lowercase().contains("if-none-match:"));
    }

    #[tokio::test]
    async fn not_modified_keeps_cache_and_refreshes_check_time() {
        let cache = Cache::new("cached manifest", "\"current\"");
        // The ETag mtime records the last check; start from a known old time.
        set_modified(&cache.etag_file, time::SystemTime::UNIX_EPOCH).unwrap();
        let (url, server) =
            serve_once(b"HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n".to_vec());

        cache.download(&url, None).await.unwrap();
        server.join().unwrap();

        assert_eq!(cache.body(), "cached manifest");
        assert_eq!(cache.etag(), "\"current\"");
        let checked = fs::metadata(&cache.etag_file).unwrap().modified().unwrap();
        assert!(checked > time::SystemTime::UNIX_EPOCH);
    }

    #[tokio::test]
    async fn fresh_cache_hits_share_the_lock_and_skip_requests() {
        // The ETag file was just written, so the last check is within the interval.
        let cache = Cache::new("cached manifest", "\"current\"");

        // No server is running: any request would fail.
        let interval = Some(time::Duration::from_hours(24));
        let first = cache.download("invalid", interval).await.unwrap();
        let second = cache.download("invalid", interval).await.unwrap();
        drop(first);
        assert_eq!(
            super::super::remove_cached_file(second.path())
                .unwrap_err()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(cache.body(), "cached manifest");
        assert_eq!(cache.etag(), "\"current\"");
    }
}
