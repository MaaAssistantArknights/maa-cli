use maa_version::{VersionManifest, core::Details};

#[test]
fn deserialize_real_maa_core_version_json() {
    let manifest: VersionManifest<Details> =
        serde_json::from_str(include_str!("../fixtures/core_version.json")).unwrap();

    assert_eq!(manifest.version, semver::Version::new(4, 26, 1));
    assert_eq!(manifest.details.assets.len(), 5);
    for (name, size) in [
        ("MAA-v4.26.1-linux-aarch64.tar.gz", 152_067_668),
        ("MAA-v4.26.1-linux-x86_64.tar.gz", 155_241_185),
        ("MAA-v4.26.1-win-arm64.zip", 148_806_502),
        ("MAA-v4.26.1-win-x64.zip", 150_092_421),
        ("MAA-v4.26.1-macos-runtime-universal.zip", 164_012_486),
    ] {
        let asset = manifest
            .details
            .assets
            .iter()
            .find(|asset| asset.name == name)
            .unwrap_or_else(|| panic!("missing asset {name}"));
        assert_eq!(asset.size, size);
        assert!(asset.browser_download_url.starts_with("https://"));
        assert_eq!(asset.mirrors.len(), 3);
    }
}
