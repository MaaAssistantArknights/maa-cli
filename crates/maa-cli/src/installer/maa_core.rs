// This file is used to download and extract prebuilt packages of maa-core.

use std::{
    env::consts::{ARCH, DLL_PREFIX, DLL_SUFFIX, OS},
    path::{self, Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use maa_dirs::{Dirs, Ensure};
use maa_installer::{
    installer::Installer,
    manifest::{Asset, Manifest},
    reuse,
    verify::SizeVerifier,
};
use maa_version::{VersionManifest, core};
use semver::Version;

use super::core_files::{self, CoreFiles, LIBRARY, RESOURCE};
use crate::{
    config::cli::maa_core::{CommonArgs, Components},
    context::AppContext,
};

struct CoreManifest(VersionManifest<core::Details>);

struct CoreAsset<'a>(&'a core::Asset);

impl CoreManifest {
    fn from_reader(file: std::fs::File) -> maa_installer::error::Result<Self> {
        use maa_installer::error::{Error, ErrorKind};
        let manifest: VersionManifest<core::Details> =
            serde_json::from_reader(file).map_err(|e| {
                Error::new(ErrorKind::Other)
                    .with_source(e)
                    .with_desc("Failed to parse core version manifest")
            })?;

        Ok(CoreManifest(manifest))
    }

    fn get_asset(&self, os: &str, arch: &str) -> Option<CoreAsset<'_>> {
        let asset_name = asset_name(self.version(), os, arch);
        self.0
            .details
            .assets
            .iter()
            .find(|asset| asset.name == asset_name)
            .map(CoreAsset)
    }
}

impl Manifest for CoreManifest {
    type Asset<'a>
        = CoreAsset<'a>
    where
        Self: 'a;

    fn version(&self) -> &Version {
        &self.0.version
    }

    fn asset(&self) -> Option<Self::Asset<'_>> {
        self.get_asset(OS, ARCH)
    }
}

impl Asset for CoreAsset<'_> {
    type Verifier = SizeVerifier;

    fn name(&self) -> &str {
        &self.0.name
    }

    fn url(&self) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Borrowed(&self.0.browser_download_url)
    }

    fn mirror_opts(
        &self,
    ) -> Option<
        maa_installer::manifest::MirrorOptions<'_, impl Iterator<Item = std::borrow::Cow<'_, str>>>,
    > {
        Some(maa_installer::manifest::MirrorOptions::new(
            self.0
                .mirrors
                .iter()
                .map(|m| std::borrow::Cow::Borrowed(m.as_str())),
            self.0.size / 10,
        ))
    }

    fn verifier(&self) -> maa_installer::error::Result<Self::Verifier> {
        Ok(SizeVerifier::new(self.0.size))
    }
}

/// Get the name of the asset for the current platform
fn this_asset_name(version: &Version) -> String {
    asset_name(version, OS, ARCH)
}

/// Get the name of the asset for given version, OS, and architecture
///
/// # Panics
///
/// This function panics if the OS or architecture is not supported.
fn asset_name(version: &Version, os: &str, arch: &str) -> String {
    // Once panic it means a bug or running on unsupported platform.
    match os {
        "macos" => format!("MAA-v{version}-macos-runtime-universal.zip"),
        "linux" => match arch {
            "x86_64" => format!("MAA-v{version}-linux-x86_64.tar.gz"),
            "aarch64" => format!("MAA-v{version}-linux-aarch64.tar.gz"),
            _ => panic!("Unsupported architecture: {arch}"),
        },
        "windows" => match arch {
            "x86_64" => format!("MAA-v{version}-win-x64.zip"),
            "aarch64" => format!("MAA-v{version}-win-arm64.zip"),
            _ => panic!("Unsupported architecture: {arch}"),
        },
        _ => panic!("Unsupported OS: {os}"),
    }
}

/// Returns the file name of the package that the installed version comes from.
///
/// Returns `None` if there is no record of it, as for versions that were installed before 0.8.
pub fn installed_package(dirs: &Dirs) -> Option<String> {
    let (version, _snapshot) = core_files::store(dirs).current().ok()??;
    Some(this_asset_name(&version))
}

fn extract_mapper(
    src: &Path,
    lib_dir: &Path,
    resource_dir: &Path,
    config: &Components,
) -> Option<PathBuf> {
    // debug!("Extracting file: {}", src.display());
    let mut path_components = src.components();
    for c in path_components.by_ref() {
        match c {
            path::Component::Normal(c) => {
                if config.resource && c == "resource" {
                    // The components.as_path() is not working
                    // because it return a path with / as separator on windows
                    // I don't know why
                    let mut dest = resource_dir.to_path_buf();
                    for c in path_components.by_ref() {
                        dest.push(c);
                    }
                    return Some(dest);
                }
                if config.library && c
                    .to_str() // The DLL suffix may not the last part of the file name
                    .is_some_and(|s| s.starts_with(DLL_PREFIX) && s.contains(DLL_SUFFIX))
                {
                    let dest = lib_dir.join(src.file_name()?);
                    return Some(dest);
                }
            }
            _ => continue,
        }
    }
    None
}

/// Installs the latest version next to the current one, which is not changed.
async fn install_latest(cx: &AppContext, args: &CommonArgs, only_newer: bool) -> Result<()> {
    let config = cx.config()?.core_config().apply_args(args);
    let components = config.components();
    if !(components.library || components.resource) {
        bail!("No component specified, aborting");
    }

    let dirs = cx.dirs();
    let store = core_files::store(dirs);
    let writer = store.lock()?;
    let (installed_version, installed) = writer.current()?.unzip();
    let current_version = match (only_newer, installed_version) {
        (false, _) => None,
        (true, Some(version)) => Some(version),
        // Before 0.8, the version was not recorded.
        (true, None) => match CoreFiles::find(dirs) {
            Ok(core) => core.version().await.ok().and_then(|version| {
                Version::parse(version.strip_prefix('v').unwrap_or(&version)).ok()
            }),
            Err(_) => None,
        },
    };

    let staging = writer.stage()?;
    let root = staging.path();
    let (lib_dir, resource_dir) = (root.join(LIBRARY), root.join(RESOURCE));
    let mut installer = Installer::new(
        cx.http()?,
        config.api_url(),
        CoreManifest::from_reader,
        |src| extract_mapper(src, &lib_dir, &resource_dir, components),
    )
    .with_github_proxy(cx.config()?.github_proxy())
    .with_test_duration(config.test_time())
    .with_previous(root, installed.as_deref().unwrap_or(dirs.data()));
    if let Some(version) = &current_version {
        installer = installer.with_current_version(version);
    }
    let version = installer
        .exec(
            dirs.cache().ensure()?,
            &format!("core-manifest-{}.json", config.channel()),
        )
        .await
        .context("Failed to install MaaCore")?;
    let Some(version) = version else {
        drop(staging);
        return Ok(writer.confirm()?);
    };

    for (selected, name) in [
        (components.library, LIBRARY),
        (components.resource, RESOURCE),
    ] {
        let dest = root.join(name);
        if selected {
            ensure!(dest.is_dir(), "The package has no directory `{name}`");
        } else if let Some(dir) = installed.as_ref().map(|installed| installed.join(name))
            && dir.is_dir()
        {
            reuse::copy_dir(&dir, &dest)
                .with_context(|| format!("Failed to copy {}", dir.display()))?;
        }
    }
    writer.publish(staging, version.clone())?;
    println!("Installed MaaCore v{version}");
    Ok(())
}

pub async fn install(cx: &AppContext, force: bool, args: &CommonArgs) -> Result<()> {
    let installed_by_maa = |dir: &Path| dir.starts_with(cx.dirs().data());
    if !force
        && CoreFiles::find(cx.dirs())?
            .library()
            .is_some_and(installed_by_maa)
    {
        bail!(
            "MaaCore already exists, use `maa update` to update it or `maa install --force` to force reinstall"
        )
    }

    install_latest(cx, args, false).await
}

pub async fn update(cx: &AppContext, args: &CommonArgs) -> Result<()> {
    let config = cx.config()?.core_config().apply_args(args);
    let components = config.components();
    // Check if MaaCore is installed and installed by maa
    let core = CoreFiles::find(cx.dirs())?;
    for (selected, name, dir) in [
        (components.library, "MaaCore", core.library()),
        (components.resource, "MaaCore resource", core.resource()),
    ] {
        if selected
            && let Some(dir) = dir
            && !dir.starts_with(cx.dirs().data())
        {
            bail!(
                "{name} found at {} but not installed by maa, aborting",
                dir.display()
            )
        }
    }
    drop(core);

    install_latest(cx, args, true).await
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::sync::LazyLock;

    use maa_dirs::MAA_CORE_LIB;

    use super::*;

    #[test]
    fn test_extract_mapper() {
        let config = Components::default();
        let lib_dir = Path::new("/home/user/.local/share/maa/lib");
        let resource_dir = Path::new("/home/user/.local/share/maa/resource");

        assert_eq!(
            extract_mapper(Path::new(MAA_CORE_LIB), lib_dir, resource_dir, &config),
            Some(lib_dir.join(MAA_CORE_LIB))
        );

        assert_eq!(
            extract_mapper(
                &Path::new("resource").join("config.json"),
                lib_dir,
                resource_dir,
                &config
            ),
            Some(resource_dir.join("config.json"))
        );
        assert_eq!(
            extract_mapper(Path::new("misc"), lib_dir, resource_dir, &config),
            None
        );
    }

    mod asset_name_tests {
        use super::*;

        #[test]
        fn test_macos() {
            let version = Version::new(1, 2, 3);
            assert_eq!(
                asset_name(&version, "macos", "x86_64"),
                "MAA-v1.2.3-macos-runtime-universal.zip"
            );
            assert_eq!(
                asset_name(&version, "macos", "aarch64"),
                "MAA-v1.2.3-macos-runtime-universal.zip"
            );
        }

        #[test]
        fn test_linux() {
            let version = Version::new(1, 2, 3);
            assert_eq!(
                asset_name(&version, "linux", "x86_64"),
                "MAA-v1.2.3-linux-x86_64.tar.gz"
            );
            assert_eq!(
                asset_name(&version, "linux", "aarch64"),
                "MAA-v1.2.3-linux-aarch64.tar.gz"
            );
        }

        #[test]
        #[should_panic(expected = "Unsupported architecture")]
        fn test_linux_unsupported_arch() {
            let version = Version::new(1, 2, 3);
            asset_name(&version, "linux", "armv7");
        }

        #[test]
        fn test_windows() {
            let version = Version::new(1, 2, 3);
            assert_eq!(
                asset_name(&version, "windows", "x86_64"),
                "MAA-v1.2.3-win-x64.zip"
            );
            assert_eq!(
                asset_name(&version, "windows", "aarch64"),
                "MAA-v1.2.3-win-arm64.zip"
            );
        }

        #[test]
        #[should_panic(expected = "Unsupported architecture")]
        fn test_windows_unsupported_arch() {
            let version = Version::new(1, 2, 3);
            asset_name(&version, "windows", "i686");
        }

        #[test]
        #[should_panic(expected = "Unsupported OS")]
        fn test_unsupported_os() {
            let version = Version::new(1, 2, 3);
            asset_name(&version, "freebsd", "x86_64");
        }

        #[test]
        fn test_with_prerelease() {
            let version = Version::parse("1.2.3-beta.1").unwrap();
            assert_eq!(
                asset_name(&version, "linux", "x86_64"),
                "MAA-v1.2.3-beta.1-linux-x86_64.tar.gz"
            );
        }

        #[test]
        fn test_this_asset_name() {
            let version = Version::new(1, 2, 3);
            let result = this_asset_name(&version);
            // Just verify it returns a non-empty string and contains the version
            assert!(!result.is_empty());
            assert!(result.contains("1.2.3"));
        }
    }

    const FIXTURE_JSON: &str = include_str!("../../../maa-version/fixtures/core_version.json");
    static MANIFEST: LazyLock<CoreManifest> = LazyLock::new(|| {
        let version_manifest: VersionManifest<core::Details> =
            serde_json::from_str(FIXTURE_JSON).expect("Failed to parse fixture");
        CoreManifest(version_manifest)
    });

    #[test]
    fn test_manifest() {
        assert_eq!(MANIFEST.version(), &Version::new(4, 26, 1));
        assert_eq!(MANIFEST.version().to_string(), "4.26.1");

        assert_eq!(MANIFEST.0.details.assets.len(), 5);
    }

    mod core_asset {
        use super::*;

        fn get_test_asset(os: &str, arch: &str) -> CoreAsset<'static> {
            MANIFEST.get_asset(os, arch).expect("Asset not found")
        }

        #[test]
        fn test_url() {
            let asset = get_test_asset("linux", "x86_64");
            assert_eq!(
                asset.url(),
                "https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz"
            );
        }

        #[test]
        fn test_mirror_opts() {
            let asset = get_test_asset("linux", "x86_64");
            let mirror_opts = asset.mirror_opts();

            assert!(mirror_opts.is_some());
            let mirror_opts = mirror_opts.unwrap();
            let mirrors: Vec<_> = mirror_opts.mirrors.collect();
            assert_eq!(mirrors.len(), 3);
            assert!(mirrors[0].contains("s3.maa-org.net"));
            assert!(mirrors[1].contains("agent.imgg.dev"));
            assert!(mirrors[2].contains("maa.r2.imgg.dev"));
        }

        #[test]
        fn test_different_platforms() {
            let platforms = [
                ("linux", "x86_64", "MAA-v4.26.1-linux-x86_64.tar.gz"),
                ("linux", "aarch64", "MAA-v4.26.1-linux-aarch64.tar.gz"),
                ("windows", "x86_64", "MAA-v4.26.1-win-x64.zip"),
                ("windows", "aarch64", "MAA-v4.26.1-win-arm64.zip"),
                ("macos", "x86_64", "MAA-v4.26.1-macos-runtime-universal.zip"),
                (
                    "macos",
                    "aarch64",
                    "MAA-v4.26.1-macos-runtime-universal.zip",
                ),
            ];

            for (os, arch, expected_name) in platforms {
                let asset = get_test_asset(os, arch);

                assert_eq!(asset.name(), expected_name);
                assert!(asset.verifier().is_ok());
                assert!(asset.mirror_opts().is_some());
                let url = asset.url();
                assert!(url.contains(expected_name));
            }
        }

        #[test]
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        fn test_asset_linux_x86_64() {
            let asset = MANIFEST
                .asset()
                .expect("Asset should exist for current platform");
            assert_eq!(asset.name(), "MAA-v4.26.1-linux-x86_64.tar.gz");
            assert!(asset.url().contains("linux-x86_64.tar.gz"));
            assert!(asset.verifier().is_ok());
            assert!(asset.mirror_opts().is_some());
        }

        #[test]
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        fn test_asset_linux_aarch64() {
            let asset = MANIFEST
                .asset()
                .expect("Asset should exist for current platform");
            assert_eq!(asset.name(), "MAA-v4.26.1-linux-aarch64.tar.gz");
            assert!(asset.url().contains("linux-aarch64.tar.gz"));
            assert!(asset.verifier().is_ok());
            assert!(asset.mirror_opts().is_some());
        }

        #[test]
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        fn test_asset_windows_x86_64() {
            let asset = MANIFEST
                .asset()
                .expect("Asset should exist for current platform");
            assert_eq!(asset.name(), "MAA-v4.26.1-win-x64.zip");
            assert!(asset.url().contains("win-x64.zip"));
            assert!(asset.verifier().is_ok());
            assert!(asset.mirror_opts().is_some());
        }

        #[test]
        #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
        fn test_asset_windows_aarch64() {
            let asset = MANIFEST
                .asset()
                .expect("Asset should exist for current platform");
            assert_eq!(asset.name(), "MAA-v4.26.1-win-arm64.zip");
            assert!(asset.url().contains("win-arm64.zip"));
            assert!(asset.verifier().is_ok());
            assert!(asset.mirror_opts().is_some());
        }

        #[test]
        #[cfg(target_os = "macos")]
        fn test_asset_macos() {
            let asset = MANIFEST
                .asset()
                .expect("Asset should exist for current platform");
            assert_eq!(asset.name(), "MAA-v4.26.1-macos-runtime-universal.zip");
            assert!(asset.url().contains("macos-runtime-universal.zip"));
            assert!(asset.verifier().is_ok());
            assert!(asset.mirror_opts().is_some());
        }
    }
    /// Installs packages from a local server.
    mod install {
        use std::{
            collections::BTreeSet,
            fs,
            io::{Cursor, Write},
            sync::{Arc, Mutex},
            thread,
        };

        use super::*;
        use crate::cleanup::{CleanupTarget, cleanup};

        fn package(files: &[(&str, &str)]) -> Vec<u8> {
            if cfg!(target_os = "linux") {
                let gz = flate2::write::GzEncoder::new(Vec::new(), Default::default());
                let mut tar = tar::Builder::new(gz);
                for (name, content) in files {
                    let mut header = tar::Header::new_gnu();
                    header.set_size(content.len() as u64);
                    header.set_mode(0o644);
                    tar.append_data(&mut header, name, content.as_bytes())
                        .unwrap();
                }
                tar.into_inner().unwrap().finish().unwrap()
            } else {
                let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
                for (name, content) in files {
                    zip.start_file(*name, zip::write::SimpleFileOptions::default())
                        .unwrap();
                    zip.write_all(content.as_bytes()).unwrap();
                }
                zip.finish().unwrap().into_inner()
            }
        }

        struct Fixture {
            root: tempfile::TempDir,
            server: Arc<tiny_http::Server>,
            release: Arc<Mutex<(String, Vec<u8>)>>,
        }

        impl Fixture {
            fn new() -> Self {
                let root = tempfile::tempdir().unwrap();
                let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
                let url = format!("http://{}", server.server_addr());
                fs::create_dir(root.path().join("config")).unwrap();
                fs::write(
                    root.path().join("config/cli.toml"),
                    format!("[core]\ntest_time = 0\napi_url = '{url}'"),
                )
                .unwrap();
                let release = Arc::new(Mutex::new((String::new(), Vec::new())));
                thread::spawn({
                    let (server, release) = (server.clone(), release.clone());
                    move || {
                        for request in server.incoming_requests() {
                            let (version, package) = release.lock().unwrap().clone();
                            let body = if request.url().ends_with(".json") {
                                let name = this_asset_name(&Version::parse(&version).unwrap());
                                let manifest = serde_json::json!({
                                    "version": version,
                                    "details": { "assets": [{
                                        "name": name,
                                        "size": package.len(),
                                        "browser_download_url": format!("{url}/{name}"),
                                        "mirrors": [],
                                    }] },
                                });
                                serde_json::to_vec(&manifest).unwrap()
                            } else {
                                package
                            };
                            let _ = request.respond(tiny_http::Response::from_data(body));
                        }
                    }
                });
                Self {
                    root,
                    server,
                    release,
                }
            }

            /// Releases a version with the given library and resources.
            fn release(&self, version: &str, files: &[(&str, &str)]) {
                *self.release.lock().unwrap() = (version.to_owned(), package(files));
            }

            fn install(&self, force: bool, args: &CommonArgs) -> Result<()> {
                let cx = AppContext::for_test_at(self.root.path());
                crate::worker::block_on(super::super::install(&cx, force, args))?
            }

            fn update(&self, args: &CommonArgs) -> Result<()> {
                crate::worker::block_on(update(&AppContext::for_test_at(self.root.path()), args))?
            }

            fn core(&self) -> CoreFiles {
                CoreFiles::find(AppContext::for_test_at(self.root.path()).dirs()).unwrap()
            }

            fn clean_old_install(&self) {
                let cx = AppContext::for_test_at(self.root.path());
                cleanup(&cx, &[CleanupTarget::OldInstall]).unwrap();
            }

            fn count_versions(&self) -> usize {
                let versions = self.root.path().join("data/core/versions");
                fs::read_dir(versions).unwrap().count()
            }
        }

        impl Drop for Fixture {
            fn drop(&mut self) {
                self.server.unblock();
            }
        }

        fn read(core: &CoreFiles) -> [String; 2] {
            [
                core.library().unwrap().join(MAA_CORE_LIB),
                core.resource().unwrap().join("tasks.json"),
            ]
            .map(|path| fs::read_to_string(path).unwrap())
        }

        const TASKS: &str = "resource/tasks.json";
        const ALL: CommonArgs = CommonArgs {
            channel: None,
            no_resource: false,
            test_time: None,
            api_url: None,
        };
        const NO_RESOURCE: CommonArgs = CommonArgs {
            no_resource: true,
            ..ALL
        };

        #[test]
        fn updates_do_not_change_the_version_in_use() {
            let fixture = Fixture::new();
            fixture.release("1.0.0", &[
                (MAA_CORE_LIB, "lib 1"),
                (TASKS, "tasks 1"),
                ("resource/old.png", "old"),
                ("README.md", "ignored"),
            ]);
            fixture.install(false, &ALL).unwrap();
            assert!(fixture.install(false, &ALL).is_err());

            let running = fixture.core();
            fixture.release("1.1.0", &[(MAA_CORE_LIB, "lib 2"), (TASKS, "tasks 2")]);
            fixture.update(&ALL).unwrap();
            assert_eq!(read(&running), ["lib 1", "tasks 1"]);
            assert!(running.resource().unwrap().join("old.png").exists());
            assert_eq!(read(&fixture.core()), ["lib 2", "tasks 2"]);
            assert!(!fixture.core().resource().unwrap().join("old.png").exists());

            assert_eq!(fixture.count_versions(), 2);
            drop(running);
            fixture.update(&ALL).unwrap();
            assert_eq!(fixture.count_versions(), 1);
            assert_eq!(read(&fixture.core()), ["lib 2", "tasks 2"]);
        }

        #[test]
        fn cleanup_keeps_the_package_of_the_installed_version() {
            let fixture = Fixture::new();
            let cx = AppContext::for_test_at(fixture.root.path());
            let files = [(MAA_CORE_LIB, "lib"), (TASKS, "tasks")];
            fixture.release("1.0.0", &files);
            fixture.install(false, &ALL).unwrap();
            fixture.release("1.1.0", &files);
            fixture.update(&ALL).unwrap();
            let cached = || {
                let entries = fs::read_dir(cx.dirs().cache()).unwrap();
                let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
                names.collect::<BTreeSet<_>>()
            };
            let packages = [(1, 0, 0), (1, 1, 0)]
                .map(|(major, minor, patch)| this_asset_name(&Version::new(major, minor, patch)));
            assert!(packages.iter().all(|name| cached().contains(name)));

            cleanup(&cx, &[CleanupTarget::CliCache]).unwrap();
            assert_eq!(cached(), BTreeSet::from([packages[1].clone()]));
        }

        #[test]
        fn failed_updates_keep_the_installed_version() {
            let fixture = Fixture::new();
            let files = [(MAA_CORE_LIB, "lib"), (TASKS, "tasks")];
            fixture.release("1.0.0", &files);
            fixture.install(false, &ALL).unwrap();

            for (version, files) in [("1.1.0", &files[..1]), ("1.2.0", &files[1..])] {
                fixture.release(version, files);
                assert!(fixture.update(&ALL).is_err());
            }
            *fixture.release.lock().unwrap() = ("1.3.0".to_owned(), b"no archive".to_vec());
            assert!(fixture.update(&ALL).is_err());
            assert_eq!(read(&fixture.core()), ["lib", "tasks"]);
            assert_eq!(fixture.count_versions(), 1);
        }

        #[test]
        fn files_of_older_versions_are_kept_until_the_cleanup() {
            let fixture = Fixture::new();
            let data = fixture.root.path().join("data");
            fs::create_dir_all(data.join("lib")).unwrap();
            fs::create_dir_all(data.join("resource")).unwrap();
            fs::write(data.join("lib").join(MAA_CORE_LIB), "lib 0").unwrap();
            fs::write(data.join(TASKS), "tasks 0").unwrap();
            assert_eq!(read(&fixture.core()), ["lib 0", "tasks 0"]);

            fixture.release("1.0.0", &[(MAA_CORE_LIB, "lib 1"), (TASKS, "tasks 1")]);
            assert!(fixture.install(false, &ALL).is_err());
            fixture.install(true, &ALL).unwrap();
            assert_eq!(read(&fixture.core()), ["lib 1", "tasks 1"]);
            assert_eq!(fs::read_to_string(data.join(TASKS)).unwrap(), "tasks 0");

            fixture.clean_old_install();
            assert!(!data.join("lib").exists() && !data.join("resource").exists());
            assert_eq!(read(&fixture.core()), ["lib 1", "tasks 1"]);
        }

        #[test]
        fn resources_that_are_not_selected_are_kept() {
            let fixture = Fixture::new();
            let own = fixture.root.path().join("data/resource");
            fs::create_dir_all(&own).unwrap();
            fs::write(own.join("tasks.json"), "own").unwrap();
            let release =
                |version| fixture.release(version, &[(MAA_CORE_LIB, version), (TASKS, version)]);
            release("1.0.0");
            fixture.install(false, &NO_RESOURCE).unwrap();
            fixture.clean_old_install();
            assert_eq!(read(&fixture.core()), ["1.0.0", "own"]);
            release("1.1.0");
            fixture.update(&ALL).unwrap();
            assert_eq!(read(&fixture.core()), ["1.1.0", "1.1.0"]);
            release("1.2.0");
            fixture.update(&NO_RESOURCE).unwrap();
            assert_eq!(read(&fixture.core()), ["1.2.0", "1.1.0"]);
        }
    }
}
