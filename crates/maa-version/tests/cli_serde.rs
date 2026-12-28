use maa_version::{VersionManifest, cli::Details};

#[test]
fn deserialize_real_maa_cli_version_json() {
    let manifest: VersionManifest<Details> =
        serde_json::from_str(include_str!("../fixtures/cli_version.json")).unwrap();

    assert_eq!(manifest.version, semver::Version::new(0, 5, 9));
    assert_eq!(manifest.details.tag, "v0.5.9");

    let expected_assets = [
        (
            "universal-apple-darwin",
            "maa_cli-v0.5.9-universal-apple-darwin.zip",
        ),
        (
            "x86_64-apple-darwin",
            "maa_cli-v0.5.9-x86_64-apple-darwin.zip",
        ),
        (
            "aarch64-apple-darwin",
            "maa_cli-v0.5.9-aarch64-apple-darwin.zip",
        ),
        (
            "x86_64-unknown-linux-gnu",
            "maa_cli-v0.5.9-x86_64-unknown-linux-gnu.tar.gz",
        ),
        (
            "aarch64-unknown-linux-gnu",
            "maa_cli-v0.5.9-aarch64-unknown-linux-gnu.tar.gz",
        ),
        (
            "x86_64-pc-windows-msvc",
            "maa_cli-v0.5.9-x86_64-pc-windows-msvc.zip",
        ),
        (
            "aarch64-pc-windows-msvc",
            "maa_cli-v0.5.9-aarch64-pc-windows-msvc.zip",
        ),
    ];
    assert_eq!(manifest.details.assets.len(), expected_assets.len());
    for (target, name) in expected_assets {
        let asset = &manifest.details.assets[target];
        assert_eq!(asset.name, name);
        assert!(asset.size > 0);
        assert_eq!(asset.sha256sum.len(), 64);
    }
}
