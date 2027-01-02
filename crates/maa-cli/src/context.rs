use std::{sync::OnceLock, time::Duration};

use anyhow::{Context, Result};
use maa_config::cli::CLIConfig;
use maa_dirs::Dirs;
use maa_question::Resolver;

use crate::{CLI_VERSION_STR, config::FindFileOrDefault};

/// The directories, the CLI config, the HTTP client and the way to answer questions of one
/// invocation of `maa`.
///
/// The CLI config is read when it is used for the first time, so that a broken file only blocks the
/// commands that need it.
pub(crate) struct AppContext {
    dirs: Dirs,
    batch: bool,
    config: OnceLock<CLIConfig>,
    http: OnceLock<reqwest::Client>,
}

impl AppContext {
    pub fn new(dirs: Dirs, batch: bool) -> Self {
        Self {
            dirs,
            batch,
            config: OnceLock::new(),
            http: OnceLock::new(),
        }
    }

    pub fn dirs(&self) -> &Dirs {
        &self.dirs
    }

    /// Returns whether commands must not ask questions.
    pub fn batch(&self) -> bool {
        self.batch
    }

    pub fn config(&self) -> Result<&CLIConfig> {
        if let Some(config) = self.config.get() {
            return Ok(config);
        }
        let config = CLIConfig::find_file_or_default(self.dirs.config().join("cli"))
            .context("Failed to load CLI config")?;
        Ok(self.config.get_or_init(|| config))
    }

    /// Returns the HTTP client shared by the command.
    pub fn http(&self) -> Result<&reqwest::Client> {
        if let Some(http) = self.http.get() {
            return Ok(http);
        }
        let http = http_client(false)?;
        Ok(self.http.get_or_init(|| http))
    }

    /// Returns the resolver for questions of commands, which uses the defaults in batch mode.
    pub fn resolver(&self) -> Resolver<'static> {
        if self.batch {
            Resolver::batch()
        } else {
            Resolver::stdio()
        }
    }

    /// Creates a context in batch mode with the directories `data`, `config`, `cache` and `state`
    /// under `root`.
    #[cfg(test)]
    pub fn for_test_at(root: &std::path::Path) -> Self {
        let dirs = Dirs::from_roots(
            root.join("data"),
            root.join("config"),
            root.join("cache"),
            root.join("state"),
        );
        Self::new(dirs, true)
    }
}

/// Uses system certificates except on Android, where only apps can access them.
pub(crate) fn http_client(https_only: bool) -> Result<reqwest::Client> {
    let builder = reqwest::Client::builder()
        .user_agent(format!("maa-cli/{CLI_VERSION_STR}"))
        .https_only(https_only)
        .referer(false)
        .connect_timeout(Duration::from_secs(30))
        // A download can take as long as necessary while data arrives.
        .read_timeout(Duration::from_secs(30));
    #[cfg(target_os = "android")]
    let builder = builder.tls_backend_preconfigured(android_tls()?);
    Ok(builder.build()?)
}

/// Creates the Android TLS configuration with bundled public root certificates.
#[cfg(target_os = "android")]
pub(crate) fn android_tls() -> Result<rustls::ClientConfig, rustls::Error> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Ok(rustls::ClientConfig::builder_with_provider(
        rustls::crypto::aws_lc_rs::default_provider().into(),
    )
    .with_safe_default_protocol_versions()?
    .with_root_certificates(roots)
    .with_no_client_auth())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn agent_timeouts() -> Result<()> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/", listener.local_addr()?);
        let start = tokio::time::Instant::now();
        let request = http_client(false)?.get(url).send();
        let result = tokio::time::timeout(Duration::from_secs(31), request).await?;
        assert!(result.is_err_and(|e| e.is_timeout()));
        assert_eq!(start.elapsed(), Duration::from_secs(30));
        Ok(())
    }

    #[test]
    fn config_is_read_once_when_it_is_needed() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("config/cli.toml");
        fs::create_dir_all(tmp.path().join("config"))?;
        let cx = AppContext::for_test_at(tmp.path());

        fs::write(&path, "[")?;
        assert!(cx.config().is_err());
        cx.http()?;

        fs::write(&path, "hot_update.check_interval = 0")?;
        cx.config()?;
        fs::write(&path, "")?;
        assert!(cx.config()?.hot_update_config().check_interval().is_none());
        let fresh = AppContext::for_test_at(tmp.path());
        assert!(
            fresh
                .config()?
                .hot_update_config()
                .check_interval()
                .is_some()
        );
        Ok(())
    }
}
