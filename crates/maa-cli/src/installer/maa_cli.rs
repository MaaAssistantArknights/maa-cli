use std::{
    fs::File,
    io,
    path::Path,
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail, ensure};
use maa_dirs::MAA_CLI_EXE;
use maa_installer::{
    extract::{Archive, EntryKind},
    verify::{SizeVerifier, digest::DigestVerifier},
};
use maa_version::cli::{Asset, Details};
use semver::Version;
use sha2::Sha256;

use super::release;
use crate::{CLI_VERSION, config::cli::maa_cli::CommonArgs, context::AppContext};

const PLATFORM: &str = env!("TARGET");

pub async fn update(cx: &AppContext, args: &CommonArgs, force: bool) -> Result<()> {
    let config = args.apply(cx.config()?.cli_config());
    let manifest = release::manifest::<Details>(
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
    let archive = release::package(cx, &url, &asset.name, verifier).await?;
    let tmp_dir = tempfile::tempdir().context("Failed to create temp directory")?;
    let tmp_exe = tmp_dir.path().join(MAA_CLI_EXE);
    extract_binary(archive.path(), &tmp_exe).context("Failed to extract maa-cli")?;
    check_binary(&tmp_exe)?;
    self_replace::self_replace(&tmp_exe).context("Failed to replace maa-cli binary")?;
    release::remove_package(&archive);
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

fn check_binary(binary: &Path) -> Result<()> {
    let output = Command::new(binary)
        .arg("--version")
        .stdout(Stdio::null())
        .output()
        .context("Failed to run downloaded maa-cli; current installation was not changed")?;
    if !output.status.success() {
        let status = output.status;
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "Downloaded maa-cli failed its startup check ({status}); current installation was not changed.\n{stderr}"
        );
    }
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_version::VersionManifest;

    use super::*;

    #[test]
    fn check_binary_propagates_launch_error() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let error = check_binary(&tmp.path().join(MAA_CLI_EXE))
            .expect_err("the test binary does not exist");
        assert!(error.root_cause().is::<io::Error>());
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
        const FIXTURE: &str = include_str!("../../../maa-version/fixtures/cli_version.json");
        const BASE_URL: &str = "https://example.com/download";
        let manifest: VersionManifest<Details> = serde_json::from_str(FIXTURE).unwrap();
        let details = &manifest.details;
        assert!(select_asset(details, BASE_URL, "unavailable").is_none());
        let (asset, url) = select_asset(details, BASE_URL, "x86_64-unknown-linux-gnu").unwrap();
        let name = "maa_cli-v0.5.9-x86_64-unknown-linux-gnu.tar.gz";
        assert_eq!(asset.name, name);
        assert_eq!(asset.size, 5_121_236);
        assert!(DigestVerifier::<Sha256>::from_hex_str(&asset.sha256sum).is_ok());
        assert_eq!(url, format!("{BASE_URL}/v0.5.9/{name}"));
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
