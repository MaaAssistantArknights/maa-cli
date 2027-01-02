//! Opt-in `MirrorChyan` delivery of full `MaaResource` snapshots.
use std::{fs, path::Path};

use anyhow::{Context, Result, anyhow, bail};
use indicatif::ProgressBar;
use maa_config::cli::resource::MirrorChyanConfig;
use maa_installer::download::{Download, download};
use maa_snapshot::{Snapshot, Store};
use reqwest::Client;
use serde::Deserialize;

use crate::{
    context::{AppContext, http_client},
    installer::{core_files, download::progress, extract},
};

const ENDPOINT: &str = "https://mirrorchyan.com/api/resources/MaaResource/latest";

pub(super) async fn update(
    cx: &AppContext,
    config: &MirrorChyanConfig,
    store: &Store,
    is_auto: bool,
) -> Result<()> {
    let api = http_client(true)?;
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
    let previous = store.current()?;
    let cdk = config
        .cdk
        .get_with_desc("MirrorChyan CDK", cx.batch())
        .map_err(|_| anyhow!("Could not resolve MirrorChyan CDK"))?
        .filter(|s| !s.trim().is_empty())
        .context("MirrorChyan CDK is not configured")?;
    log::info!("Checking MaaResource updates via MirrorChyan...");
    let release = Release::latest(agent, endpoint, cdk.trim()).await?;
    if release.is_current(previous.as_ref()) {
        return Ok(store.gc()?);
    }
    let temp = tempfile::tempdir()?;
    let dest = temp.path().join("resource.zip");
    let archive = release.download(agent, &dest, is_auto).await?;
    let core = core_files::store(cx.dirs()).current().ok().flatten();
    let sources: Vec<_> = previous.iter().chain(&core).collect();
    release.install(store, archive.path(), &sources)?;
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

impl Release {
    async fn latest(agent: &Client, endpoint: &str, cdk: &str) -> Result<Self> {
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

    fn is_current(&self, snapshot: Option<&Snapshot>) -> bool {
        snapshot.is_some_and(|s| {
            read_version(s.path()).is_ok_and(|version| version == self.version_name)
        })
    }

    async fn download(&self, agent: &Client, dest: &Path, is_auto: bool) -> Result<Download> {
        let url = self.download_url()?;
        log::info!("Downloading MirrorChyan MaaResource...");
        let progress = if is_auto {
            ProgressBar::hidden()
        } else {
            progress("MirrorChyan MaaResource")
        };
        let result = download(agent, url, dest, (), &progress).await;
        progress.finish_and_clear();
        // Signed URLs may appear in the underlying error chain.
        result.map_err(|error| anyhow!("MirrorChyan resource download failed: {}", error.kind()))
    }

    /// Extracts a full package and makes it the current version of the resources.
    fn install(&self, store: &Store, archive: &Path, sources: &[&Snapshot]) -> Result<()> {
        let mut writer = store.create()?;
        extract(
            archive,
            &mut writer,
            sources,
            |path| path.starts_with("resource").then(|| path.to_owned()),
            false,
        )?;
        let actual = read_version(writer.path())?;
        if actual != self.version_name {
            bail!(
                "Resource version mismatch: expected {:?}, found {actual:?}",
                self.version_name
            );
        }
        Ok(writer.publish(&format!("mirrorchyan-{}", self.version_number))?)
    }

    fn download_url(&self) -> Result<&str> {
        self.url
            .as_deref()
            .filter(|s| !s.is_empty())
            .context("MirrorChyan returned no download URL; check your CDK and download quota")
    }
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
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    // Unwraps below assert that local fixtures and test server setup succeed;
    // they never process a user's credentials or production resource files.
    use std::{
        io::Write,
        thread::{self, JoinHandle},
        time::Duration,
    };

    use maa_config::cli::secret::Secret;
    use tiny_http::{Response, ResponseBox, Server};

    use super::*;

    /// Serves the responses in order and returns the requested paths when joined.
    fn serve(
        responses: impl FnOnce(&str) -> Vec<ResponseBox>,
    ) -> (String, JoinHandle<Vec<String>>) {
        let server = Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.server_addr());
        let responses = responses(&url);
        let worker = thread::spawn(move || {
            let mut paths = Vec::new();
            for response in responses {
                let request = server
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap()
                    .expect("missing request");
                assert!(request.headers().iter().all(|h| !h.field.equiv("Referer")));
                paths.push(request.url().to_owned());
                request.respond(response).unwrap();
            }
            paths
        });
        (url, worker)
    }

    fn release_reply(version: &str, url: &str) -> ResponseBox {
        let reply = serde_json::json!({"code": 0, "data": {
            "version_number": 381,
            "version_name": version,
            "url": format!("{url}/resource.zip"),
        }});
        Response::from_string(reply.to_string()).boxed()
    }

    async fn api_reply(status: u16, body: &str, cdk: &str) -> Result<Release> {
        let (url, worker) =
            serve(|_| vec![Response::from_string(body).with_status_code(status).boxed()]);
        let api = http_client(false).unwrap();
        let result = Release::latest(&api, &format!("{url}/latest"), cdk).await;
        let query = format!(
            "/latest?current_version=&cdk={}&user_agent=maa-cli",
            cdk.replace('+', "%2B")
                .replace('&', "%26")
                .replace('=', "%3D")
        );
        assert_eq!(worker.join().unwrap(), [query]);
        result
    }

    async fn update_from(url: &str, cx: &AppContext, store: &Store) -> Result<()> {
        let config = MirrorChyanConfig {
            cdk: Secret::Plain("test-key".into()),
        };
        let api = http_client(false)?;
        update_at(&config, true, cx, store, &api, &format!("{url}/latest")).await
    }

    const TASKS: &str = "not checked by the installer";

    fn snapshot_entries() -> Vec<(&'static str, &'static str)> {
        vec![
            ("resource/version.json", r#"{"last_updated":"v1"}"#),
            ("resource/tasks.json", TASKS),
        ]
    }

    fn release(url: Option<String>) -> Release {
        Release {
            version_number: 1,
            version_name: "v1".into(),
            url,
        }
    }

    fn seed_snapshot(dir: &Path) -> Store {
        let store = Store::new(dir.join("store"));
        let package = dir.join("seed.zip");
        archive(&package, &snapshot_entries());
        release(None).install(&store, &package, &[]).unwrap();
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
        let body = r#"{"code":0,"data":{"version_number":381,"version_name":"2026-10-09","url":"https://mirrorchyan.com/package.zip"}}"#;
        let release = api_reply(200, body, "a+b&c=d").await.unwrap();
        assert_eq!(release.version_number, 381);
        assert_eq!(release.version_name, "2026-10-09");
        assert!(release.download_url().is_ok());
    }

    #[tokio::test]
    async fn api_errors_do_not_echo_secrets() {
        for (status, body, message) in [
            (403, r#"{"code":7002,"msg":"SECRET"}"#, "7002"),
            (200, "not JSON SECRET", "Invalid MirrorChyan response"),
            (302, "SECRET", "Invalid MirrorChyan response"),
            (
                503,
                r#"{"code":0,"data":{"version_number":381,"version_name":"v1"}}"#,
                "HTTP 503",
            ),
            (200, r#"{"code":0}"#, "no release data"),
        ] {
            let error = format!(
                "{:?}",
                api_reply(status, body, "SECRET").await.err().unwrap()
            );
            assert!(error.contains(message), "{error}");
            assert!(!error.contains("SECRET"), "{error}");
        }
    }

    #[test]
    fn missing_download_url_is_rejected() {
        for url in [None, Some(String::new())] {
            assert!(release(url).download_url().is_err());
        }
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
            let previous = store.current().unwrap().unwrap();
            assert!(
                release(None)
                    .install(&store, &package, &[&previous])
                    .is_err()
            );
            assert_unchanged(&store);
        }
    }

    #[test]
    fn installs_only_regular_resource_files() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let package = tmp.path().join("resource.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&package).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, body) in snapshot_entries()
            .into_iter()
            .chain([("outside", "ignored")])
        {
            zip.start_file(name, options).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.add_symlink("resource/link", "tasks.json", options)
            .unwrap();
        zip.finish().unwrap();

        release(None).install(&store, &package, &[]).unwrap();
        assert_unchanged(&store);
        let current = store.current().unwrap().unwrap();
        assert_eq!(current.name(), "mirrorchyan-1");
        assert_eq!(current.index().unwrap().len(), snapshot_entries().len());
        assert!(!current.path().join("outside").exists());
        let link = current.path().join("resource/link").symlink_metadata();
        assert_eq!(link.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }

    #[tokio::test]
    async fn download_follows_redirects() {
        let tmp = tempfile::tempdir().unwrap();
        let (url, worker) = serve(|_| {
            let location = tiny_http::Header::from_bytes("Location", "/resource.zip").unwrap();
            vec![
                Response::empty(302).with_header(location).boxed(),
                Response::from_string("archive").boxed(),
            ]
        });
        let archive = release(Some(format!("{url}/download?token=SECRET")))
            .download(
                &http_client(false).unwrap(),
                &tmp.path().join("download.zip"),
                false,
            )
            .await
            .unwrap();
        assert_eq!(fs::read(archive.path()).unwrap(), b"archive");
        let paths = worker.join().unwrap();
        assert_eq!(paths, ["/download?token=SECRET", "/resource.zip"]);
    }

    #[tokio::test]
    async fn download_errors_keep_category_without_signed_urls() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("archive");
        fs::create_dir(&dest).unwrap();
        let (url, worker) = serve(|_| vec![Response::from_string("archive").boxed()]);
        // The first client refuses HTTP. The second one cannot replace a directory.
        for (https_only, category) in [(true, "Network error"), (false, "I/O error")] {
            let error = release(Some(format!("{url}/archive?token=SECRET")))
                .download(&http_client(https_only).unwrap(), &dest, false)
                .await
                .unwrap_err();
            assert!(error.to_string().contains(category), "{error}");
            assert_eq!(error.chain().count(), 1);
            assert!(!format!("{error:?}").contains("SECRET"));
        }
        worker.join().unwrap();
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
            let body = format!(r#"{{"code":7002,"msg":"{SECRET}"}}"#);
            assert!(api_reply(403, &body, SECRET).await.is_err());
            let (url, worker) = serve(|_| vec![Response::from_string("archive").boxed()]);
            let url = format!("{url}/resource.zip?token={SECRET}");
            let tmp = tempfile::tempdir().unwrap();
            release(Some(url))
                .download(
                    &http_client(false).unwrap(),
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
    async fn migrates_legacy_mirrorchyan_snapshot_only_after_validation() -> Result<()> {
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
        for (path, body) in snapshot_entries() {
            fs::write(legacy.join(path), body)?;
        }

        let package = tmp.path().join("resource.zip");
        archive(&package, &snapshot_entries());
        let stale = fs::read(&package)?;
        archive(&package, &[
            ("resource/version.json", r#"{"last_updated":"v2"}"#),
            ("resource/renamed.json", TASKS),
        ]);
        let fresh = fs::read(package)?;
        let (url, worker) = serve(|url| {
            vec![
                // The package is still v1 despite the stale v2 in current.json.
                release_reply("v1", url),
                release_reply("v2", url),
                Response::from_data(stale).boxed(),
                release_reply("v2", url),
                Response::from_data(fresh).boxed(),
            ]
        });
        let update = || update_from(&url, &cx, &store);
        update().await?;
        assert_eq!(store.current()?.unwrap().path(), legacy);
        assert!(record.is_file());
        let error = update().await.unwrap_err();
        assert!(error.to_string().contains("Resource version mismatch"));
        assert!(record.is_file());
        assert!(!root.join("current").exists());
        assert_unchanged(&store);

        update().await?;
        assert_eq!(worker.join().unwrap().len(), 5);
        let current = store.current()?.unwrap();
        assert_eq!(current.path(), root.join("snapshots/mirrorchyan-381"));
        assert!(!record.exists());
        assert_eq!(read_version(current.path())?, "v2");
        assert_eq!(
            fs::read_to_string(current.path().join("resource/renamed.json"))?,
            TASKS
        );
        Ok(())
    }

    #[tokio::test]
    async fn matching_version_keeps_a_git_snapshot() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cx = AppContext::for_test_at(tmp.path());
        let store = super::super::store(cx.dirs());
        let mut writer = store.create()?;
        for (path, body) in snapshot_entries() {
            writer.write(Path::new(path), body.as_bytes(), &[])?;
        }
        writer.publish("git-abc")?;

        // Matching versions need no download URL.
        let body = r#"{"code":0,"data":{"version_number":381,"version_name":"v1"}}"#;
        let (url, worker) = serve(|_| vec![Response::from_string(body).boxed()]);
        update_from(&url, &cx, &store).await?;
        worker.join().unwrap();
        assert_eq!(store.current()?.unwrap().name(), "git-abc");
        Ok(())
    }

    #[tokio::test]
    async fn missing_local_version_replaces_the_snapshot() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cx = AppContext::for_test_at(tmp.path());
        let store = super::super::store(cx.dirs());
        let mut writer = store.create()?;
        writer.write(Path::new("resource/git-only"), b"old".as_slice(), &[])?;
        writer.publish("unversioned")?;

        let package = tmp.path().join("resource.zip");
        archive(&package, &snapshot_entries());
        let package = fs::read(package)?;
        let (url, worker) = serve(|url| {
            vec![
                release_reply("v1", url),
                Response::from_data(package).boxed(),
            ]
        });
        update_from(&url, &cx, &store).await?;
        worker.join().unwrap();
        assert_unchanged(&store);
        let current = store.current()?.unwrap();
        assert_eq!(current.name(), "mirrorchyan-381");
        assert!(!current.path().join("resource/git-only").exists());
        Ok(())
    }
}
