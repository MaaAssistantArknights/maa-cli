use std::{io::Read, net::TcpListener, thread};

use tempfile::tempdir;

use super::*;
use crate::verify::{SizeVerifier, digest::DigestVerifier};

const INTERRUPTED: &str =
    "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nabc";
const COMPLETE: &str =
    "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nETag: \"v2\"\r\nConnection: close\r\n\r\nuvwxyz";

#[tokio::test]
async fn missing_destination_directory_fails_before_request() {
    let tmp = tempdir().unwrap();
    let dest = tmp.path().join("missing/package");
    let error = download(&Client::new(), "invalid", &dest, (), &ProgressBar::hidden())
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Io);
}

#[tokio::test]
async fn download_locks_only_its_destination_until_the_package_is_released() {
    let tmp = tempdir().unwrap();
    let dest = tmp.path().join("package");
    let client = Client::new();
    let progress = ProgressBar::hidden();
    let (url, server) = serve([COMPLETE, COMPLETE, COMPLETE]);
    let package = download(&client, &url, &dest, (), &progress).await.unwrap();
    let other = tmp.path().join("other");
    download(&client, &url, &other, (), &progress)
        .await
        .unwrap();
    // Both requests must fail before even parsing the URL.
    let error = download(&client, "invalid", &dest, (), &progress)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Io);
    let error = download_with_etag(&client, "invalid", &dest, None)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Io);
    assert_eq!(fs::read(package.path()).unwrap(), b"uvwxyz");
    fs::remove_file(package.path()).unwrap();
    drop(package);
    download(&client, &url, &dest, (), &progress).await.unwrap();
    server.join().unwrap();
}

#[tokio::test]
async fn resumes_after_interruption_and_verifies_the_whole_body() {
    let (url, server) = serve([
        INTERRUPTED,
        "HTTP/1.1 206 Partial Content\r\nETag: \"v1\"\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\n\r\ndef",
    ]);
    let tmp = tempdir().unwrap();
    let dest = tmp.path().join("archive.tar.gz");
    let client = Client::new();
    let bar = ProgressBar::hidden().with_message("package");
    fs::write(&dest, b"cached").unwrap();
    let error = download(&client, &url, &dest, SizeVerifier::new(6), &bar)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Network);
    assert!(!format!("{error:?}").contains("SECRET"));
    assert_eq!(fs::read(&dest).unwrap(), b"cached");
    assert_eq!(
        fs::read(dest.with_added_extension("partial")).unwrap(),
        b"abc"
    );
    let metadata = dest.with_added_extension("partial.etag");
    assert!(
        !fs::read(&metadata)
            .unwrap()
            .windows(6)
            .any(|value| value == b"SECRET")
    );

    let verifier = (
        SizeVerifier::new(6),
        DigestVerifier::<Sha256>::new(Sha256::digest(b"abcdef")),
    );
    download(&client, &url, &dest, verifier, &bar)
        .await
        .unwrap();
    let requests = server.join().unwrap();
    assert!(requests[1].contains("range: bytes=3-\r\n"));
    assert!(requests[1].contains("if-range: \"v1\"\r\n"));
    assert!(requests[1].contains("accept-encoding: identity\r\n"));
    assert_eq!(fs::read(&dest).unwrap(), b"abcdef");
    assert!(!metadata.exists());
    assert!(!dest.with_added_extension("partial").exists());
    assert_eq!(bar.position(), 6);
    assert_eq!(bar.length(), Some(6));
    assert_eq!(bar.message(), "package");
    assert!(!bar.is_finished());
}

#[tokio::test]
async fn restart_uses_the_full_response_when_range_is_ignored() {
    let (url, server) = serve([INTERRUPTED, COMPLETE]);
    let tmp = tempdir().unwrap();
    let dest = tmp.path().join("archive");
    let client = Client::new();
    let bar = ProgressBar::hidden();
    download(&client, &url, &dest, (), &bar).await.unwrap_err();
    download(&client, &url, &dest, (), &bar).await.unwrap();
    assert!(server.join().unwrap()[1].contains("if-range:"));
    assert_eq!(fs::read(dest).unwrap(), b"uvwxyz");
}

#[tokio::test]
async fn retries_without_range_if_the_response_cannot_complete_the_prefix() {
    for response in [
        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 206 Partial Content\r\nETag: \"v1\"\r\nContent-Range: bytes 2-4/5\r\nContent-Length: 3\r\n\r\nxyz",
        "HTTP/1.1 206 Partial Content\r\nETag: \"v2\"\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\n\r\nxyz",
        "HTTP/1.1 206 Partial Content\r\nETag: \"v1\"\r\nContent-Range: bytes 3-5/7\r\nContent-Length: 3\r\n\r\nxyz",
    ] {
        let (url, server) = serve([INTERRUPTED, response, COMPLETE]);
        let tmp = tempdir().unwrap();
        let dest = tmp.path().join("archive");
        let client = Client::new();
        let bar = ProgressBar::hidden();
        download(&client, &url, &dest, (), &bar).await.unwrap_err();
        download(&client, &url, &dest, (), &bar).await.unwrap();
        let requests = server.join().unwrap();
        assert!(requests[1].contains("if-range:"));
        assert!(!requests[2].contains("range:"));
        assert_eq!(fs::read(dest).unwrap(), b"uvwxyz");
    }
}

#[tokio::test]
async fn weak_etag_or_different_url_disables_resume() {
    for (response, suffix) in [
        (INTERRUPTED, "&different"),
        (
            "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nETag: W/\"v1\"\r\nConnection: close\r\n\r\nabc",
            "",
        ),
    ] {
        let (url, server) = serve([response, COMPLETE]);
        let tmp = tempdir().unwrap();
        let dest = tmp.path().join("archive");
        let client = Client::new();
        let bar = ProgressBar::hidden();
        download(&client, &url, &dest, (), &bar).await.unwrap_err();
        download(&client, &format!("{url}{suffix}"), &dest, (), &bar)
            .await
            .unwrap();
        assert!(!server.join().unwrap()[1].contains("range:"));
        assert_eq!(fs::read(dest).unwrap(), b"uvwxyz");
    }
}

#[tokio::test]
async fn verification_failure_discards_only_the_new_download() {
    let (url, server) = serve([COMPLETE]);
    let tmp = tempdir().unwrap();
    let dest = tmp.path().join("archive");
    fs::write(&dest, b"old").unwrap();
    let error = download(
        &Client::new(),
        &url,
        &dest,
        SizeVerifier::new(3),
        &ProgressBar::hidden(),
    )
    .await
    .unwrap_err();
    server.join().unwrap();
    assert_eq!(error.kind(), ErrorKind::Verify);
    assert_eq!(fs::read(&dest).unwrap(), b"old");
    assert!(!dest.with_added_extension("partial").exists());
    assert!(!dest.with_added_extension("partial.etag").exists());
}

fn serve<const N: usize>(
    responses: [&'static str; N],
) -> (String, thread::JoinHandle<[String; N]>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let url = format!(
        "http://{}/archive?token=SECRET",
        listener.local_addr().unwrap()
    );
    let handle = thread::spawn(move || {
        responses.map(|response| {
            let request = exchange(&listener, response.as_bytes());
            String::from_utf8(request).unwrap().to_ascii_lowercase()
        })
    });
    (url, handle)
}

pub(super) fn exchange(listener: &TcpListener, response: &[u8]) -> Vec<u8> {
    let (mut stream, _) = listener.accept().unwrap();
    let mut request = Vec::new();
    let mut chunk = [0; 1024];
    while !request.ends_with(b"\r\n\r\n") {
        let count = stream.read(&mut chunk).unwrap();
        assert_ne!(count, 0);
        request.extend_from_slice(&chunk[..count]);
    }
    stream.write_all(response).unwrap();
    request
}
