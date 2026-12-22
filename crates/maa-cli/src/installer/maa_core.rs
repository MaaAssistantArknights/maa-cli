// This file is used to download and extract prebuilt packages of maa-core.

use std::{
    cell::{Cell, OnceCell},
    env::consts::{ARCH, DLL_PREFIX, DLL_SUFFIX, OS},
    path::{self, Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use log::warn;
use maa_dirs::{Ensure, MAA_CORE_LIB};
use maa_installer::{
    manifest::{Asset, Manifest},
    reuse::{Previous, share_tree},
    verify::SizeVerifier,
};
use maa_snapshot::Snapshot;
use maa_version::{VersionManifest, core};
use semver::Version;

// use super::reporter::StepReporter;
use crate::{
    App,
    config::cli::maa_core::{CommonArgs, Components},
    core_files::{CoreFiles, CoreInfo, LIBRARY, RESOURCE},
    state::CORE_VERSION,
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
pub(crate) fn this_asset_name(version: &Version) -> String {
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

impl App {
    /// Publish a version of MaaCore next to the installed one, which stays as it is until then.
    fn install_package(&self, args: &CommonArgs, current_version: Option<&Version>) -> Result<()> {
        let config = self.config()?.core_config().apply_args(args);
        let components = config.components();

        let store = self.core_store();
        let Some(writer) = store.writer()? else {
            bail!("Another process is installing MaaCore")
        };
        let installed = store.acquire().unwrap_or_else(|e| {
            warn!("Ignoring the damaged installation of MaaCore: {e}");
            None
        });
        let staging = writer.stage()?;
        let lib_dir = staging.path().join(LIBRARY);
        let resource_dir = staging.path().join(RESOURCE);
        // Without a snapshot, share the files installed by a version before 0.8.
        let previous = installed
            .as_ref()
            .map_or(self.dirs().data(), Snapshot::path);

        let version = OnceCell::new();
        let extracted = Cell::new(false);
        let mut installer = maa_installer::installer::Installer::new(
            self.http()?.clone(),
            config.api_url(),
            |file| {
                let manifest = CoreManifest::from_reader(file)?;
                let _ = version.set(manifest.version().clone());
                Ok(manifest)
            },
            |src| extract_mapper(src, &lib_dir, &resource_dir, components),
        )
        .with_test_duration(config.test_time())
        .with_previous(Previous::new(previous, staging.path()))
        .with_post_install_hook(|| {
            extracted.set(true);
            Ok(())
        });
        if let Some(version) = current_version {
            installer = installer.with_current_version(version);
        }
        installer
            .exec(
                self.dirs().cache().ensure()?,
                &format!("core-manifest-{}.json", config.channel()),
            )
            .context("Failed to install MaaCore")?;

        if extracted.get() {
            ensure!(
                !components.library || lib_dir.join(MAA_CORE_LIB).exists(),
                "The package contains no MaaCore"
            );
            ensure!(
                !components.resource || resource_dir.exists(),
                "The package contains no resource"
            );
            if let Some(installed) = &installed {
                for (selected, name) in [
                    (components.library, LIBRARY),
                    (components.resource, RESOURCE),
                ] {
                    let dir = installed.path().join(name);
                    if !selected && dir.exists() {
                        share_tree(&dir, &staging.path().join(name))
                            .with_context(|| format!("Failed to keep {}", dir.display()))?;
                    }
                }
            }
            let version = version.into_inner().context("Missing MaaCore version")?;
            writer.publish(staging, CoreInfo { version })?;

            // Replaced by the snapshot. A component that is not selected may be managed by the
            // user.
            for (selected, dir) in [
                (components.library, self.dirs().library()),
                (components.resource, self.dirs().resource()),
            ] {
                if selected
                    && dir.symlink_metadata().is_ok()
                    && let Err(e) = std::fs::remove_dir_all(dir)
                {
                    warn!("Could not remove {}: {e}", dir.display());
                }
            }
        }

        drop(installed);
        if let Err(e) = writer.collect() {
            warn!("Could not remove old versions of MaaCore: {e}");
        }
        Ok(())
    }

    pub(crate) fn install_core(&self, force: bool, args: &CommonArgs) -> Result<()> {
        if !force
            && CoreFiles::find(self)?
                .library
                .is_some_and(|dir| self.installed_by_maa(&dir))
        {
            bail!(
                "MaaCore already exists, use `maa update` to update it or `maa install --force` to force reinstall"
            )
        }

        self.install_package(args, None)
    }

    pub(crate) fn update_core(&self, args: &CommonArgs) -> Result<()> {
        let config = self.config()?.core_config().apply_args(args);

        let components = config.components();
        // Check if any component is specified
        if !(components.library || components.resource) {
            bail!("No component specified, aborting");
        }
        // Check if MaaCore is installed and installed by maa
        let CoreFiles {
            library, resource, ..
        } = CoreFiles::find(self)?;
        for (selected, name, dir) in [
            (components.library, "MaaCore", library),
            (components.resource, "MaaCore resource", resource),
        ] {
            if selected
                && let Some(dir) = dir
                && !self.installed_by_maa(&dir)
            {
                bail!(
                    "{name} found at {} but not installed by maa, aborting",
                    dir.display()
                )
            }
        }

        let current = self.core_store().current()?;
        let version = current.map(|current| current.info.version);
        self.install_package(args, version.as_ref().or_else(|| CORE_VERSION.as_ref()))
    }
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

    /// Install packages from a local server.
    mod install {
        use std::{
            fs,
            io::Write,
            sync::{Arc, Mutex},
        };

        use super::*;

        type Files<'a> = &'a [(&'a str, &'a str)];

        fn package(files: Files<'_>) -> Result<Vec<u8>> {
            if cfg!(target_os = "linux") {
                let gz = flate2::write::GzEncoder::new(Vec::new(), Default::default());
                let mut tar = tar::Builder::new(gz);
                for (name, content) in files {
                    let mut header = tar::Header::new_gnu();
                    header.set_size(content.len() as u64);
                    header.set_mode(0o644);
                    tar.append_data(&mut header, name, content.as_bytes())?;
                }
                Ok(tar.into_inner()?.finish()?)
            } else {
                let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
                for (name, content) in files {
                    zip.start_file(*name, zip::write::SimpleFileOptions::default())?;
                    zip.write_all(content.as_bytes())?;
                }
                Ok(zip.finish()?.into_inner())
            }
        }

        struct Release {
            root: tempfile::TempDir,
            server: Arc<tiny_http::Server>,
            package: Arc<Mutex<(String, Vec<u8>)>>,
        }

        impl Release {
            fn new() -> Result<Self> {
                let root = tempfile::tempdir()?;
                let server =
                    tiny_http::Server::http("127.0.0.1:0").map_err(anyhow::Error::from_boxed)?;
                let url = format!("http://{}", server.server_addr());
                fs::create_dir(root.path().join("config"))?;
                fs::write(
                    root.path().join("config/cli.toml"),
                    format!("[core]\ntest_time = 0\napi_url = '{url}'"),
                )?;
                let server = Arc::new(server);
                let package = Arc::new(Mutex::new((String::new(), Vec::new())));
                std::thread::spawn({
                    let (server, package) = (server.clone(), package.clone());
                    move || {
                        for request in server.incoming_requests() {
                            let (version, content) = package.lock().unwrap().clone();
                            let body = if request.url() == "/stable.json" {
                                let name = this_asset_name(&Version::parse(&version).unwrap());
                                serde_json::to_vec(&serde_json::json!({
                                    "version": version,
                                    "details": { "assets": [{
                                        "name": name,
                                        "size": content.len(),
                                        "browser_download_url": format!("{url}/{name}"),
                                        "mirrors": [],
                                    }] },
                                }))
                                .unwrap()
                            } else {
                                content
                            };
                            let _ = request.respond(tiny_http::Response::from_data(body));
                        }
                    }
                });
                Ok(Self {
                    root,
                    server,
                    package,
                })
            }

            fn publish(&self, version: &str, content: Vec<u8>) {
                *self.package.lock().unwrap() = (version.to_owned(), content);
            }

            /// Every command runs in a process of its own.
            fn app(&self) -> App {
                App::for_test_at(self.root.path())
            }

            fn files(&self) -> Result<CoreFiles> {
                CoreFiles::find(&self.app())
            }

            fn versions(&self) -> Result<usize> {
                Ok(fs::read_dir(self.root.path().join("data/core/snapshots"))?.count())
            }
        }

        impl Drop for Release {
            fn drop(&mut self) {
                self.server.unblock();
            }
        }

        impl CoreFiles {
            fn read(&self) -> Result<[String; 2]> {
                let library = self.library.as_ref().context("library")?;
                let resource = self.resource.as_ref().context("resource")?;
                Ok([
                    fs::read_to_string(library.join(MAA_CORE_LIB))?,
                    fs::read_to_string(resource.join("tasks.json"))?,
                ])
            }
        }

        const LIBRARY_ONLY: CommonArgs = CommonArgs {
            channel: None,
            no_resource: true,
            test_time: None,
            api_url: None,
        };

        #[test]
        fn update_leaves_the_version_in_use_alone() -> Result<()> {
            let release = Release::new()?;
            let data = release.root.path().join("data");
            for (dir, file, content) in [
                ("lib", MAA_CORE_LIB, "lib 0"),
                ("resource", "tasks.json", "tasks 0"),
            ] {
                fs::create_dir_all(data.join(dir))?;
                fs::write(data.join(dir).join(file), content)?;
            }
            assert_eq!(release.files()?.read()?, ["lib 0", "tasks 0"]);

            release.publish(
                "1.0.0",
                package(&[
                    (MAA_CORE_LIB, "lib 1"),
                    ("resource/tasks.json", "tasks 0"),
                    ("resource/old.png", "old"),
                    ("README.md", "ignored"),
                ])?,
            );
            assert!(
                release
                    .app()
                    .install_core(false, &CommonArgs::default())
                    .is_err()
            );
            release.app().install_core(true, &CommonArgs::default())?;
            assert!(!data.join("lib").exists() && !data.join("resource").exists());

            let running = release.files()?;
            release.publish(
                "1.1.0",
                package(&[(MAA_CORE_LIB, "lib 2"), ("resource/tasks.json", "tasks 2")])?,
            );
            release.app().update_core(&CommonArgs::default())?;
            assert_eq!(running.read()?, ["lib 1", "tasks 0"]);
            let resource = running.resource.as_ref().context("resource")?;
            assert_eq!(fs::read_to_string(resource.join("old.png"))?, "old");
            let updated = release.files()?;
            assert_eq!(updated.read()?, ["lib 2", "tasks 2"]);
            let resource = updated.resource.as_ref().context("resource")?;
            assert!(!resource.join("old.png").exists());

            assert_eq!(release.versions()?, 2);
            drop(running);
            release.app().update_core(&CommonArgs::default())?;
            assert_eq!(release.versions()?, 1);
            assert_eq!(updated.read()?, ["lib 2", "tasks 2"]);
            Ok(())
        }

        #[test]
        fn failed_update_keeps_the_installed_version() -> Result<()> {
            let release = Release::new()?;
            let files = [(MAA_CORE_LIB, "lib"), ("resource/tasks.json", "tasks")];
            release.publish("1.0.0", package(&files)?);
            release.app().install_core(false, &CommonArgs::default())?;

            for (version, content) in [
                ("1.1.0", b"not an archive".to_vec()),
                ("1.2.0", package(&files[..1])?),
                ("1.3.0", package(&files[1..])?),
            ] {
                release.publish(version, content);
                assert!(release.app().update_core(&CommonArgs::default()).is_err());
                assert_eq!(release.files()?.read()?, ["lib", "tasks"]);
                assert_eq!(release.versions()?, 1);
            }

            fs::write(release.root.path().join("data/core/current.json"), "{")?;
            assert!(release.files().is_err());
            release.publish("1.4.0", package(&files)?);
            assert!(release.app().update_core(&CommonArgs::default()).is_err());
            release.app().install_core(true, &CommonArgs::default())?;
            assert_eq!(release.files()?.read()?, ["lib", "tasks"]);
            Ok(())
        }

        #[test]
        fn unselected_resource_is_kept() -> Result<()> {
            let release = Release::new()?;
            let files = |version: &str| {
                package(&[(MAA_CORE_LIB, version), ("resource/tasks.json", version)])
            };
            let own = release.root.path().join("data/resource");
            fs::create_dir_all(&own)?;
            fs::write(own.join("tasks.json"), "own")?;
            release.publish("1.0.0", files("1")?);
            release.app().install_core(false, &LIBRARY_ONLY)?;
            assert_eq!(release.files()?.read()?, ["1", "own"]);

            release.publish("1.1.0", files("2")?);
            release.app().update_core(&CommonArgs::default())?;
            assert_eq!(release.files()?.read()?, ["2", "2"]);
            release.publish("1.2.0", files("3")?);
            release.app().update_core(&LIBRARY_ONLY)?;
            assert_eq!(release.files()?.read()?, ["3", "2"]);
            Ok(())
        }
    }
}
