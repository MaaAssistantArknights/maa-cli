//! Installation and repair of prebuilt MaaCore releases.

use std::{
    env::consts::{ARCH, DLL_PREFIX, DLL_SUFFIX, OS},
    path::{self, Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use maa_installer::verify::SizeVerifier;
use maa_version::{VersionManifest, core};
use semver::Version;

use super::{LIBRARY, RESOURCE, core_files, resource};
use crate::{config::cli::maa_core::CommonArgs, context::AppContext};

pub enum Mode {
    Install { force: bool },
    Update,
}

/// Checks and downloads a release before locking the store for extraction.
pub async fn install(cx: &AppContext, mode: Mode, args: &CommonArgs) -> Result<()> {
    let config = args.apply(cx.config()?.core_config());
    let dirs = cx.dirs();
    let store = core_files::store(dirs);
    let force = matches!(mode, Mode::Install { force: true });
    let previous = match mode {
        Mode::Install { force: true } => {
            store.ensure_unused()?;
            None
        }
        Mode::Install { force: false } => {
            if store.current()?.is_some() {
                bail!("MaaCore already installed, use `maa update` or `maa install --force`");
            }
            None
        }
        Mode::Update => Some(store.current()?.context(
            "No MaaCore installed by maa-cli. Run `maa install` or update MaaCore with your package manager",
        )?),
    };
    let manifest = super::manifest::<core::Details>(
        cx,
        &config.api_url(),
        &format!("core-manifest-{}.json", config.channel()),
    )
    .await?;
    if let Some(checked) = &previous {
        let installed = Version::parse(checked.name())?;
        if installed >= manifest.version {
            println!("MaaCore v{installed} is up to date");
            return Ok(store.confirm(checked)?);
        }
    }
    let asset = select_asset(&manifest, OS, ARCH).with_context(|| {
        format!(
            "No package for the current platform in release v{}",
            manifest.version
        )
    })?;
    let archive = super::package(
        cx,
        &asset.browser_download_url,
        &asset.name,
        SizeVerifier::new(asset.size),
    )
    .await?;
    let resources = if force {
        None
    } else {
        resource::installed(dirs).ok().flatten()
    };
    let old = previous.as_ref();
    let mut writer = if force {
        let mut writer = store.create()?;
        writer.clear()?;
        writer
    } else {
        super::create_snapshot(&store, old)?
    };
    let sources: Vec<_> = old.into_iter().chain(resources.as_ref()).collect();
    super::extract(
        archive.path(),
        &mut writer,
        &sources,
        |path| extract_mapper(path, Path::new(LIBRARY), Path::new(RESOURCE)),
        true,
    )
    .context("Failed to install MaaCore")?;
    core_files::check_package(writer.path())?;
    writer.publish(&manifest.version.to_string())?;
    super::remove_package(archive.path());
    println!("Installed MaaCore v{}", manifest.version);
    Ok(())
}

fn select_asset<'a>(
    manifest: &'a VersionManifest<core::Details>,
    os: &str,
    arch: &str,
) -> Option<&'a core::Asset> {
    let name = asset_name(&manifest.version, os, arch);
    manifest.details.assets.iter().find(|a| a.name == name)
}

/// Get the name of the asset for the current platform
#[cfg(test)]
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

fn extract_mapper(src: &Path, lib_dir: &Path, resource_dir: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        return map_windows(src, lib_dir, resource_dir);
    }
    let mut path_components = src.components();
    for c in path_components.by_ref() {
        match c {
            path::Component::Normal(c) => {
                if c == "resource" {
                    // The components.as_path() is not working
                    // because it return a path with / as separator on windows
                    // I don't know why
                    let mut dest = resource_dir.to_path_buf();
                    for c in path_components.by_ref() {
                        dest.push(c);
                    }
                    return Some(dest);
                }
                if c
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

fn map_windows(src: &Path, lib_dir: &Path, resource_dir: &Path) -> Option<PathBuf> {
    if let Ok(path) = src.strip_prefix(RESOURCE) {
        return Some(resource_dir.join(path));
    }
    // Only DLLs beside MaaCore.dll are dependencies. Localized assemblies share file names.
    (src.components().count() == 1 && src.extension()?.eq_ignore_ascii_case("dll"))
        .then(|| lib_dir.join(src))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_dirs::MAA_CORE_LIB;

    use super::*;

    #[test]
    fn windows_keeps_root_libraries_and_skips_localized_assemblies() {
        let map = |name: &str| map_windows(Path::new(name), Path::new("lib"), Path::new("res"));
        assert_eq!(map("MaaCore.dll").unwrap(), Path::new("lib/MaaCore.dll"));
        assert_eq!(
            map("resource/config.json").unwrap(),
            Path::new("res/config.json")
        );
        assert_eq!(map("externals/locales/de/Forms.resources.dll"), None);
        assert_eq!(map("externals/locales/fr/Forms.resources.dll"), None);
        assert_eq!(map("MaaCore.dll.config"), None);
    }

    #[test]
    fn test_extract_mapper() {
        let lib_dir = Path::new("/home/user/.local/share/maa/lib");
        let resource_dir = Path::new("/home/user/.local/share/maa/resource");

        assert_eq!(
            extract_mapper(Path::new(MAA_CORE_LIB), lib_dir, resource_dir),
            Some(lib_dir.join(MAA_CORE_LIB))
        );

        assert_eq!(
            extract_mapper(
                &Path::new("resource").join("config.json"),
                lib_dir,
                resource_dir
            ),
            Some(resource_dir.join("config.json"))
        );
        assert_eq!(
            extract_mapper(Path::new("misc"), lib_dir, resource_dir),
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
    #[test]
    fn selects_release_for_platform() {
        let manifest: VersionManifest<core::Details> = serde_json::from_str(FIXTURE_JSON).unwrap();
        assert_eq!(manifest.version, Version::new(4, 26, 1));
        for (os, arch) in [
            ("linux", "x86_64"),
            ("linux", "aarch64"),
            ("windows", "x86_64"),
            ("windows", "aarch64"),
            ("macos", "aarch64"),
        ] {
            let selected = select_asset(&manifest, os, arch).unwrap();
            assert_eq!(selected.name, asset_name(&manifest.version, os, arch));
            assert!(selected.browser_download_url.ends_with(&selected.name));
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
            downloads: Arc<AtomicUsize>,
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
                    format!("[core]\ntest_time = 0\napi_url = '{url}'"),
                )
                .unwrap();
                let release = Arc::new(Mutex::new((String::new(), Vec::new())));
                let downloads = Arc::new(AtomicUsize::new(0));
                let size_error = Arc::new(AtomicUsize::new(0));
                thread::spawn({
                    let downloads = downloads.clone();
                    let size_error = size_error.clone();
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
                                        "size": package.len() + size_error.load(Ordering::Relaxed),
                                        "browser_download_url": format!("{url}/{name}"),
                                    }] },
                                });
                                serde_json::to_vec(&manifest).unwrap()
                            } else {
                                downloads.fetch_add(1, Ordering::Relaxed);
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
                    downloads,
                    size_error,
                }
            }

            /// Releases a version with the given library and resources.
            fn release(&self, version: &str, files: &[(&str, &str)]) {
                *self.release.lock().unwrap() = (version.to_owned(), package(files));
            }

            fn install(&self, force: bool) -> Result<()> {
                let cx = AppContext::for_test_at(self.root.path());
                crate::worker::block_on(super::super::install(
                    &cx,
                    Mode::Install { force },
                    &CommonArgs::default(),
                ))?
            }

            fn update(&self) -> Result<()> {
                crate::worker::block_on(super::super::install(
                    &AppContext::for_test_at(self.root.path()),
                    Mode::Update,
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
            let packages = [(1, 0, 0), (1, 1, 0)]
                .map(|(major, minor, patch)| this_asset_name(&Version::new(major, minor, patch)));
            assert!(packages.iter().all(|name| !cached().contains(name)));

            cleanup(&cx, &[CleanupTarget::CliCache]).unwrap();
            assert!(cached().is_empty());
        }

        #[test]
        fn concurrent_updates_publish_once_and_can_retry_after_contention() {
            let fixture = Fixture::new();
            fixture.release("1.0.0", &[(MAA_CORE_LIB, "old"), (CONFIG, "base")]);
            fixture.install(false).unwrap();
            fixture.release("2.0.0", &[(MAA_CORE_LIB, "new"), (CONFIG, "base")]);
            let start = std::sync::Barrier::new(2);
            let before = fixture.downloads.load(Ordering::Relaxed);
            let results = thread::scope(|threads| {
                let update = || {
                    start.wait();
                    fixture.update()
                };
                let other = threads.spawn(update);
                [update(), other.join().unwrap()]
            });
            assert!(results.iter().any(Result::is_ok), "{results:?}");
            for error in results.into_iter().filter_map(Result::err) {
                assert!(
                    error
                        .root_cause()
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::WouldBlock)
                        || error.to_string() == "Installation changed during update, please retry",
                    "{error:#}"
                );
            }
            assert_eq!(read(&fixture.core()), ["new", "base"]);
            let after = fixture.downloads.load(Ordering::Relaxed);
            assert!((1..=2).contains(&(after - before)));
            fixture.update().unwrap();
            assert_eq!(fixture.downloads.load(Ordering::Relaxed), after);
            assert_eq!(fixture.count_versions(), 1);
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
        fn migrates_only_after_success_and_preserves_pinned_legacy_directories() {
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
            let running = fixture.core();
            let files = [(MAA_CORE_LIB, "lib"), (CONFIG, "base")];
            fixture.release("1.0.0", &files);
            fixture.update().unwrap();
            assert!(!root.join("snapshots").exists());
            fixture.release("2.0.0", &[(CONFIG, "new")]);
            assert!(fixture.update().is_err());
            assert!(record.exists());
            assert!(!root.join("current").exists());
            fixture.release("2.0.0", &files);
            fixture.update().unwrap();
            assert_eq!(read(&running), ["lib", "base"]);
            assert!(!record.exists());
            assert!(root.join("current").is_file());
            assert!(legacy.exists());
            drop(running);
            fs::write(&record, "stale").unwrap();
            fixture.update().unwrap();
            assert!(!record.exists());
            assert!(!root.join("versions").exists());
        }

        #[test]
        fn conflicting_mapped_paths_do_not_publish_an_invalid_index() {
            let fixture = Fixture::new();
            fixture.release("1.0.0", &[(MAA_CORE_LIB, "old"), (CONFIG, "base")]);
            fixture.install(false).unwrap();
            for (first, second) in [
                ("base", "different"),
                ("different", "base"),
                ("base", "base"),
            ] {
                fixture.release("2.0.0", &[
                    (MAA_CORE_LIB, "old"),
                    (CONFIG, first),
                    ("resource/./config.json", second),
                ]);
                let error = fixture.update().unwrap_err();
                assert_eq!(
                    error.downcast_ref::<std::io::Error>().unwrap().kind(),
                    std::io::ErrorKind::AlreadyExists
                );
                assert_eq!(read(&fixture.core()), ["old", "base"]);
                assert_eq!(fixture.count_versions(), 1);
            }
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
