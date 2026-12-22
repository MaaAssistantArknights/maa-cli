//! Opt-in MirrorChyan delivery of full MaaResource snapshots.
use std::{
    borrow::Cow,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use maa_installer::{
    download::{DownloadOptions, download},
    installer::InstallerStyle,
};
use serde::Deserialize;
use tempfile::TempDir;
use ureq::Agent;

use crate::MirrorChyan;

const ENDPOINT: &str = "https://mirrorchyan.com/api/resources/MaaResource/latest";
const MARKER: &str = "mirrorchyan.json";

/// Read the previous generation layout and its original flat predecessor in place.
pub(super) fn legacy(root: &Path) -> Result<Option<(PathBuf, Option<String>)>> {
    let generation = match fs::read(root.join("current.json")) {
        Ok(bytes) => {
            let name: String = serde_json::from_slice(&bytes)?;
            if !name.starts_with("snapshot-") || name.contains(['/', '\\', ':']) {
                bail!("Invalid legacy MirrorChyan snapshot name");
            }
            let dir = root.join(name);
            if !fs::symlink_metadata(&dir)?.is_dir() {
                bail!("Expected a legacy MirrorChyan snapshot directory");
            }
            dir
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => root.to_owned(),
        Err(err) => return Err(err.into()),
    };
    let resource = generation.join("resource");
    let marker = generation.join(MARKER);
    if generation == root && !marker.try_exists()? && !resource.try_exists()? {
        return Ok(None);
    }
    if !fs::symlink_metadata(&resource)?.is_dir() {
        bail!("Expected a legacy MirrorChyan resource directory");
    }
    let version = match fs::read(marker) {
        Ok(bytes) => {
            let installed: Installed = serde_json::from_slice(&bytes)?;
            super::validate::full(&resource, &installed.version)?;
            Some(installed.version)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound && generation == root => None,
        Err(err) => return Err(err.into()),
    };
    Ok(Some((resource, version)))
}

/// Reuse a validated legacy version without spending another download.
pub(super) fn copy_legacy(source: &Path, dest: &Path) -> Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = dest.join(entry.file_name());
        if kind.is_dir() {
            fs::create_dir(&target)?;
            copy_legacy(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::io::copy(
                &mut fs::File::open(entry.path())?,
                &mut fs::File::create_new(target)?,
            )?;
        } else {
            bail!("Unexpected file type in legacy MirrorChyan snapshot");
        }
    }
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
    #[serde(default)]
    url: Option<String>,
}

#[derive(Deserialize)]
struct Installed {
    version: String,
}

fn latest(
    agent: &Agent,
    endpoint: &str,
    client: &str,
    cdk: &str,
    current: &str,
) -> Result<Release> {
    let mut response = agent
        .get(endpoint)
        .query("current_version", current)
        .query("cdk", cdk)
        .query("user_agent", client)
        .config()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .call()
        // Do not retain an error chain containing a credential-bearing URI.
        .map_err(|_| anyhow!("MirrorChyan update request failed"))?;
    let status = response.status();
    if status.is_redirection() {
        bail!("MirrorChyan API redirects are not allowed");
    }
    let reply: Response = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_json()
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

fn download_archive(agent: &Agent, url: &str, dest: &Path) -> Result<()> {
    let options = DownloadOptions::new(
        url.into(),
        0,
        None::<maa_installer::manifest::MirrorOptions<'_, std::iter::Empty<Cow<'_, str>>>>,
    )
    .with_display_url("MirrorChyan MaaResource");
    download(agent, options, dest, &InstallerStyle::default(), ())
        // Signed URLs may appear in the underlying error chain.
        .map_err(|error| anyhow!("MirrorChyan resource download failed: {}", error.kind()))
}

pub(super) struct Fetched {
    version: String,
    temp: TempDir,
}

impl Fetched {
    pub(super) fn version(&self) -> &str {
        &self.version
    }

    pub(super) fn materialize(self, resource: &Path) -> Result<()> {
        extract(&self.temp.path().join("resource.zip"), resource)
    }
}

pub(super) fn fetch(mirror: &MirrorChyan<'_>, current: Option<&str>) -> Result<Option<Fetched>> {
    let agent = Agent::config_builder()
        .tls_config(mirror.agent.config().tls_config().clone())
        .user_agent(mirror.agent.config().user_agent().clone())
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into();
    let cdk = mirror
        .cdk
        .resolve("MirrorChyan CDK")
        .map_err(|_| anyhow!("Could not resolve MirrorChyan CDK"))?
        .filter(|s| !s.trim().is_empty())
        .context("MirrorChyan CDK is not configured")?;
    log::info!("Checking MaaResource updates via MirrorChyan...");
    fetch_at(&agent, ENDPOINT, mirror.client, cdk.trim(), current)
}

fn fetch_at(
    agent: &Agent,
    endpoint: &str,
    client: &str,
    cdk: &str,
    current: Option<&str>,
) -> Result<Option<Fetched>> {
    let release = latest(agent, endpoint, client, cdk, current.unwrap_or("0"))?;
    if current == Some(release.version_name.as_str()) {
        return Ok(None);
    }
    // The initial request may offer a delta. Version 0 always requests a full snapshot.
    let release = if current.is_some() {
        latest(agent, endpoint, client, cdk, "0")?
    } else {
        release
    };
    let url = download_url(&release)?;
    let temp = tempfile::tempdir()?;
    log::info!("Downloading MirrorChyan MaaResource...");
    download_archive(agent, url, &temp.path().join("resource.zip"))?;
    Ok(Some(Fetched {
        version: release.version_name,
        temp,
    }))
}

fn extract(archive: &Path, resource: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    if zip.has_duplicate_names() {
        bail!("Duplicate file names in MirrorChyan resource archive");
    }
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let path = entry
            .enclosed_name()
            .context("Unsafe path in MirrorChyan archive")?;
        let name = entry.name()?;
        if name.starts_with('/')
            || name.contains(['\\', ':'])
            || name.split('/').any(|part| part == "..")
        {
            bail!("Unsafe path in MirrorChyan archive");
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o040000 | 0o100000))
        {
            bail!("MirrorChyan resource archive contains a symlink or special file");
        }
        if path == Path::new("changes.json") {
            bail!("MirrorChyan returned an incremental archive; a full snapshot is required");
        }
        let Ok(relative) = path.strip_prefix("resource") else {
            continue;
        };
        for part in name.strip_suffix('/').unwrap_or(&name).split('/') {
            super::validate::component(part.as_bytes())
                .context("Unsafe path in MirrorChyan archive")?;
        }
        let dest = resource.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&dest)?;
        } else {
            fs::create_dir_all(dest.parent().context("Missing resource parent")?)?;
            // Never overwrite a previous entry, including case aliases on macOS and Windows.
            let mut output = fs::File::create_new(&dest)
                .with_context(|| format!("Failed to create {}", dest.display()))?;
            std::io::copy(&mut entry, &mut output)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    // Unwraps below assert that local fixtures and test server setup succeed;
    // they never process a user's credentials or production resource files.
    use std::{io::Write, thread};

    use super::*;
    use crate::validate::full;

    fn check_archive(archive: &Path) -> Result<()> {
        let temp = tempfile::tempdir_in(archive.parent().context("Missing archive parent")?)?;
        let resource = temp.path().join("resource");
        fs::create_dir(&resource)?;
        extract(archive, &resource)?;
        full(&resource, "v1")
    }

    fn api_reply(status: u16, body: &str, secret: &str) -> Result<Release> {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/latest", server.server_addr());
        let body = body.to_owned();
        let secret = secret.to_owned();
        let encoded_secret_test = secret == "a+b&c=d";
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            assert!(request.url().contains("current_version=0"));
            assert!(request.url().contains("user_agent=fixture"));
            assert!(request.url().contains("cdk="));
            if encoded_secret_test {
                assert!(request.url().contains("cdk=a%2Bb%26c%3Dd"));
                assert!(!request.url().contains("&c=d"));
            }
            request
                .respond(tiny_http::Response::from_string(body).with_status_code(status))
                .unwrap();
        });
        let result = latest(
            &Agent::new_with_defaults(),
            &endpoint,
            "fixture",
            &secret,
            "0",
        );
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

    fn seed_snapshot(dest: &Path) {
        for (name, content) in snapshot_entries() {
            let path = dest.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        fs::write(dest.join(MARKER), r#"{"version":"v1"}"#).unwrap();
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

    #[test]
    fn successful_api_and_encoded_cdk() {
        let release = api_reply(200, r#"{"code":0,"data":{"version_name":"2026-10-09","url":"https://mirrorchyan.com/package.zip"}}"#, "a+b&c=d").unwrap();
        assert_eq!(release.version_name, "2026-10-09");
        assert!(download_url(&release).is_ok());
    }

    #[test]
    fn api_errors_do_not_echo_secrets() {
        let error = api_reply(403, r#"{"code":7002,"msg":"SECRET"}"#, "SECRET")
            .err()
            .unwrap();
        assert!(error.to_string().contains("7002"));
        assert!(!format!("{error:?}").contains("SECRET"));
        assert!(api_reply(200, "not JSON SECRET", "SECRET").is_err());
        assert!(api_reply(302, "SECRET", "SECRET").is_err());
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
    fn legacy_reads_both_layouts_without_rewriting_them() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        assert!(legacy(root).unwrap().is_none());
        let resource = root.join("resource");
        fs::create_dir(&resource).unwrap();
        assert_eq!(legacy(root).unwrap(), Some((resource.clone(), None)));
        seed_snapshot(root);
        assert_eq!(legacy(root).unwrap(), Some((resource, Some("v1".into()))));
        let dir = root.join("snapshot-current");
        seed_snapshot(&dir);
        fs::write(root.join("current.json"), r#""snapshot-current""#).unwrap();
        assert_eq!(
            legacy(root).unwrap(),
            Some((dir.join("resource"), Some("v1".into())))
        );
        let copy = tempfile::tempdir().unwrap();
        copy_legacy(&dir.join("resource"), copy.path()).unwrap();
        fs::write(dir.join("resource/tasks.json"), "{}").unwrap();
        assert!(legacy(root).is_err());
        full(copy.path(), "v1").unwrap();
    }

    #[test]
    fn only_usable_selected_resources_can_mask_an_update_failure() -> Result<()> {
        use std::cell::Cell;

        use crate::{Credential, CredentialError, Error, Manager, Source, UpdateMode};

        struct MissingCdk(Cell<usize>);
        impl Credential for &MissingCdk {
            fn resolve(&self, _: &'static str) -> Result<Option<Cow<'_, str>>, CredentialError> {
                self.0.set(self.0.get() + 1);
                Ok(None)
            }
        }
        let cdk = MissingCdk(Cell::new(0));
        let agent = Agent::new_with_defaults();
        let tmp = tempfile::tempdir()?;
        let manager = Manager::new(
            tmp.path(),
            &tmp.path().join("cache"),
            Source::MirrorChyan(MirrorChyan {
                agent: &agent,
                client: "fixture",
                cdk: Box::new(&cdk),
            }),
        )?
        .with_check_interval(Duration::from_secs(600));
        seed_snapshot(&tmp.path().join("MaaResource"));
        assert!(matches!(
            manager.update(UpdateMode::Force),
            Err(Error::Update(_))
        ));
        seed_snapshot(&manager.legacy);
        assert!(manager.acquire()?.is_some());
        assert_eq!(cdk.0.get(), 1);
        assert!(matches!(
            manager.update(UpdateMode::Force),
            Err(Error::UpdateWithFallback(_))
        ));
        let writer = manager.store.writer()?.context("writer")?;
        let stage = crate::store::Staging::new(&writer)?;
        copy_legacy(&manager.legacy.join("resource"), &stage.resource)?;
        let revision = crate::Revision::MirrorChyan {
            version: "v1".into(),
        };
        stage.publish(&writer, revision, true)?;
        manager.update(UpdateMode::Automatic)?;
        assert!(matches!(
            manager.update(UpdateMode::Force),
            Err(Error::Busy)
        ));
        drop(writer);
        manager.update(UpdateMode::Automatic)?;
        assert_eq!(cdk.0.get(), 2);
        assert!(matches!(
            manager.update(UpdateMode::Force),
            Err(Error::UpdateWithFallback(_))
        ));
        assert_eq!(cdk.0.get(), 3);
        let active = manager.acquire()?.context("active snapshot")?;
        fs::write(active.resource_dir().join("tasks.json"), "{}")?;
        assert!(matches!(
            manager.update(UpdateMode::Automatic),
            Err(Error::Update(_))
        ));
        Ok(())
    }

    #[test]
    fn incremental_archive_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let package = tmp.path().join("resource.zip");
        let mut entries = snapshot_entries();
        entries.push(("changes.json", "{}"));
        archive(&package, &entries);
        let error = check_archive(&package).unwrap_err();
        assert!(error.to_string().contains("incremental archive"));
    }

    #[test]
    fn traversal_in_otherwise_valid_archive_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let package = tmp.path().join("resource.zip");
        let mut entries = snapshot_entries();
        entries.push(("../../escape", "bad"));
        archive(&package, &entries);
        let error = check_archive(&package).unwrap_err();
        assert!(error.to_string().contains("Unsafe path"));
        assert!(!tmp.path().join("escape").exists());
    }

    #[test]
    fn incomplete_or_invalid_snapshot_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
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
            let error = check_archive(&package).unwrap_err();
            assert!(error.to_string().contains(context), "{error:#}");
            let detail = format!("{error:#}").replace('\\', "/");
            let path = if index == 7 {
                "resource/template"
            } else {
                entries[index].0
            };
            assert!(detail.contains(path), "{error:#}");
        }
        for missing in 0..snapshot_entries().len() {
            let mut entries = snapshot_entries();
            let (name, _) = entries.remove(missing);
            archive(&package, &entries);
            let error = check_archive(&package).unwrap_err();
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
        }
    }

    #[test]
    fn duplicate_archive_names_are_rejected_before_extraction() {
        let tmp = tempfile::tempdir().unwrap();
        let package = tmp.path().join("resource.zip");
        archive(&package, &[
            ("resource/one", "first"),
            ("resource/two", "second"),
        ]);
        // ZipWriter rejects duplicates, so edit both the local and central names in the fixture.
        let mut bytes = fs::read(&package).unwrap();
        while let Some(pos) = bytes.windows(12).position(|s| s == b"resource/two") {
            bytes[pos..pos + 12].copy_from_slice(b"resource/one");
        }
        fs::write(&package, bytes).unwrap();
        let error = extract(&package, tmp.path()).unwrap_err();
        assert!(error.to_string().contains("Duplicate file names"));
        assert!(!tmp.path().join("one").exists());
    }

    #[test]
    fn archive_rejects_collisions_and_nested_parent_components() {
        let tmp = tempfile::tempdir().unwrap();
        let package = tmp.path().join("resource.zip");
        for path in [
            "resource/./tasks.json",
            "resource/../outside",
            "/resource/absolute",
            "resource/NUL.txt",
            "resource/.git/config",
            "resource/template",
        ] {
            let mut entries = snapshot_entries();
            entries.push((path, "unexpected"));
            archive(&package, &entries);
            assert!(check_archive(&package).is_err(), "{path}");
        }
    }

    #[test]
    fn fetch_follows_download_redirect_and_materializes_full_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let package = tmp.path().join("source.zip");
        archive(&package, &snapshot_entries());
        let bytes = fs::read(package).unwrap();
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/latest", server.server_addr());
        let initial = format!("http://{}/download?token=SECRET", server.server_addr());
        let worker = thread::spawn(move || {
            let request = server.recv().unwrap();
            assert!(request.url().contains("current_version=0"));
            let reply = serde_json::json!({
                "code": 0, "data": { "version_name": "v1", "url": initial },
            });
            request
                .respond(tiny_http::Response::from_string(reply.to_string()))
                .unwrap();
            let request = server.recv().unwrap();
            assert_eq!(request.url(), "/download?token=SECRET");
            request
                .respond(tiny_http::Response::empty(302).with_header(
                    tiny_http::Header::from_bytes("Location", "/resource.zip").unwrap(),
                ))
                .unwrap();
            let request = server.recv().unwrap();
            assert_eq!(request.url(), "/resource.zip");
            request
                .respond(tiny_http::Response::from_data(bytes))
                .unwrap();
        });
        let fetched = fetch_at(
            &Agent::new_with_defaults(),
            &endpoint,
            "fixture",
            "test-key",
            None,
        )
        .unwrap()
        .unwrap();
        worker.join().unwrap();
        assert_eq!(fetched.version(), "v1");
        let store = crate::store::Store::new(tmp.path().join("installed"));
        let acquire = || crate::Snapshot::new(store.acquire().unwrap().unwrap()).unwrap();
        let writer = store.writer().unwrap().unwrap();
        let staging = crate::store::Staging::new(&writer).unwrap();
        let revision = || crate::Revision::MirrorChyan {
            version: "v1".into(),
        };
        fetched.materialize(&staging.resource).unwrap();
        staging.publish(&writer, revision(), true).unwrap();
        let old = acquire();
        full(old.resource_dir(), "v1").unwrap();
        let staging = crate::store::Staging::new(&writer).unwrap();
        fs::write(staging.resource.join("version.json"), "{}").unwrap();
        assert!(staging.publish(&writer, revision(), true).is_err());
        let current = acquire();
        assert_eq!(current.resource_dir(), old.resource_dir());
        full(current.resource_dir(), "v1").unwrap();
    }

    #[test]
    fn download_errors_do_not_echo_signed_urls() {
        let tmp = tempfile::tempdir().unwrap();
        let agent: Agent = Agent::config_builder().https_only(true).build().into();
        let error = download_archive(
            &agent,
            "http://example.org/archive?token=SECRET",
            &tmp.path().join("download"),
        )
        .unwrap_err();
        assert!(error.to_string().contains("Network error"));
        assert_eq!(error.chain().count(), 1);
        assert!(!format!("{error:?}").contains("SECRET"));
    }

    #[test]
    fn download_io_errors_keep_category_without_urls() {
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
            &Agent::new_with_defaults(),
            &url,
            &tmp.path().join("missing/archive"),
        )
        .unwrap_err();
        worker.join().unwrap();
        assert!(error.to_string().contains("I/O error"));
        assert_eq!(error.chain().count(), 1);
        assert!(!format!("{error:?}").contains("SECRET"));
    }

    #[test]
    fn stalled_body_read_is_bounded() {
        use std::{net::TcpListener, time::Instant};
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let initial = format!("http://{}/download", server.local_addr().unwrap());
        let worker = thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nx")
                .unwrap();
            stream.flush().unwrap();
            thread::sleep(Duration::from_millis(300));
        });
        let tmp = tempfile::tempdir().unwrap();
        let agent: Agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_millis(50)))
            .build()
            .into();
        let start = Instant::now();
        assert!(download_archive(&agent, &initial, &tmp.path().join("download")).is_err());
        assert!(start.elapsed() < Duration::from_millis(250));
        worker.join().unwrap();
    }

    #[test]
    fn malformed_pointer_cannot_escape_snapshot_root() {
        let tmp = tempfile::tempdir().unwrap();
        for name in [
            "../snapshot-outside",
            "/snapshot-absolute",
            "snapshot-a/../../escape",
        ] {
            fs::write(
                tmp.path().join("current.json"),
                serde_json::to_vec(name).unwrap(),
            )
            .unwrap();
            assert!(legacy(tmp.path()).is_err());
        }
    }

    #[test]
    fn cdk_is_not_logged_at_trace() {
        const SECRET: &str = "TRACE-TEST-CDK-DO-NOT-LOG";
        if std::env::var_os("MAA_MIRROR_LOG_CHILD").is_some() {
            // Match the CLI's transport logging cap: wire-level traces include query strings.
            env_logger::Builder::new()
                .filter_level(log::LevelFilter::Trace)
                .filter_module("ureq", log::LevelFilter::Debug)
                .init();
            assert!(
                api_reply(
                    403,
                    r#"{"code":7002,"msg":"TRACE-TEST-CDK-DO-NOT-LOG"}"#,
                    SECRET
                )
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
                &Agent::new_with_defaults(),
                &url,
                &tmp.path().join("archive"),
            )
            .unwrap();
            worker.join().unwrap();
            return;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "mirrorchyan::tests::cdk_is_not_logged_at_trace",
                "--nocapture",
            ])
            .env("MAA_MIRROR_LOG_CHILD", "1")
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

    #[test]
    fn missing_metadata_or_http_error_is_not_success() {
        assert!(api_reply(503, r#"{"code":0,"data":{"version_name":"v1"}}"#, "fake").is_err());
        assert!(api_reply(200, r#"{"code":0,"data":{"version_name":""}}"#, "fake").is_err());
        assert!(api_reply(200, r#"{"code":0}"#, "fake").is_err());
    }

    #[test]
    fn split_hotfix_layout_without_core_config_is_valid() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("installed");
        let package = tmp.path().join("resource.zip");
        let mut entries = snapshot_entries();
        entries[1].0 = "resource/tasks/hotfix/ocr_replace.json";
        archive(&package, &entries);
        let resource = dest.join("resource");
        fs::create_dir_all(&resource).unwrap();
        extract(&package, &resource).unwrap();
        full(&resource, "v1").unwrap();
        assert!(!resource.join("config.json").exists());
        assert!(!resource.join("tasks.json").exists());
        entries[1].1 = "not json";
        archive(&package, &entries);
        let error = check_archive(&package).unwrap_err();
        assert!(
            error
                .to_string()
                .replace('\\', "/")
                .contains("tasks/hotfix/ocr_replace.json")
        );
        full(&resource, "v1").unwrap();
    }

    #[test]
    fn corrupt_zip_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("bad.zip");
        fs::write(&archive, b"truncated archive").unwrap();
        assert!(check_archive(&archive).is_err());
    }

    #[test]
    fn symlink_archive_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("links.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        for (name, body) in snapshot_entries() {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.add_symlink(
            "resource/link",
            "../../outside",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.finish().unwrap();
        let error = check_archive(&archive).unwrap_err();
        assert!(error.to_string().contains("symlink"));
        assert!(!tmp.path().join("outside").exists());
    }

    #[test]
    fn up_to_date_check_does_not_request_full_download() {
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
        let result = fetch_at(
            &Agent::new_with_defaults(),
            &endpoint,
            "fixture",
            "test-key",
            Some("v1"),
        )
        .unwrap();
        worker.join().unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn new_version_requests_full_snapshot_and_redacts_auth_failure() {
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
        let error = fetch_at(
            &Agent::new_with_defaults(),
            &endpoint,
            "fixture",
            "test-key",
            Some("v1"),
        )
        .err()
        .unwrap();
        worker.join().unwrap();
        assert!(!format!("{error:?}").contains("test-key"));
    }
}
