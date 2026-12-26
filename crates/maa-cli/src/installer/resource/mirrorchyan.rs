//! Opt-in MirrorChyan delivery of full MaaResource snapshots.
use std::{
    borrow::Cow,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use maa_dirs::Dirs;
use maa_installer::{
    download::{DownloadOptions, download},
    installer::InstallerStyle,
    reuse,
};
use reqwest::Client;
use serde::Deserialize;

use super::{Store, Version, Writer};
use crate::{config::cli::resource::MirrorChyanConfig, context::AppContext, state};

const ENDPOINT: &str = "https://mirrorchyan.com/api/resources/MaaResource/latest";

/// Returns the directory of the resources installed by 0.7.
pub(super) fn legacy_root(dirs: &Dirs) -> Option<PathBuf> {
    let root = dirs.data().join("MirrorChyan").join("MaaResource");
    let current = fs::read(root.join("current.json")).ok()?;
    Some(root.join(serde_json::from_slice::<String>(&current).ok()?))
}

#[derive(Deserialize)]
struct Response {
    code: i64,
    data: Option<Release>,
}

#[derive(Deserialize)]
struct Release {
    version_name: String,
    #[serde(default)]
    url: Option<String>,
}

async fn latest(agent: &Client, endpoint: &str, cdk: &str, current: &str) -> Result<Release> {
    let mut url = reqwest::Url::parse(endpoint)?;
    url.query_pairs_mut()
        .append_pair("current_version", current)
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
    let release = reply
        .data
        .context("MirrorChyan response has no release data")?;
    if release.version_name.trim().is_empty() {
        bail!("MirrorChyan response has no resource version");
    }
    Ok(release)
}

fn download_url(release: &Release) -> Result<&str> {
    release
        .url
        .as_deref()
        .filter(|s| !s.is_empty())
        .context("MirrorChyan returned no download URL; check your CDK and download quota")
}

async fn download_archive(agent: &Client, url: &str, dest: &Path) -> Result<()> {
    let options = DownloadOptions::new(
        url.into(),
        0,
        None::<maa_installer::manifest::MirrorOptions<'_, std::iter::Empty<Cow<'_, str>>>>,
    )
    .with_display_url("MirrorChyan MaaResource");
    download(agent, options, dest, &InstallerStyle::default(), ())
        .await
        // Signed URLs may appear in the underlying error chain.
        .map_err(|error| anyhow!("MirrorChyan resource download failed: {}", error.kind()))
}

fn validate_snapshot(dest: &Path, version: &str) -> Result<()> {
    fn read_json(path: &Path) -> Result<serde_json::Value> {
        let bytes = fs::read(path).with_context(|| format!("Failed to read {}", path.display()))?;
        serde_json::from_slice(&bytes)
            .with_context(|| format!("Failed to parse JSON in {}", path.display()))
    }

    fn validate_task_file(path: &Path) -> Result<()> {
        let value = read_json(path)?;
        if !value.as_object().is_some_and(|tasks| {
            !tasks.is_empty() && tasks.values().all(serde_json::Value::is_object)
        }) {
            bail!("Invalid task data in {}", path.display());
        }
        Ok(())
    }

    fn validate_task_tree(path: &Path) -> Result<usize> {
        let mut count = 0;
        let entries = fs::read_dir(path)
            .with_context(|| format!("Failed to read task directory {}", path.display()))?;
        for entry in entries {
            let path = entry
                .with_context(|| format!("Failed to read entry in {}", path.display()))?
                .path();
            if path.is_dir() {
                count += validate_task_tree(&path)?;
            } else if path.extension().is_some_and(|ext| ext == "json") {
                validate_task_file(&path)?;
                count += 1;
            }
        }
        Ok(count)
    }

    fn has_template(path: &Path) -> Result<bool> {
        let entries = fs::read_dir(path)
            .with_context(|| format!("Failed to read template directory {}", path.display()))?;
        for entry in entries {
            let path = entry
                .with_context(|| format!("Failed to read entry in {}", path.display()))?
                .path();
            if path.is_dir() {
                if has_template(&path)? {
                    return Ok(true);
                }
            } else if path.extension().is_some_and(|ext| ext == "png") {
                let metadata = fs::metadata(&path)
                    .with_context(|| format!("Failed to read metadata for {}", path.display()))?;
                if metadata.len() > 0 {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    let resource = dest.join("resource");
    let version_path = resource.join("version.json");
    let metadata = read_json(&version_path)?;
    let actual = metadata
        .get("last_updated")
        .and_then(|value| value.as_str())
        .with_context(|| format!("Missing last_updated in {}", version_path.display()))?;
    if actual != version {
        bail!(
            "Resource version mismatch in {}: expected {version:?}, found {actual:?}",
            version_path.display()
        );
    }
    // MaaResource overlays the basic resources and may use split hotfix task files.
    if resource.join("tasks.json").is_file() {
        validate_task_file(&resource.join("tasks.json"))?;
    } else if validate_task_tree(&resource.join("tasks"))? == 0 {
        bail!("No task JSON files in {}", resource.join("tasks").display());
    }
    let templates = resource.join("template");
    if !has_template(&templates)? {
        bail!("No non-empty PNG templates in {}", templates.display());
    }
    let stages = resource.join("stages.json");
    if !read_json(&stages)?
        .as_array()
        .is_some_and(|items| !items.is_empty() && items.iter().all(serde_json::Value::is_object))
    {
        bail!("Invalid stage data in {}", stages.display());
    }
    for name in [
        "battle_data.json",
        "infrast.json",
        "recruitment.json",
        "item_index.json",
    ] {
        let path = resource.join(name);
        if !read_json(&path)?
            .as_object()
            .is_some_and(|object| !object.is_empty())
        {
            bail!("Expected a non-empty JSON object in {}", path.display());
        }
    }
    Ok(())
}

/// Extracts a full package and makes it the current version of the resources.
fn install_archive(archive: &Path, writer: Writer<'_>, version: &str) -> Result<()> {
    let staging = writer.stage()?;
    let previous = writer.current()?.map(|(_, path)| path);
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let path = entry
            .enclosed_name()
            .context("Unsafe path in MirrorChyan archive")?;
        if path == Path::new("changes.json") {
            bail!("MirrorChyan returned an incremental archive; a full snapshot is required");
        }
        if !entry.is_file() || !path.starts_with("resource") {
            continue;
        }
        let mut content = Vec::new();
        entry.read_to_end(&mut content)?;
        let dest = staging.path().join(&path);
        let previous = previous.as_ref().map(|previous| previous.join(&path));
        dest.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| reuse::write(&dest, &content, previous.as_deref()))
            .with_context(|| format!("Failed to write {}", dest.display()))?;
    }
    validate_snapshot(staging.path(), version)?;
    Ok(writer.publish(staging, Version::MirrorChyan(version.to_owned()))?)
}

pub(super) async fn update(
    cx: &AppContext,
    config: &MirrorChyanConfig,
    store: &Store,
    is_auto: bool,
) -> Result<()> {
    let api = state::http_client(true)?;
    update_at(config, is_auto, cx.batch(), store, &api, ENDPOINT).await
}

async fn update_at(
    config: &MirrorChyanConfig,
    is_auto: bool,
    batch: bool,
    store: &Store,
    agent: &Client,
    endpoint: &str,
) -> Result<()> {
    let interval = Duration::from_secs(config.check_interval);
    if is_auto
        && matches!(store.current()?, Some((Version::MirrorChyan(_), _)))
        && store.age().is_some_and(|age| age < interval)
    {
        return Ok(());
    }
    // This waits for a process that is downloading the same version.
    let writer = store.lock()?;
    let cdk = config
        .cdk
        .get_with_desc("MirrorChyan CDK", batch)
        .map_err(|_| anyhow!("Could not resolve MirrorChyan CDK"))?
        .filter(|s| !s.trim().is_empty())
        .context("MirrorChyan CDK is not configured")?;
    log::info!("Checking MaaResource updates via MirrorChyan...");
    let current = match writer.current()? {
        Some((Version::MirrorChyan(version), _)) => version,
        // The versions of a Git repository are not comparable, so its resources are replaced.
        _ => "0".to_owned(),
    };
    let release = latest(agent, endpoint, cdk.trim(), &current).await?;
    if current == release.version_name {
        return Ok(writer.confirm()?);
    }
    // Avoid requesting a download URL when already up to date. If an update
    // exists, version 0 requests a full snapshot rather than a Git-incompatible delta.
    let release = if current == "0" {
        release
    } else {
        latest(agent, endpoint, cdk.trim(), "0").await?
    };
    let url = download_url(&release)?;
    let temp = tempfile::tempdir()?;
    let archive = temp.path().join("resource.zip");
    log::info!("Downloading MirrorChyan MaaResource...");
    download_archive(agent, url, &archive).await?;
    install_archive(&archive, writer, &release.version_name)?;
    log::info!("MirrorChyan MaaResource update completed");
    Ok(())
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
            assert!(request.url().contains("current_version=0"));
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
        let result = latest(&api, &endpoint, &secret, "0").await;
        worker.join().unwrap();
        result
    }

    fn snapshot_entries() -> Vec<(&'static str, &'static str)> {
        vec![
            ("resource/version.json", r#"{"last_updated":"v1"}"#),
            (
                "resource/tasks.json",
                r#"{"StartUp":{"algorithm":"JustReturn"}}"#,
            ),
            ("resource/battle_data.json", r#"{"operators":{}}"#),
            ("resource/infrast.json", r#"{"rooms":{}}"#),
            ("resource/recruitment.json", r#"{"operators":[]}"#),
            ("resource/item_index.json", r#"{"item":{}}"#),
            ("resource/stages.json", r#"[{"stageId":"test"}]"#),
            ("resource/template/example.png", "template"),
        ]
    }

    fn seed_snapshot(dir: &Path) -> Store {
        let store = Store::new(dir.join("store"));
        let package = dir.join("seed.zip");
        archive(&package, &snapshot_entries());
        install_archive(&package, store.lock().unwrap(), "v1").unwrap();
        store
    }

    fn assert_unchanged(store: &Store) {
        let (version, snapshot) = store.current().unwrap().unwrap();
        assert!(matches!(version, Version::MirrorChyan(v) if v == "v1"));
        validate_snapshot(snapshot.path(), "v1").unwrap();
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
        let release = api_reply(200, r#"{"code":0,"data":{"version_name":"2026-10-09","url":"https://mirrorchyan.com/package.zip"}}"#, "a+b&c=d").await.unwrap();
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
                    version_name: "v1".into(),
                    url: url.map(str::to_owned),
                })
                .is_err()
            );
        }
    }

    #[test]
    fn incremental_archive_preserves_previous_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let package = tmp.path().join("resource.zip");
        let mut entries = snapshot_entries();
        entries.push(("changes.json", "{}"));
        archive(&package, &entries);
        let error = install_archive(&package, store.lock().unwrap(), "v1").unwrap_err();
        assert!(error.to_string().contains("incremental archive"));
        assert_unchanged(&store);
    }

    #[test]
    fn traversal_in_otherwise_valid_archive_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let package = tmp.path().join("resource.zip");
        let mut entries = snapshot_entries();
        entries.push(("../../escape", "bad"));
        archive(&package, &entries);
        let error = install_archive(&package, store.lock().unwrap(), "v1").unwrap_err();
        assert!(error.to_string().contains("Unsafe path"));
        assert_unchanged(&store);
        assert!(!tmp.path().join("escape").exists());
        assert!(!tmp.path().parent().unwrap().join("escape").exists());
    }

    #[test]
    fn incomplete_or_invalid_snapshot_preserves_previous_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let package = tmp.path().join("resource.zip");
        for (index, invalid, context) in [
            (0, "not json", "Failed to parse JSON"),
            (0, "{}", "Missing last_updated"),
            (
                0,
                r#"{"last_updated":"different"}"#,
                "Resource version mismatch",
            ),
            (1, "{}", "Invalid task data"),
            (1, "not json", "Failed to parse JSON"),
            (1, r#"{"StartUp":null}"#, "Invalid task data"),
            (2, "{}", "non-empty JSON object"),
            (6, "{}", "Invalid stage data"),
            (7, "", "No non-empty PNG templates"),
        ] {
            let mut entries = snapshot_entries();
            entries[index].1 = invalid;
            archive(&package, &entries);
            let error = install_archive(&package, store.lock().unwrap(), "v1").unwrap_err();
            assert!(error.to_string().contains(context), "{error:#}");
            let detail = format!("{error:#}").replace('\\', "/");
            let path = if index == 7 {
                "resource/template"
            } else {
                entries[index].0
            };
            assert!(detail.contains(path), "{error:#}");
            assert_unchanged(&store);
        }
        for missing in 0..snapshot_entries().len() {
            let mut entries = snapshot_entries();
            let (name, _) = entries.remove(missing);
            archive(&package, &entries);
            let error = install_archive(&package, store.lock().unwrap(), "v1").unwrap_err();
            let path = if missing == 1 {
                "resource/tasks"
            } else if missing == 7 {
                "resource/template"
            } else {
                name
            };
            assert!(
                format!("{error:#}").replace('\\', "/").contains(path),
                "{error:#}"
            );
            assert_unchanged(&store);
        }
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
        download_archive(&state::http_client(false).unwrap(), &initial, &download)
            .await
            .unwrap();
        worker.join().unwrap();
        let store = Store::new(tmp.path().join("store"));
        install_archive(&download, store.lock().unwrap(), "v1").unwrap();
        assert_unchanged(&store);
    }

    #[tokio::test]
    async fn download_errors_do_not_echo_signed_urls() {
        let tmp = tempfile::tempdir().unwrap();
        let agent = state::http_client(true).unwrap();
        let error = download_archive(
            &agent,
            "http://example.org/archive?token=SECRET",
            &tmp.path().join("download"),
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
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/archive?token=SECRET", server.server_addr());
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            request
                .respond(tiny_http::Response::from_string("archive"))
                .unwrap();
        });
        let error = download_archive(
            &state::http_client(false).unwrap(),
            &url,
            &tmp.path().join("missing/archive"),
        )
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
            api_reply(503, r#"{"code":0,"data":{"version_name":"v1"}}"#, "fake")
                .await
                .is_err()
        );
        assert!(
            api_reply(200, r#"{"code":0,"data":{"version_name":""}}"#, "fake")
                .await
                .is_err()
        );
        assert!(api_reply(200, r#"{"code":0}"#, "fake").await.is_err());
    }

    #[test]
    fn split_hotfix_layout_without_core_config_is_valid() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let package = tmp.path().join("resource.zip");
        let mut entries = snapshot_entries();
        entries[1].0 = "resource/tasks/hotfix/ocr_replace.json";
        archive(&package, &entries);
        install_archive(&package, store.lock().unwrap(), "v1").unwrap();
        assert_unchanged(&store);
        entries[1].1 = "not json";
        archive(&package, &entries);
        let error = install_archive(&package, store.lock().unwrap(), "v1").unwrap_err();
        assert!(
            error
                .to_string()
                .replace('\\', "/")
                .contains("tasks/hotfix/ocr_replace.json")
        );
        assert_unchanged(&store);
    }

    #[test]
    fn corrupt_zip_preserves_previous_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let archive = tmp.path().join("bad.zip");
        fs::write(&archive, b"truncated archive").unwrap();
        assert!(install_archive(&archive, store.lock().unwrap(), "v1").is_err());
        assert_unchanged(&store);
    }

    #[tokio::test]
    async fn up_to_date_check_does_not_request_full_download() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let hour = Duration::from_secs(3600);
        fs::OpenOptions::new()
            .write(true)
            .open(store.root().join("current.json"))
            .unwrap()
            .set_modified(SystemTime::now() - hour)
            .unwrap();
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/latest", server.server_addr());
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            assert!(request.url().contains("current_version=v1"));
            request
                .respond(tiny_http::Response::from_string(
                    r#"{"code":0,"data":{"version_name":"v1"}}"#,
                ))
                .unwrap();
        });
        let config = MirrorChyanConfig {
            cdk: crate::config::cli::secret::Secret::Plain("test-key".into()),
            check_interval: 600,
        };
        // The second automatic update is within the check interval, so the server gets one request.
        for _ in 0..2 {
            update_at(
                &config,
                true,
                true,
                &store,
                &state::http_client(false).unwrap(),
                &endpoint,
            )
            .await
            .unwrap();
        }
        worker.join().unwrap();
        assert_unchanged(&store);
        assert!(store.age().unwrap() < hour);
    }

    #[tokio::test]
    async fn new_version_requests_full_snapshot_and_preserves_old_on_auth_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let store = seed_snapshot(tmp.path());
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/latest", server.server_addr());
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            assert!(request.url().contains("current_version=v1"));
            request.respond(tiny_http::Response::from_string(r#"{"code":0,"data":{"version_name":"v2","url":"https://example.org/delta.zip"}}"#)).unwrap();
            let request = server.recv().unwrap();
            assert!(request.url().contains("current_version=0"));
            request
                .respond(
                    tiny_http::Response::from_string(r#"{"code":7003,"msg":"test-key"}"#)
                        .with_status_code(403),
                )
                .unwrap();
        });
        let config = MirrorChyanConfig {
            cdk: crate::config::cli::secret::Secret::Plain("test-key".into()),
            check_interval: 0,
        };
        let error = update_at(
            &config,
            false,
            true,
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
