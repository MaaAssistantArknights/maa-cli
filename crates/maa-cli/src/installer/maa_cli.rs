use std::{
    fs::File,
    io,
    path::Path,
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};
use maa_dirs::MAA_CLI_EXE;
use maa_installer::{
    error::{Error, ErrorKind, WithDesc},
    extract::{Archive, EntryKind},
    verify::{SizeVerifier, digest::DigestVerifier},
};
use maa_version::cli::{Asset, Details};
use semver::Version;
use sha2::Sha256;

use crate::{config::cli::maa_cli::CommonArgs, context::AppContext, state::CLI_VERSION};

const PLATFORM: &str = env!("TARGET");

pub async fn update(cx: &AppContext, args: &CommonArgs, force: bool) -> Result<()> {
    let config = args.apply(cx.config()?.cli_config());
    let manifest = super::manifest::<Details>(
        cx,
        &config.api_url(),
        &format!("cli-manifest-{}.json", config.channel()),
    )
    .await?;
    let version = manifest.version;
    if !should_update(&CLI_VERSION, &version, force) {
        if version == *CLI_VERSION {
            println!("maa-cli is already up to date");
        } else {
            println!(
                "Current maa-cli v{} is newer than v{version}, skipping",
                *CLI_VERSION
            );
        }
        return Ok(());
    }

    let (asset, url) = select_asset(&manifest.details, config.download_url(), PLATFORM)
        .with_context(|| format!("No package for {PLATFORM} in release v{version}"))?;
    let verifier = (
        SizeVerifier::new(asset.size),
        DigestVerifier::<Sha256>::from_hex_str(&asset.sha256sum)?,
    );
    let archive = super::package(cx, &url, &asset.name, verifier).await?;
    let tmp_dir = tempfile::tempdir().context("Failed to create temp directory")?;
    let tmp_exe = tmp_dir.path().join(MAA_CLI_EXE);
    extract_binary(archive.path(), &tmp_exe).context("Failed to extract maa-cli")?;
    check_binary(&tmp_exe)?;
    self_replace::self_replace(&tmp_exe).context("Failed to replace maa-cli binary")?;
    super::remove_package(archive.path());
    println!("Installed maa-cli v{version}");
    Ok(())
}

fn should_update(current: &Version, latest: &Version, force: bool) -> bool {
    current < latest || (force && current != latest)
}

fn select_asset<'a>(
    details: &'a Details,
    base_url: &str,
    platform: &str,
) -> Option<(&'a Asset, String)> {
    let asset = details.assets.get(platform)?;
    let url = format!("{base_url}/{}/{}", details.tag, asset.name);
    Some((asset, url))
}

fn extract_binary(archive: &Path, dest: &Path) -> Result<()> {
    let mut archive = Archive::open(archive)?;
    let mut entries = archive.entries()?;
    let mut found = false;
    while let Some(mut entry) = entries.next_entry()? {
        if entry.kind() != EntryKind::File || !entry.path().ends_with(MAA_CLI_EXE) {
            continue;
        }
        ensure!(!found, "Multiple copies of {MAA_CLI_EXE} in the package");
        let mut output = File::create_new(dest)?;
        io::copy(&mut entry, &mut output)?;
        found = true;
    }
    ensure!(found, "Missing {MAA_CLI_EXE} in the package");
    maa_fs::make_executable(dest)?;
    Ok(())
}

fn check_binary(binary: &Path) -> maa_installer::error::Result<()> {
    let output = Command::new(binary)
        .arg("--version")
        .stdout(Stdio::null())
        .output()
        .with_desc("Failed to run downloaded maa-cli; current installation was not changed")?;
    if !output.status.success() {
        let status = output.status;
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::new(ErrorKind::Other).with_desc(format!(
            "Downloaded maa-cli failed its startup check ({status}); current installation was not changed.\n{stderr}"
        )));
    }
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::sync::LazyLock;

    use super::*;

    const FIXTURE_JSON: &str = include_str!("../../../maa-version/fixtures/cli_version.json");
    const BASE_URL: &str = "https://github.com/MaaAssistantArknights/maa-cli/releases/download";

    static MANIFEST: LazyLock<maa_version::VersionManifest<Details>> =
        LazyLock::new(|| serde_json::from_str(FIXTURE_JSON).expect("Failed to parse fixture"));

    #[test]
    fn check_binary_propagates_launch_error() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let error = check_binary(&tmp.path().join(MAA_CLI_EXE))
            .expect_err("the test binary does not exist");
        assert_eq!(error.kind(), ErrorKind::Io);
        assert!(std::error::Error::source(&error).is_some());
        assert!(
            error
                .to_string()
                .contains("current installation was not changed")
        );
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn check_binary_checks_version_exit_status() -> Result<()> {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
        check_binary(&fixtures.join("check_binary_success.sh"))?;

        let error = check_binary(&fixtures.join("check_binary_failure.sh"))
            .expect_err("the test binary exits with status 42");
        assert_eq!(error.kind(), ErrorKind::Other);
        let message = error.to_string();
        assert!(message.contains("42"));
        assert!(message.contains("missing GLIBC_2.39"));
        assert!(message.contains("current installation was not changed"));
        Ok(())
    }

    #[test]
    fn force_only_allows_downgrades() {
        let older = Version::new(0, 7, 0);
        let newer = Version::parse("0.8.0-nightly.1").unwrap();
        for force in [false, true] {
            assert!(!should_update(&older, &older, force));
            assert!(should_update(&older, &newer, force));
        }
        assert!(!should_update(&newer, &older, false));
        assert!(should_update(&newer, &older, true));
    }

    #[test]
    fn selects_the_platform_asset_under_the_release_tag() {
        let details = &MANIFEST.details;
        assert_eq!(MANIFEST.version, Version::new(0, 5, 9));
        assert_eq!(details.tag, "v0.5.9");
        assert_eq!(details.commit, "f4e2418415b5cbf10d1d8e01514971c72f58cb50");
        assert_eq!(details.assets.len(), 7);
        assert!(select_asset(details, BASE_URL, "unavailable").is_none());
        let platforms = [
            (
                "x86_64-unknown-linux-gnu",
                "maa_cli-v0.5.9-x86_64-unknown-linux-gnu.tar.gz",
                5_121_236,
                "f7bf07df03275b64018d789aabaa2628d062f9a6e56b7770589c6c6c1363f3b7",
            ),
            (
                "aarch64-unknown-linux-gnu",
                "maa_cli-v0.5.9-aarch64-unknown-linux-gnu.tar.gz",
                5_301_507,
                "6080419c2b3e09539bdabb04b0e7bcd5ee7fb93abd4e53cbddf87229285b7881",
            ),
            (
                "x86_64-pc-windows-msvc",
                "maa_cli-v0.5.9-x86_64-pc-windows-msvc.zip",
                3_215_593,
                "df1be3fbe297988f4fb27d1253c650e09beb0b1b330ce587a0bf7e5f7903fbad",
            ),
            (
                "aarch64-pc-windows-msvc",
                "maa_cli-v0.5.9-aarch64-pc-windows-msvc.zip",
                3_006_906,
                "0839ec03b0baff11142a9653af3dcbc58a4f4b28b9071e55f9f4d2cf9e7eac45",
            ),
            (
                "universal-apple-darwin",
                "maa_cli-v0.5.9-universal-apple-darwin.zip",
                8_692_204,
                "a0a2aee6e01d2c60dc1be6295c3ba4eb7aeeecdd03e27072e15afdb5c8f69453",
            ),
            (
                "x86_64-apple-darwin",
                "maa_cli-v0.5.9-x86_64-apple-darwin.zip",
                4_290_539,
                "4f77b84ef54db52373e420409e58b6300dc0b4b7babeb839675932b0e32bcb5b",
            ),
            (
                "aarch64-apple-darwin",
                "maa_cli-v0.5.9-aarch64-apple-darwin.zip",
                4_401_174,
                "19d90f7dda10ef28b6b9388862a4fcf647d83afb282d9d3103acff4144e287e2",
            ),
        ];

        for (platform, name, size, digest) in platforms {
            let (asset, url) = select_asset(details, BASE_URL, platform).unwrap();
            assert_eq!(asset.name, name);
            assert_eq!(asset.size, size);
            assert_eq!(asset.sha256sum, digest);
            assert!(DigestVerifier::<Sha256>::from_hex_str(&asset.sha256sum).is_ok());
            assert_eq!(url, format!("{BASE_URL}/v0.5.9/{name}"));
        }
    }

    #[test]
    fn extracts_only_a_single_regular_executable() -> Result<()> {
        use std::{fs, io::Write};

        use zip::{ZipWriter, write::SimpleFileOptions};

        let tmp = tempfile::tempdir()?;
        let archive = tmp.path().join("test.zip");
        let binary = tmp.path().join(MAA_CLI_EXE);
        let script = include_bytes!("../../fixtures/check_binary_success.sh");
        for copies in 0..=2 {
            let mut zip = ZipWriter::new(File::create(&archive)?);
            let options = SimpleFileOptions::default().unix_permissions(0o644);
            zip.add_symlink(format!("link/{MAA_CLI_EXE}"), "other", options)?;
            zip.start_file("other", options)?;
            zip.write_all(b"irrelevant")?;
            for i in 0..copies {
                zip.start_file(format!("dir{i}/{MAA_CLI_EXE}"), options)?;
                zip.write_all(script)?;
            }
            zip.finish()?;
            let result = extract_binary(&archive, &binary);
            if copies == 1 {
                result?;
                assert_eq!(fs::read(&binary)?, script);
                #[cfg(unix)]
                check_binary(&binary)?;
                fs::remove_file(&binary)?;
            } else {
                assert!(result.is_err());
            }
            assert!(!tmp.path().join("other").exists());
        }
        Ok(())
    }
}
