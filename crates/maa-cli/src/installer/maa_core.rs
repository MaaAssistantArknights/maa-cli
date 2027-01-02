//! Installation and repair of prebuilt MaaCore releases.

use std::{
    env::consts::{ARCH, DLL_PREFIX, DLL_SUFFIX, OS},
    iter,
    path::{self, Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use maa_config::cli::maa_core::Config;
use maa_dirs::MAA_CORE_LIB;
use maa_installer::{download::Download, verify::SizeVerifier};
use maa_snapshot::{Snapshot, Writer};
use maa_version::{VersionManifest, core};
use semver::Version;

use super::{LIBRARY, RESOURCE, core_files, extract, release, resource};
use crate::{config::cli::maa_core::CommonArgs, context::AppContext};

type Manifest = VersionManifest<core::Details>;

/// Installs the latest release, `force` discards the installed snapshots and rebuilds them.
pub async fn install(cx: &AppContext, force: bool, args: &CommonArgs) -> Result<()> {
    let config = args.apply(cx.config()?.core_config());
    let store = core_files::store(cx.dirs());
    if force {
        store.ensure_unused()?;
    } else if store.current()?.is_some() {
        bail!("MaaCore already installed, use `maa update` or `maa install --force`");
    }
    let manifest = fetch_manifest(cx, &config).await?;
    let package = Package::download(cx, manifest).await?;
    if force {
        let mut writer = store.create()?;
        writer.clear()?;
        // The installed files may be damaged, so none of them are reused.
        return package.install(writer, &[]);
    }
    let resources = resource::installed(cx.dirs()).ok().flatten();
    package.install(store.create()?, resources.as_ref().as_slice())
}

/// Updates the installed release if a newer one is available.
pub async fn update(cx: &AppContext, args: &CommonArgs) -> Result<()> {
    let config = args.apply(cx.config()?.core_config());
    let store = core_files::store(cx.dirs());
    let previous = store.current()?.context(
        "No MaaCore installed by maa-cli. Run `maa install` or update MaaCore with your package manager",
    )?;
    let manifest = fetch_manifest(cx, &config).await?;
    let installed = Version::parse(previous.name())?;
    if installed >= manifest.version {
        println!("MaaCore v{installed} is up to date");
        return Ok(store.gc()?);
    }
    let package = Package::download(cx, manifest).await?;
    let resources = resource::installed(cx.dirs()).ok().flatten();
    let sources: Vec<_> = iter::once(&previous).chain(&resources).collect();
    package.install(store.create()?, &sources)
}

async fn fetch_manifest(cx: &AppContext, config: &Config) -> Result<Manifest> {
    let name = format!("core-manifest-{}.json", config.channel());
    release::manifest(cx, &config.api_url(), &name).await
}

struct Package {
    version: Version,
    archive: Download,
}

impl Package {
    async fn download(cx: &AppContext, manifest: Manifest) -> Result<Self> {
        let asset = select_asset(&manifest, OS, ARCH).with_context(|| {
            format!(
                "No package for the current platform in release v{}",
                manifest.version
            )
        })?;
        let archive = release::package(
            cx,
            &asset.browser_download_url,
            &asset.name,
            SizeVerifier::new(asset.size),
        )
        .await?;
        Ok(Self {
            version: manifest.version,
            archive,
        })
    }

    fn install(self, mut writer: Writer<'_>, sources: &[&Snapshot]) -> Result<()> {
        let Self { version, archive } = self;
        extract(archive.path(), &mut writer, sources, extract_mapper, true)
            .context("Failed to install MaaCore")?;
        for (dir, file) in [(LIBRARY, MAA_CORE_LIB), (RESOURCE, "config.json")] {
            ensure!(
                writer.path().join(dir).join(file).is_file(),
                "The package is missing {dir}/{file}"
            );
        }
        writer.publish(&version.to_string())?;
        release::remove_package(&archive);
        println!("Installed MaaCore v{version}");
        Ok(())
    }
}

fn select_asset<'a>(manifest: &'a Manifest, os: &str, arch: &str) -> Option<&'a core::Asset> {
    let name = asset_name(&manifest.version, os, arch);
    manifest.details.assets.iter().find(|a| a.name == name)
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

fn extract_mapper(src: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        return map_windows(src);
    }
    let mut path_components = src.components();
    for c in path_components.by_ref() {
        match c {
            path::Component::Normal(c) => {
                if c == RESOURCE {
                    let mut dest = PathBuf::from(RESOURCE);
                    dest.extend(path_components);
                    return Some(dest);
                }
                if c
                    .to_str() // The DLL suffix may not be the last part of the file name
                    .is_some_and(|s| s.starts_with(DLL_PREFIX) && s.contains(DLL_SUFFIX))
                {
                    return Some(Path::new(LIBRARY).join(src.file_name()?));
                }
            }
            _ => continue,
        }
    }
    None
}

fn map_windows(src: &Path) -> Option<PathBuf> {
    if let Ok(path) = src.strip_prefix(RESOURCE) {
        return Some(Path::new(RESOURCE).join(path));
    }
    // Only DLLs beside MaaCore.dll are dependencies. Localized assemblies share file names.
    (src.components().count() == 1 && src.extension()?.eq_ignore_ascii_case("dll"))
        .then(|| Path::new(LIBRARY).join(src))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn windows_keeps_root_libraries_and_skips_localized_assemblies() {
        let map = |name: &str| map_windows(Path::new(name));
        assert_eq!(map("MaaCore.dll").unwrap(), Path::new("lib/MaaCore.dll"));
        assert_eq!(
            map("resource/config.json").unwrap(),
            Path::new("resource/config.json")
        );
        assert_eq!(map("externals/locales/de/Forms.resources.dll"), None);
        assert_eq!(map("externals/locales/fr/Forms.resources.dll"), None);
        assert_eq!(map("MaaCore.dll.config"), None);
    }

    #[test]
    fn test_extract_mapper() {
        assert_eq!(
            extract_mapper(Path::new(MAA_CORE_LIB)),
            Some(Path::new(LIBRARY).join(MAA_CORE_LIB))
        );

        assert_eq!(
            extract_mapper(&Path::new("resource").join("config.json")),
            Some(Path::new(RESOURCE).join("config.json"))
        );
        assert_eq!(extract_mapper(Path::new("misc")), None);
    }

    #[test]
    fn selects_release_for_platform() {
        const FIXTURE: &str = include_str!("../../../maa-version/fixtures/core_version.json");
        let manifest: Manifest = serde_json::from_str(FIXTURE).unwrap();
        for (os, arch, name) in [
            ("macos", "x86_64", "MAA-v4.26.1-macos-runtime-universal.zip"),
            (
                "macos",
                "aarch64",
                "MAA-v4.26.1-macos-runtime-universal.zip",
            ),
            ("linux", "x86_64", "MAA-v4.26.1-linux-x86_64.tar.gz"),
            ("linux", "aarch64", "MAA-v4.26.1-linux-aarch64.tar.gz"),
            ("windows", "x86_64", "MAA-v4.26.1-win-x64.zip"),
            ("windows", "aarch64", "MAA-v4.26.1-win-arm64.zip"),
        ] {
            let asset = select_asset(&manifest, os, arch).unwrap();
            assert_eq!(asset.name, name);
            assert!(asset.browser_download_url.ends_with(name));
        }
    }

    /// Installs packages from a local server.
    mod install {
        use std::{
            collections::BTreeSet,
            fs,
            io::{Cursor, Write},
            sync::{
                Arc, Mutex,
                atomic::{AtomicUsize, Ordering},
            },
            thread,
        };

        use super::*;
        use crate::{
            cleanup::{CleanupTarget, cleanup},
            installer::core_files::CoreFiles,
        };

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
            size_error: Arc<AtomicUsize>,
        }

        impl Fixture {
            fn new() -> Self {
                let root = tempfile::tempdir().unwrap();
                let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
                let url = format!("http://{}", server.server_addr());
                fs::create_dir(root.path().join("config")).unwrap();
                fs::write(
                    root.path().join("config/cli.toml"),
                    format!("[core]\napi_url = '{url}'"),
                )
                .unwrap();
                let release = Arc::new(Mutex::new((String::new(), Vec::new())));
                let size_error = Arc::new(AtomicUsize::new(0));
                thread::spawn({
                    let size_error = size_error.clone();
                    let (server, release) = (server.clone(), release.clone());
                    move || {
                        for request in server.incoming_requests() {
                            let (version, package) = release.lock().unwrap().clone();
                            let body = if request.url().ends_with(".json") {
                                let name = asset_name(&Version::parse(&version).unwrap(), OS, ARCH);
                                let manifest = serde_json::json!({
                                    "version": version,
                                    "details": { "assets": [{
                                        "name": name,
                                        "size": package.len() + size_error.load(Ordering::Relaxed),
                                        "browser_download_url": format!("{url}/{name}"),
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
                    size_error,
                }
            }

            /// Releases a version with the given library and resources.
            fn release(&self, version: &str, files: &[(&str, &str)]) {
                *self.release.lock().unwrap() = (version.to_owned(), package(files));
            }

            fn install(&self, force: bool) -> Result<()> {
                let cx = AppContext::for_test_at(self.root.path());
                crate::worker::block_on(super::super::install(&cx, force, &CommonArgs::default()))?
            }

            fn update(&self) -> Result<()> {
                crate::worker::block_on(super::super::update(
                    &AppContext::for_test_at(self.root.path()),
                    &CommonArgs::default(),
                ))?
            }

            fn core(&self) -> CoreFiles {
                CoreFiles::find(AppContext::for_test_at(self.root.path()).dirs()).unwrap()
            }

            fn clean_old_install(&self) {
                let cx = AppContext::for_test_at(self.root.path());
                cleanup(&cx, &[CleanupTarget::OldInstall]).unwrap();
            }

            fn count_versions(&self) -> usize {
                let versions = self.root.path().join("data/core/snapshots");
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
                core.resource().unwrap().join("config.json"),
            ]
            .map(|path| fs::read_to_string(path).unwrap())
        }

        const CONFIG: &str = "resource/config.json";

        #[test]
        fn updates_do_not_change_the_version_in_use() {
            let fixture = Fixture::new();
            fixture.release("1.0.0", &[
                (MAA_CORE_LIB, "lib 1"),
                (CONFIG, "config 1"),
                ("resource/old.png", "old"),
                ("README.md", "ignored"),
            ]);
            fixture.install(false).unwrap();
            assert!(fixture.install(false).is_err());

            let running = fixture.core();
            fixture.release("1.1.0", &[(MAA_CORE_LIB, "lib 2"), (CONFIG, "config 2")]);
            fixture.update().unwrap();
            assert_eq!(read(&running), ["lib 1", "config 1"]);
            assert!(running.resource().unwrap().join("old.png").exists());
            assert_eq!(read(&fixture.core()), ["lib 2", "config 2"]);
            assert!(!fixture.core().resource().unwrap().join("old.png").exists());

            assert_eq!(fixture.count_versions(), 2);
            drop(running);
            fixture.update().unwrap();
            assert_eq!(fixture.count_versions(), 1);
            assert_eq!(read(&fixture.core()), ["lib 2", "config 2"]);
        }

        #[cfg(unix)]
        #[test]
        fn up_to_date_core_does_not_need_a_staging_directory() {
            use std::os::unix::fs::PermissionsExt;

            let fixture = Fixture::new();
            fixture.release("1.0.0", &[(MAA_CORE_LIB, "lib"), (CONFIG, "config")]);
            fixture.install(false).unwrap();

            let versions = fixture.root.path().join("data/core/snapshots");
            let permissions = fs::metadata(&versions).unwrap().permissions();
            fs::set_permissions(&versions, fs::Permissions::from_mode(0o555)).unwrap();
            let result = fixture.update();
            fs::set_permissions(&versions, permissions).unwrap();
            result.unwrap();
        }

        #[test]
        fn force_replaces_an_unreadable_snapshot_without_using_old_files() {
            let fixture = Fixture::new();
            let files = [(MAA_CORE_LIB, "lib"), (CONFIG, "config")];
            fixture.release("1.0.0", &files);
            fixture.install(false).unwrap();
            let lock = fixture.core().snapshot().unwrap().lock_path();
            fs::remove_file(lock).unwrap();
            assert!(fixture.install(false).is_err());
            assert!(fixture.update().is_err());
            fixture.install(true).unwrap();
            assert_eq!(read(&fixture.core()), ["lib", "config"]);
            assert_eq!(fixture.count_versions(), 1);
        }

        #[test]
        fn successful_installs_remove_the_downloaded_packages() {
            let fixture = Fixture::new();
            let cx = AppContext::for_test_at(fixture.root.path());
            let files = [(MAA_CORE_LIB, "lib"), (CONFIG, "config")];
            fixture.release("1.0.0", &files);
            fixture.install(false).unwrap();
            fixture.release("1.1.0", &files);
            fixture.update().unwrap();
            let cached = || {
                let entries = fs::read_dir(cx.dirs().cache()).unwrap();
                let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
                names.collect::<BTreeSet<_>>()
            };
            let packages = [(1, 0, 0), (1, 1, 0)].map(|(major, minor, patch)| {
                asset_name(&Version::new(major, minor, patch), OS, ARCH)
            });
            assert!(packages.iter().all(|name| !cached().contains(name)));

            cleanup(&cx, &[CleanupTarget::CliCache]).unwrap();
            assert!(cached().is_empty());
        }

        #[test]
        fn repair_requires_all_readers_to_exit_and_rebuilds_identical_versions() {
            let fixture = Fixture::new();
            fixture.release("1.0.0", &[(MAA_CORE_LIB, "lib"), (CONFIG, "base")]);
            fixture.install(false).unwrap();
            let old = fixture.core();
            fixture.release("2.0.0", &[(MAA_CORE_LIB, "new"), (CONFIG, "base")]);
            fixture.update().unwrap();
            let current = fixture.core();
            let path = current.snapshot().unwrap().path().to_owned();
            drop(current);
            assert!(
                fixture
                    .install(true)
                    .unwrap_err()
                    .to_string()
                    .contains("in use")
            );
            drop(old);
            fs::write(path.join(CONFIG), "broken").unwrap();
            fs::write(path.join("stale"), []).unwrap();
            fixture.install(true).unwrap();
            assert_eq!(read(&fixture.core()), ["new", "base"]);
            assert_eq!(path, fixture.root.path().join("data/core/snapshots/2.0.0"));
            assert_eq!(fixture.core().snapshot().unwrap().path(), path);
            assert!(!path.join("stale").exists());
            assert_eq!(fixture.count_versions(), 1);
        }

        #[test]
        fn failed_download_verification_preserves_the_installation_before_repair() {
            let fixture = Fixture::new();
            fixture.release("1.0.0", &[(MAA_CORE_LIB, "old"), (CONFIG, "base")]);
            fixture.install(false).unwrap();
            fixture.release("1.0.0", &[(MAA_CORE_LIB, "new"), (CONFIG, "base")]);
            fixture.size_error.store(1, Ordering::Relaxed);
            let error = fixture.install(true).unwrap_err();
            assert_eq!(
                error
                    .downcast_ref::<maa_installer::error::Error>()
                    .unwrap()
                    .kind(),
                maa_installer::error::ErrorKind::Verify
            );
            assert_eq!(read(&fixture.core()), ["old", "base"]);
        }

        #[test]
        fn failed_rebuild_leaves_no_current_and_allows_normal_install() {
            let fixture = Fixture::new();
            let root = fixture.root.path().join("data/core");
            let files = [(MAA_CORE_LIB, "lib"), (CONFIG, "base")];
            fixture.release("1.0.0", &files);
            fixture.install(false).unwrap();
            assert_eq!(fs::read(root.join("current")).unwrap(), b"1.0.0");
            fs::write(root.join("current.json"), "stale").unwrap();
            fixture.release("1.0.0", &[(MAA_CORE_LIB, "lib")]);
            assert!(fixture.install(true).is_err());
            assert!(!root.join("current").exists());
            assert!(!root.join("current.json").exists());
            assert_eq!(fixture.count_versions(), 0);
            assert!(fixture.core().snapshot().is_none());
            fixture.release("1.0.0", &files);
            fixture.install(false).unwrap();
            assert_eq!(read(&fixture.core()), ["lib", "base"]);
        }

        #[test]
        fn migrates_legacy_string_version_snapshot_only_on_upgrade() {
            let fixture = Fixture::new();
            let root = fixture.root.path().join("data/core");
            let legacy = root.join("versions/old");
            fs::create_dir_all(legacy.join("lib")).unwrap();
            fs::create_dir_all(legacy.join("resource")).unwrap();
            fs::write(legacy.join("lib").join(MAA_CORE_LIB), "lib").unwrap();
            fs::write(legacy.join(CONFIG), "base").unwrap();
            fs::write(legacy.join("usage.lock"), []).unwrap();
            let record = root.join("current.json");
            fs::write(&record, r#"{"directory":"old","info":"1.0.0"}"#).unwrap();

            let files = [(MAA_CORE_LIB, "lib"), (CONFIG, "base")];
            fixture.release("1.0.0", &files);
            fixture.update().unwrap();
            assert!(!root.join("snapshots").exists());
            assert!(record.exists());

            fixture.release("2.0.0", &[(MAA_CORE_LIB, "lib 2"), (CONFIG, "base 2")]);
            fixture.update().unwrap();
            assert!(!record.exists());
            assert_eq!(fixture.core().snapshot().unwrap().name(), "2.0.0");
            assert_eq!(read(&fixture.core()), ["lib 2", "base 2"]);
        }

        #[test]
        fn failed_updates_keep_the_installed_version() {
            let fixture = Fixture::new();
            let files = [(MAA_CORE_LIB, "lib"), (CONFIG, "config")];
            fixture.release("1.0.0", &files);
            fixture.install(false).unwrap();

            let dependency = format!("{DLL_PREFIX}Other{DLL_SUFFIX}");
            fixture.release("1.1.0", &[(&dependency, "dependency"), (CONFIG, "config")]);
            assert!(
                fixture
                    .update()
                    .unwrap_err()
                    .to_string()
                    .contains(MAA_CORE_LIB)
            );
            fixture.release("1.2.0", &[
                (MAA_CORE_LIB, "lib"),
                ("resource/other.json", "{}"),
            ]);
            assert!(fixture.update().unwrap_err().to_string().contains(CONFIG));
            *fixture.release.lock().unwrap() = ("1.3.0".to_owned(), b"no archive".to_vec());
            assert!(fixture.update().is_err());
            // Different entries can map to the same file.
            fixture.release("1.4.0", &[
                (MAA_CORE_LIB, "lib"),
                (CONFIG, "config"),
                ("resource/./config.json", "different"),
            ]);
            let error = fixture.update().unwrap_err();
            assert_eq!(
                error.downcast_ref::<std::io::Error>().unwrap().kind(),
                std::io::ErrorKind::AlreadyExists
            );
            assert_eq!(read(&fixture.core()), ["lib", "config"]);
            assert_eq!(fixture.count_versions(), 1);
        }

        #[test]
        fn files_of_older_versions_are_kept_until_the_cleanup() {
            let fixture = Fixture::new();
            let data = fixture.root.path().join("data");
            fs::create_dir_all(data.join("lib")).unwrap();
            fs::create_dir_all(data.join("resource")).unwrap();
            fs::write(data.join("lib").join(MAA_CORE_LIB), "lib 0").unwrap();
            fs::write(data.join(CONFIG), "config 0").unwrap();
            assert!(fixture.core().library().is_none());
            assert!(fixture.core().resource().is_none());

            fixture.release("1.0.0", &[(MAA_CORE_LIB, "lib 1"), (CONFIG, "config 1")]);
            assert!(
                fixture
                    .update()
                    .unwrap_err()
                    .to_string()
                    .contains("maa install")
            );
            fixture.install(false).unwrap();
            assert_eq!(read(&fixture.core()), ["lib 1", "config 1"]);
            assert_eq!(fs::read_to_string(data.join(CONFIG)).unwrap(), "config 0");

            fixture.clean_old_install();
            assert!(!data.join("lib").exists() && !data.join("resource").exists());
            assert_eq!(read(&fixture.core()), ["lib 1", "config 1"]);
        }
    }
}
