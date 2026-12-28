//! The ModAVDExtras library for the official Android Emulator.

use std::{borrow::Cow, env::consts, fs, iter};

use anyhow::Result;
use log::warn;
use maa_config::profile::avd_extras;
use maa_installer::{
    download::{DownloadOptions, download},
    installer::{InstallerStyle, rewrite_github_url},
    verify::digest::DigestVerifier,
};
use serde_json::{Map, Value};
use sha2::Sha256;

use crate::context::AppContext;

const VERSION: &str = "v1.0.2";

/// Returns the connection options if a build is available for this host.
pub async fn extras(cx: &AppContext) -> Option<Map<String, Value>> {
    let sha256 = match (consts::OS, consts::ARCH) {
        ("linux", "x86_64") => "a13cc23d95316cbfcbcaf491addbfe51cf610eafce1b5822725538ba61ea57fa",
        ("macos", "aarch64") => "2837442bf8c101bf788ab1851f4da129832199c5e0026b9aaa0b3dccd2fc693c",
        ("windows", "x86_64") => "e6afae1a809304a2c03ef1c7c7ef2cf73fab86f3a17870972ae725a2c1a65a54",
        _ => return None,
    };
    match install(cx, sha256).await {
        Ok(options) => Some(options),
        Err(error) => {
            let reason = error.root_cause();
            warn!(
                "Failed to download ModAVDExtras: {reason}. Taking screenshots with ADB, which is slower"
            );
            None
        }
    }
}

async fn install(cx: &AppContext, sha256: &str) -> Result<Map<String, Value>> {
    let root = cx.dirs().data().join("modavd").join(VERSION);
    let dir = root.join("extras");
    let name = format!("{}modavd_extras{}", consts::DLL_PREFIX, consts::DLL_SUFFIX);
    let library = dir.join(&name);
    if !library.is_file() {
        let url =
            format!("https://github.com/ModAVD/ModAVDExtras/releases/download/{VERSION}/{name}");
        let url = cx
            .config()?
            .github_proxy()
            .and_then(|proxy| rewrite_github_url(&url, proxy))
            .unwrap_or(url);
        let options = DownloadOptions::<iter::Empty<Cow<str>>>::new(url.into(), 0, None)
            .with_display_url(format!("ModAVDExtras {VERSION}"));
        // Concurrent invocations must not share the downloader's .partial file.
        fs::create_dir_all(&dir)?;
        let staging = tempfile::tempdir_in(&dir)?;
        let file = staging.path().join(name);
        download(
            cx.http()?,
            options,
            &file,
            &InstallerStyle::default(),
            DigestVerifier::<Sha256>::from_hex_str(sha256)?,
        )
        .await?;
        maa_atomic_fs::copy(file, library)?;
    }
    Ok(avd_extras(&root)?)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn verifies_before_installing_and_reuses_the_library() -> Result<()> {
        const SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let tmp = tempfile::tempdir()?;
        let cx = AppContext::for_test_at(tmp.path());
        let root = cx.dirs().data().join("modavd").join(VERSION);
        let name = format!("{}modavd_extras{}", consts::DLL_PREFIX, consts::DLL_SUFFIX);
        let library = root.join("extras").join(&name);
        let server = tiny_http::Server::http("127.0.0.1:0").map_err(anyhow::Error::from_boxed)?;
        fs::create_dir(cx.dirs().config())?;
        fs::write(
            cx.dirs().config().join("cli.toml"),
            format!("github_proxy = 'http://{}'", server.server_addr()),
        )?;
        let worker = std::thread::spawn(move || -> std::io::Result<()> {
            for body in ["wrong", "abc"] {
                let request = server.recv()?;
                assert_eq!(
                    request.url(),
                    format!(
                        "/https://github.com/ModAVD/ModAVDExtras/releases/download/{VERSION}/{name}"
                    )
                );
                request.respond(tiny_http::Response::from_string(body))?;
            }
            Ok(())
        });
        let error = install(&cx, SHA256).await.unwrap_err();
        assert!(error.to_string().contains("digest mismatch"), "{error}");
        assert!(!library.exists());
        let options = install(&cx, SHA256).await?;
        assert_eq!(options["root"], serde_json::json!(root));
        assert_eq!(fs::read(library)?, b"abc");
        // With the server gone, another request would fail.
        worker
            .join()
            .expect("the local server must serve both requests")?;
        assert_eq!(install(&cx, SHA256).await?, options);
        Ok(())
    }
}
