//! The `ModAVDExtras` library for the official Android Emulator.

use std::{borrow::Cow, env::consts, fs, iter};

use anyhow::Result;
use log::warn;
use maa_installer::{
    download::{DownloadOptions, download},
    installer::{InstallerStyle, rewrite_github_url},
    verify::digest::DigestVerifier,
};
use maa_str_ext::ToUtf8String;
use sha2::Sha256;

use crate::context::AppContext;

const VERSION: &str = "v1.0.2";

/// Returns the library root if a build is available for this host.
pub async fn extras(cx: &AppContext) -> Option<String> {
    #[rustfmt::skip]
    let sha256: [u8; 32] = match (consts::OS, consts::ARCH) {
        ("linux", "x86_64") => [
            0xa1, 0x3c, 0xc2, 0x3d, 0x95, 0x31, 0x6c, 0xbf,
            0xcb, 0xca, 0xf4, 0x91, 0xad, 0xdb, 0xfe, 0x51,
            0xcf, 0x61, 0x0e, 0xaf, 0xce, 0x1b, 0x58, 0x22,
            0x72, 0x55, 0x38, 0xba, 0x61, 0xea, 0x57, 0xfa,
        ],
        ("macos", "aarch64") => [
            0x28, 0x37, 0x44, 0x2b, 0xf8, 0xc1, 0x01, 0xbf,
            0x78, 0x8a, 0xb1, 0x85, 0x1f, 0x4d, 0xa1, 0x29,
            0x83, 0x21, 0x99, 0xc5, 0xe0, 0x02, 0x6b, 0x9a,
            0xaa, 0x0b, 0x3d, 0xcc, 0xd2, 0xfc, 0x69, 0x3c,
        ],
        ("windows", "x86_64") => [
            0xe6, 0xaf, 0xae, 0x1a, 0x80, 0x93, 0x04, 0xa2,
            0xc0, 0x3e, 0xf1, 0xc7, 0xc7, 0xef, 0x2c, 0xf7,
            0x3f, 0xab, 0x86, 0xf3, 0xa1, 0x78, 0x70, 0x97,
            0x2a, 0xe7, 0x25, 0xa2, 0xc1, 0xa6, 0x5a, 0x54,
        ],
        _ => return None,
    };
    match install(cx, sha256).await {
        Ok(root) => Some(root),
        Err(error) => {
            let reason = error.root_cause();
            warn!(
                "Failed to download ModAVDExtras: {reason}. Taking screenshots with ADB, which is slower"
            );
            None
        }
    }
}

async fn install(cx: &AppContext, sha256: [u8; 32]) -> Result<String> {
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
            DigestVerifier::<Sha256>::new(sha256.into()),
        )
        .await?;
        maa_fs::atomic::copy(file, library)?;
    }
    Ok(std::path::absolute(root)?.to_utf8_string()?)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn verifies_before_installing_and_reuses_the_library() -> Result<()> {
        #[rustfmt::skip]
        const SHA256: [u8; 32] = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea,
            0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23,
            0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c,
            0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad,
        ];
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
        let installed = install(&cx, SHA256).await?;
        assert_eq!(std::path::Path::new(&installed), root);
        assert_eq!(fs::read(library)?, b"abc");
        // With the server gone, another request would fail.
        worker
            .join()
            .expect("the local server must serve both requests")?;
        assert_eq!(install(&cx, SHA256).await?, installed);
        Ok(())
    }
}
