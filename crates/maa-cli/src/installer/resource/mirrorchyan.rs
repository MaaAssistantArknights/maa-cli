//! Opt-in `MirrorChyan` delivery of full `MaaResource` snapshots.
use std::{fs, path::Path, time::Duration};

use anyhow::{Context, Result, anyhow, bail};
use indicatif::ProgressBar;
use maa_config::cli::resource::MirrorChyanConfig;
use maa_installer::download::{Download, download};
use maa_snapshot::{Snapshot, Store};
use reqwest::Client;
use serde::Deserialize;

use crate::{context::AppContext, installer, state};

const ENDPOINT: &str = "https://mirrorchyan.com/api/resources/MaaResource/latest";

pub(super) async fn update(
    cx: &AppContext,
    config: &MirrorChyanConfig,
    store: &Store,
    is_auto: bool,
) -> Result<()> {
    let api = state::http_client(true)?;
    update_at(config, is_auto, cx, store, &api, ENDPOINT).await
}

async fn update_at(
    config: &MirrorChyanConfig,
    is_auto: bool,
    cx: &AppContext,
    store: &Store,
    agent: &Client,
    endpoint: &str,
) -> Result<()> {
    let interval = Duration::from_secs(config.check_interval);
    let previous = store.current()?;
    if is_auto && previous.is_some() && store.age().is_some_and(|age| age < interval) {
        return Ok(());
    }
    let cdk = config
        .cdk
        .get_with_desc("MirrorChyan CDK", cx.batch())
        .map_err(|_| anyhow!("Could not resolve MirrorChyan CDK"))?
        .filter(|s| !s.trim().is_empty())
        .context("MirrorChyan CDK is not configured")?;
    log::info!("Checking MaaResource updates via MirrorChyan...");
    let release = latest(agent, endpoint, cdk.trim()).await?;
    if let Some(snapshot) = &previous
        && let Ok(version) = read_version(snapshot.path())
        && version == release.version_name
    {
        return Ok(store.confirm(snapshot)?);
    }
    let url = download_url(&release)?;
    let temp = tempfile::tempdir()?;
    let archive = temp.path().join("resource.zip");
    log::info!("Downloading MirrorChyan MaaResource...");
    let archive = download_archive(agent, url, &archive, is_auto).await?;
    let core = installer::core_files::store(cx.dirs())
        .current()
        .ok()
        .flatten();
    install_archive(
        store,
        archive.path(),
        &release,
        previous.as_ref(),
        core.as_ref(),
    )?;
    log::info!("MirrorChyan MaaResource update completed");
    Ok(())
}

#[derive(Deserialize)]
struct Response {
    code: i64,
    data: Option<Release>,
}

#[derive(Deserialize)]
struct Release {
    version_name: String,
    version_number: u64,
    url: Option<String>,
}

async fn latest(agent: &Client, endpoint: &str, cdk: &str) -> Result<Release> {
    let mut url = reqwest::Url::parse(endpoint)?;
    url.query_pairs_mut()
        // An empty base requests a full archive, even when upgrading.
        .append_pair("current_version", "")
        .append_pair("cdk", cdk)
        .append_pair("user_agent", "maa-cli");
    let response = agent
        .get(url)
        .send()
        .await
        // Do not retain an error chain containing a credential-bearing URI.
        .map_err(|_| anyhow!("MirrorChyan update request failed"))?;
    let status = response.status();
    let reply: Response = response
        .json()
        .await
        .map_err(|_| anyhow!("Invalid MirrorChyan response (HTTP {status})"))?;
    if reply.code != 0 {
        // Server messages can echo user input. Report only the documented code.
        bail!("MirrorChyan error code {} (HTTP {status})", reply.code);
    }
    if !status.is_success() {
        bail!("MirrorChyan request failed (HTTP {status})");
    }
    reply
        .data
        .context("MirrorChyan response has no release data")
}

fn download_url(release: &Release) -> Result<&str> {
    release
        .url
        .as_deref()
        .filter(|s| !s.is_empty())
        .context("MirrorChyan returned no download URL; check your CDK and download quota")
}

async fn download_archive(
    agent: &Client,
    url: &str,
    dest: &Path,
    is_auto: bool,
) -> Result<Download> {
    let progress = if is_auto {
        ProgressBar::hidden()
    } else {
        installer::progress("MirrorChyan MaaResource")
    };
    let result = download(agent, url, dest, (), &progress).await;
    progress.finish_and_clear();
    // Signed URLs may appear in the underlying error chain.
    result.map_err(|error| anyhow!("MirrorChyan resource download failed: {}", error.kind()))
}

/// Extracts a full package and makes it the current version of the resources.
fn install_archive(
    store: &Store,
    archive: &Path,
    release: &Release,
    previous: Option<&Snapshot>,
    core: Option<&Snapshot>,
) -> Result<()> {
    let mut writer = installer::create_snapshot(store, previous)?;
    let sources: Vec<_> = previous.into_iter().chain(core).collect();
    installer::extract(
        archive,
        &mut writer,
        &sources,
        |path| path.starts_with("resource").then(|| path.to_owned()),
        false,
    )?;
    let actual = read_version(writer.path())?;
    if actual != release.version_name {
        bail!(
            "Resource version mismatch: expected {:?}, found {actual:?}",
            release.version_name
        );
    }
    Ok(writer.publish(&format!("mirrorchyan-{}", release.version_number))?)
}

fn read_version(root: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct Metadata {
        last_updated: String,
    }

    let path = root.join("resource/version.json");
    let bytes = fs::read(&path).with_context(|| format!("Failed to read {}", path.display()))?;
    let metadata: Metadata = serde_json::from_slice(&bytes)
        .with_context(|| format!("Failed to parse {}", path.display()))?;
    Ok(metadata.last_updated)
}

#[cfg(test)]
mod tests {
    // Unwraps below assert that local fixtures and test server setup succeed;
    // they never process a user's credentials or production resource files.
    use std::{io::Write, thread, time::SystemTime};

    use super::*;

    async fn api_reply(status: u16, body: &str, secret: &str) -> Result<Release> {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/latest", server.server_addr());
        let body = body.to_owned();
        let secret = secret.to_owned();
        let encoded_secret_test = secret == "a+b&c=d";
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            assert!(request.url().contains("current_version=&"));
            assert!(request.url().contains("user_agent=maa-cli"));
            assert!(request.url().contains("cdk="));
            if encoded_secret_test {
                assert!(request.url().contains("cdk=a%2Bb%26c%3Dd"));
                assert!(!request.url().contains("&c=d"));
            }
            request
                .respond(tiny_http::Response::from_string(body).with_status_code(status))
                .unwrap();
        });
        let api = state::http_client(false).unwrap();
        let result = latest(&api, &endpoint, &secret).await;
        worker.join().unwrap();
        result
    }

    const TASKS: &str = "not checked by the installer";

    fn snapshot_entries() -> Vec<(&'static str, &'static str)> {
        vec![
            ("resource/version.json", r#"{"last_updated":"v1"}"#),
            ("resource/tasks.json", TASKS),
        ]
    }

    fn release(number: u64) -> Release {
        Release {
            version_number: number,
            version_name: format!("v{number}"),
            url: None,
        }
    }

    fn seed_snapshot(dir: &Path) -> Store {
        let store = Store::new(dir.join("store"));
        let package = dir.join("seed.zip");
        archive(&package, &snapshot_entries());
        install_archive(
            &store,
            &package,
            &release(1),
            store.current().unwrap().as_ref(),
            None,
        )
        .unwrap();
        store
    }

    fn assert_unchanged(store: &Store) {
        let snapshot = store.current().unwrap().unwrap();
        let metadata = fs::read(snapshot.path().join("resource/version.json")).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&metadata).unwrap();
        assert_eq!(value["last_updated"], "v1");
    }

    fn archive(path: &Path, entries: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, body) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[tokio::test]
    async fn successful_api_and_encoded_cdk() {
        let release = api_reply(200, r#"{"code":0,"data":{"version_number":381,"version_name":"2026-10-09","url":"https://mirrorchyan.com/package.zip"}}"#, "a+b&c=d").await.unwrap();
        assert_eq!(release.version_name, "2026-10-09");
        assert!(download_url(&release).is_ok());
    }

    #[tokio::test]
    async fn api_errors_do_not_echo_secrets() {
        let error = api_reply(403, r#"{"code":7002,"msg":"SECRET"}"#, "SECRET")
            .await
            .err()
            .unwrap();
        assert!(error.to_string().contains("7002"));
        assert!(!format!("{error:?}").contains("SECRET"));
        assert!(api_reply(200, "not JSON SECRET", "SECRET").await.is_err());
        assert!(api_reply(302, "SECRET", "SECRET").await.is_err());
    }

    #[test]
    fn missing_download_url_is_rejected() {
        for url in [None, Some("")] {
            assert!(
                download_url(&Release {
                    url: url.map(str::to_owned),
                    ..release(1)
                })
                .is_err()
            );
        }
    }

    #[test]
    fn traversal_in_otherwise_valid_archive_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let package = tmp.path().join("resource.zip");
        let mut entries = snapshot_entries();
        entries.push(("../../escape", "bad"));
        archive(&package, &entries);
        let error = install_archive(
            &store,
            &package,
            &release(1),
            store.current().unwrap().as_ref(),
            None,
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("Invalid path in archive"));
        assert_unchanged(&store);
        assert!(!tmp.path().join("escape").exists());
        assert!(!tmp.path().parent().unwrap().join("escape").exists());
    }

    #[test]
    fn wrong_version_preserves_previous_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let package = tmp.path().join("resource.zip");
        for entries in [
            vec![("resource/version.json", r#"{"last_updated":"different"}"#)],
            vec![("resource/version.json", "{}")],
            vec![("resource/tasks.json", "no version file")],
        ] {
            archive(&package, &entries);
            assert!(
                install_archive(
                    &store,
                    &package,
                    &release(1),
                    store.current().unwrap().as_ref(),
                    None
                )
                .is_err()
            );
            assert_unchanged(&store);
        }
    }

    #[test]
    fn update_only_installs_resource_files_and_keeps_the_previous_snapshot_until_gc() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let previous = store.current().unwrap().unwrap();
        let old_path = previous.path().to_owned();
        let package = tmp.path().join("resource.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&package).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("resource/version.json", options).unwrap();
        zip.write_all(br#"{"last_updated":"v2"}"#).unwrap();
        zip.start_file("resource/renamed.json", options).unwrap();
        zip.write_all(TASKS.as_bytes()).unwrap();
        zip.start_file("outside", options).unwrap();
        zip.write_all(b"ignored").unwrap();
        zip.add_symlink("resource/link", "renamed.json", options)
            .unwrap();
        zip.finish().unwrap();

        install_archive(&store, &package, &release(2), Some(&previous), None).unwrap();
        drop(previous);
        let current = store.current().unwrap().unwrap();
        assert_eq!(current.name(), "mirrorchyan-2");
        assert!(old_path.exists());
        store.gc().unwrap();
        assert!(!old_path.exists());
        assert!(!current.path().join("outside").exists());
        assert_eq!(
            current
                .path()
                .join("resource/link")
                .symlink_metadata()
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::NotFound
        );
        let renamed = Path::new("resource/renamed.json");
        assert_eq!(
            fs::read_to_string(current.path().join(renamed)).unwrap(),
            TASKS
        );
        assert!(
            current
                .index()
                .unwrap()
                .values()
                .any(|path| path == renamed)
        );
    }

    #[tokio::test]
    async fn download_follows_redirects_and_installs_full_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let package = tmp.path().join("source.zip");
        archive(&package, &snapshot_entries());
        let bytes = fs::read(package).unwrap();
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let initial = format!("http://{}/download?token=SECRET", server.server_addr());
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            request
                .respond(tiny_http::Response::empty(302).with_header(
                    tiny_http::Header::from_bytes("Location", "/resource.zip").unwrap(),
                ))
                .unwrap();
            let request = server.recv().unwrap();
            assert_eq!(request.url(), "/resource.zip");
            assert!(request.headers().iter().all(|h| !h.field.equiv("Referer")));
            request
                .respond(tiny_http::Response::from_data(bytes))
                .unwrap();
        });
        let download = tmp.path().join("download.zip");
        download_archive(
            &state::http_client(false).unwrap(),
            &initial,
            &download,
            false,
        )
        .await
        .unwrap();
        worker.join().unwrap();
        let store = Store::new(tmp.path().join("store"));
        install_archive(
            &store,
            &download,
            &release(1),
            store.current().unwrap().as_ref(),
            None,
        )
        .unwrap();
        assert_unchanged(&store);
        let snapshot = store.current().unwrap().unwrap();
        let index = snapshot.index().unwrap();
        assert_eq!(index.len(), snapshot_entries().len());
    }

    #[tokio::test]
    async fn download_errors_do_not_echo_signed_urls() {
        let tmp = tempfile::tempdir().unwrap();
        let agent = state::http_client(true).unwrap();
        let error = download_archive(
            &agent,
            "http://example.org/archive?token=SECRET",
            &tmp.path().join("download"),
            false,
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("Network error"));
        assert_eq!(error.chain().count(), 1);
        assert!(!format!("{error:?}").contains("SECRET"));
    }

    #[tokio::test]
    async fn download_io_errors_keep_category_without_urls() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("archive");
        fs::create_dir(dest.with_added_extension("partial")).unwrap();
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/archive?token=SECRET", server.server_addr());
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            request
                .respond(tiny_http::Response::from_string("archive"))
                .unwrap();
        });
        let error = download_archive(&state::http_client(false).unwrap(), &url, &dest, false)
            .await
            .unwrap_err();
        worker.join().unwrap();
        assert!(error.to_string().contains("I/O error"));
        assert_eq!(error.chain().count(), 1);
        assert!(!format!("{error:?}").contains("SECRET"));
    }

    #[tokio::test]
    async fn cdk_is_not_logged_at_trace() {
        use clap::Parser;
        const SECRET: &str = "TRACE-TEST-CDK-DO-NOT-LOG";
        if std::env::var_os("MAA_MIRROR_LOG_CHILD").is_some() {
            crate::command::Cli::parse_from(["maa", "list", "-vvv"])
                .log
                .init_logger(::log::Level::Warn)
                .unwrap();
            assert!(
                api_reply(
                    403,
                    r#"{"code":7002,"msg":"TRACE-TEST-CDK-DO-NOT-LOG"}"#,
                    SECRET
                )
                .await
                .is_err()
            );
            let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
            let url = format!(
                "http://{}/resource.zip?token={SECRET}",
                server.server_addr()
            );
            let worker = thread::spawn(move || {
                let request = server.recv().unwrap();
                request
                    .respond(tiny_http::Response::from_string("archive"))
                    .unwrap();
            });
            let tmp = tempfile::tempdir().unwrap();
            download_archive(
                &state::http_client(false).unwrap(),
                &url,
                &tmp.path().join("archive"),
                false,
            )
            .await
            .unwrap();
            worker.join().unwrap();
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("cli.toml"),
            format!("[resource.source]\ntype = 'mirrorchyan'\ncdk = \"{SECRET}\"\n"),
        )
        .unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "installer::resource::mirrorchyan::tests::cdk_is_not_logged_at_trace",
                "--nocapture",
            ])
            .env("MAA_MIRROR_LOG_CHILD", "1")
            .env("MAA_CONFIG_DIR", tmp.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!String::from_utf8_lossy(&output.stdout).contains(SECRET));
        assert!(!String::from_utf8_lossy(&output.stderr).contains(SECRET));
    }

    #[tokio::test]
    async fn missing_metadata_or_http_error_is_not_success() {
        assert!(
            api_reply(
                503,
                r#"{"code":0,"data":{"version_number":381,"version_name":"v1"}}"#,
                "fake"
            )
            .await
            .is_err()
        );
        assert!(api_reply(200, r#"{"code":0}"#, "fake").await.is_err());
    }

    #[test]
    fn corrupt_zip_preserves_previous_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let archive = tmp.path().join("bad.zip");
        fs::write(&archive, b"truncated archive").unwrap();
        assert!(
            install_archive(
                &store,
                &archive,
                &release(1),
                store.current().unwrap().as_ref(),
                None
            )
            .is_err()
        );
        assert_unchanged(&store);
    }

    #[tokio::test]
    async fn migrates_legacy_mirrorchyan_snapshot_only_after_validation() -> Result<()> {
        use maa_snapshot::Blob;

        let tmp = tempfile::tempdir()?;
        let cx = AppContext::for_test_at(tmp.path());
        let store = super::super::store(cx.dirs());
        let root = store.root();
        let legacy = root.join("versions/old");
        fs::create_dir_all(legacy.join("resource"))?;
        fs::write(legacy.join("usage.lock"), [])?;
        let record = root.join("current.json");
        fs::write(
            &record,
            r#"{"directory":"old","info":{"mirrorchyan":"v2"}}"#,
        )?;
        let mut index = Vec::new();
        for (path, body) in snapshot_entries() {
            fs::write(legacy.join(path), body)?;
            index.extend_from_slice(body.as_bytes().id()?.as_slice());
            index.extend_from_slice(path.as_bytes());
            index.push(0);
        }
        fs::write(legacy.join("files.index"), index)?;
        let running = store.current()?.unwrap();
        let tasks = TASKS.as_bytes().id()?;
        assert_eq!(
            running.index().unwrap()[&tasks],
            Path::new("resource/tasks.json")
        );

        let package = tmp.path().join("resource.zip");
        archive(&package, &snapshot_entries());
        let stale = fs::read(&package)?;
        archive(&package, &[
            ("resource/version.json", r#"{"last_updated":"v2"}"#),
            ("resource/renamed.json", TASKS),
        ]);
        let fresh = fs::read(package)?;
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/latest", server.server_addr());
        let worker = thread::spawn(move || {
            let receive = || {
                server
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap()
                    .unwrap()
            };
            // The package is still v1 despite the stale v2 in current.json.
            let request = receive();
            assert!(request.url().contains("current_version=&"));
            request
                .respond(tiny_http::Response::from_string(
                    r#"{"code":0,"data":{"version_number":380,"version_name":"v1"}}"#,
                ))
                .unwrap();
            let release = serde_json::json!({"code": 0, "data": {
                "version_number": 381, "version_name": "v2", "url": format!("http://{}/resource.zip", server.server_addr())
            }});
            for bytes in [stale, fresh] {
                let request = receive();
                assert!(request.url().contains("current_version=&"));
                request
                    .respond(tiny_http::Response::from_string(release.to_string()))
                    .unwrap();
                let request = receive();
                assert_eq!(request.url(), "/resource.zip");
                request
                    .respond(tiny_http::Response::from_data(bytes))
                    .unwrap();
            }
        });
        let config = MirrorChyanConfig {
            cdk: maa_config::cli::secret::Secret::Plain("test-key".into()),
            check_interval: 0,
        };
        let api = state::http_client(false)?;
        let update = || update_at(&config, false, &cx, &store, &api, &endpoint);
        update().await?;
        assert_eq!(store.current()?.unwrap().path(), legacy);
        assert!(record.is_file());
        let error = update().await.unwrap_err();
        assert!(error.to_string().contains("Resource version mismatch"));
        assert!(record.is_file());
        assert!(!root.join("current").exists());
        assert_unchanged(&store);

        update().await?;
        worker.join().unwrap();
        let current = store.current()?.unwrap();
        assert_eq!(current.path(), root.join("snapshots/mirrorchyan-381"));
        assert!(!record.exists());
        assert_eq!(
            current.index().unwrap()[&tasks],
            Path::new("resource/renamed.json")
        );
        assert_eq!(read_version(running.path())?, "v1");
        drop(running);
        store.confirm(&current)?;
        assert!(!root.join("versions").exists());
        assert_eq!(read_version(current.path())?, "v2");
        assert_eq!(
            fs::read_to_string(current.path().join("resource/renamed.json"))?,
            TASKS
        );
        Ok(())
    }

    #[tokio::test]
    async fn missing_local_version_downloads_and_validates_the_full_package() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cx = AppContext::for_test_at(tmp.path());
        let store = super::super::store(cx.dirs());
        let version = "2026-12-31 16:06:27.000";
        let metadata = serde_json::json!({"last_updated": version}).to_string();
        let mut writer = store.create()?;
        writer.write(Path::new("resource/git-only"), b"old".as_slice(), &[])?;
        writer.publish("unversioned")?;

        let package = tmp.path().join("resource.zip");
        archive(&package, &[
            ("resource/version.json", &metadata),
            ("resource/tasks.json", TASKS),
        ]);
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/latest", server.server_addr());
        let worker = thread::spawn(move || {
            let request = server
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap();
            assert!(request.url().contains("current_version=&"));
            let release = serde_json::json!({"code": 0, "data": {
                "version_number": 381, "version_name": version,
                "url": format!("http://{}/resource.zip", server.server_addr())
            }});
            request
                .respond(tiny_http::Response::from_string(release.to_string()))
                .unwrap();
            let request = server
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap();
            assert_eq!(request.url(), "/resource.zip");
            request
                .respond(tiny_http::Response::from_file(
                    fs::File::open(package).unwrap(),
                ))
                .unwrap();
        });
        let config = MirrorChyanConfig {
            cdk: maa_config::cli::secret::Secret::Plain("test-key".into()),
            check_interval: 0,
        };
        update_at(
            &config,
            true,
            &cx,
            &store,
            &state::http_client(false)?,
            &endpoint,
        )
        .await?;
        worker.join().unwrap();
        let current = store.current()?.unwrap();
        assert_eq!(current.name(), "mirrorchyan-381");
        assert_eq!(read_version(current.path())?, version);
        assert!(!current.path().join("resource/git-only").exists());
        assert!(current.path().join("resource/tasks.json").is_file());
        Ok(())
    }

    #[tokio::test]
    async fn matching_version_keeps_the_snapshot_regardless_of_its_name() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let mut writer = store.create().unwrap();
        for (path, body) in snapshot_entries() {
            writer.write(Path::new(path), body.as_bytes(), &[]).unwrap();
        }
        writer.publish("git-abc").unwrap();
        let hour = Duration::from_secs(3600);
        fs::OpenOptions::new()
            .write(true)
            .open(store.root().join("current"))
            .unwrap()
            .set_modified(SystemTime::now() - hour)
            .unwrap();
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/latest", server.server_addr());
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            assert!(request.url().contains("current_version=&"));
            request
                .respond(tiny_http::Response::from_string(
                    r#"{"code":0,"data":{"version_number":381,"version_name":"v1"}}"#,
                ))
                .unwrap();
        });
        let config = MirrorChyanConfig {
            cdk: maa_config::cli::secret::Secret::Plain("test-key".into()),
            check_interval: 600,
        };
        // The second automatic update is within the check interval, so the server gets one request.
        for _ in 0..2 {
            update_at(
                &config,
                true,
                &AppContext::for_test_at(tmp.path()),
                &store,
                &state::http_client(false).unwrap(),
                &endpoint,
            )
            .await
            .unwrap();
        }
        worker.join().unwrap();
        assert_unchanged(&store);
        assert_eq!(store.current().unwrap().unwrap().name(), "git-abc");
        assert!(store.age().unwrap() < hour);
    }

    #[tokio::test]
    async fn full_snapshot_request_preserves_old_on_auth_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/latest", server.server_addr());
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            assert!(request.url().contains("current_version=&"));
            request
                .respond(
                    tiny_http::Response::from_string(r#"{"code":7003,"msg":"test-key"}"#)
                        .with_status_code(403),
                )
                .unwrap();
        });
        let config = MirrorChyanConfig {
            cdk: maa_config::cli::secret::Secret::Plain("test-key".into()),
            check_interval: 0,
        };
        let error = update_at(
            &config,
            false,
            &AppContext::for_test_at(tmp.path()),
            &store,
            &state::http_client(false).unwrap(),
            &endpoint,
        )
        .await
        .unwrap_err();
        worker.join().unwrap();
        assert!(!format!("{error:?}").contains("test-key"));
        assert_unchanged(&store);
    }
}
