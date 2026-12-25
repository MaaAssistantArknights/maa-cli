use std::{
    borrow::Cow,
    fs::{DirEntry, read_dir},
    path::{Path, PathBuf},
    sync::LazyLock,
};

use anyhow::{Result, bail};
use maa_question::{Confirm, Resolver};

use crate::{context::AppContext, dirs::Dirs};

pub trait PathProvider {
    /// Path to a directory to be cleaned up
    fn target_dir<'a>(&'a self, dirs: &'a Dirs) -> Cow<'a, Path>;

    /// Name of a directory to be cleaned up as well in the state directory of every device
    fn device_dir(&self) -> Option<&'static str> {
        None
    }

    /// Determine whether an entry in the directory should be deleted
    ///
    /// Default implementation always returns true, meaning all files and directories will be
    /// deleted. This method and `should_keep` determine whether an entry should be deleted.
    /// If this method returns true and `should_keep` returns false, the entry will be deleted.
    /// Otherwise, the entry will not be deleted.
    #[expect(
        unused_variables,
        reason = "This is default implementation, the variable may used by other implementations"
    )]
    fn should_delete(&self, entry: &DirEntry) -> bool {
        true
    }

    /// Determine whether an entry in the directory should be kept
    ///
    /// Default implementation always returns false, meaning no files and directories will be kept.
    /// This method and `should_delete` determine whether an entry should be deleted.
    /// If `should_delete` returns true and this method returns false, the entry will be deleted.
    /// Otherwise, the entry will not be deleted.
    #[expect(
        unused_variables,
        reason = "This is default implementation, the variable may used by other implementations"
    )]
    fn should_keep(&self, entry: &DirEntry) -> bool {
        false
    }
}

#[derive(clap::ValueEnum, Clone, Debug, PartialEq)]
pub enum CleanupTarget {
    /// Cache files for maa-cli
    CliCache,
    /// Cache files for MaaCore
    CoreCache,
    /// Debug files (including log and other debug files)
    Debug,
    /// Log files (both for MaaCore and maa-cli)
    Log,
}

use CleanupTarget::*;

impl PathProvider for CleanupTarget {
    fn target_dir<'a>(&'a self, dirs: &'a Dirs) -> Cow<'a, Path> {
        match *self {
            CliCache => dirs.cache().into(),
            CoreCache => join!(dirs.state(), "cache").into(),
            Debug | Log => dirs.log().into(),
        }
    }

    fn device_dir(&self) -> Option<&'static str> {
        match self {
            CliCache => None,
            CoreCache => Some("cache"),
            Debug | Log => Some("debug"),
        }
    }

    fn should_delete(&self, entry: &DirEntry) -> bool {
        match self {
            Log => match entry.file_type() {
                Ok(file_type) if file_type.is_file() => entry
                    .file_name()
                    .to_str()
                    .is_some_and(|x| matches!(x, "asst.log" | "asst.bak.log")),
                Ok(file_type) if file_type.is_dir() => {
                    entry.file_name().to_str().is_some_and(|x| {
                        x.starts_with("20") && x.len() == 4 && x.chars().all(|c| c.is_numeric())
                    })
                }
                _ => false,
            },
            _ => true,
        }
    }

    fn should_keep(&self, entry: &DirEntry) -> bool {
        match self {
            #[cfg(feature = "core_installer")]
            CliCache => {
                use crate::installer::maa_core::this_asset_name;

                // Cache the name of the core package to avoid repeated calls
                static CORE_CACHE_NAME: LazyLock<Option<String>> =
                    LazyLock::new(|| crate::state::CORE_VERSION.as_ref().map(this_asset_name));

                CORE_CACHE_NAME.as_deref().is_some_and(|name| {
                    entry.file_type().is_ok_and(|x| x.is_file())
                        && entry.file_name().to_str().is_some_and(|x| x == name)
                })
            }
            _ => false,
        }
    }
}

/// Deletes the files and directories of the targets after a confirmation.
pub fn cleanup<T>(cx: &AppContext, targets: &[T]) -> Result<()>
where
    T: PathProvider,
{
    remove(collect(targets, cx.dirs()), &mut cx.resolver())
}

/// Collect entries in the target directories that should be deleted
fn collect<T>(targets: &[T], dirs: &Dirs) -> Vec<PathBuf>
where
    T: PathProvider,
{
    let mut paths = Vec::new();
    for target in targets {
        let mut target_dirs = vec![target.target_dir(dirs).into_owned()];
        if let Some(name) = target.device_dir() {
            let devices = entries(&dirs.state().join("devices"));
            target_dirs.extend(devices.map(|device| device.path().join(name)));
        }
        for dir in target_dirs {
            let entries = entries(&dir)
                .filter(|entry| target.should_delete(entry) && !target.should_keep(entry));
            paths.extend(entries.map(|entry| entry.path()));
        }
    }
    paths
}

/// List the entries of a directory, or nothing if it cannot be read
fn entries(dir: &Path) -> impl Iterator<Item = DirEntry> + use<> {
    read_dir(dir).into_iter().flatten().flatten()
}

/// List the paths, ask for confirmation and delete them
fn remove(target_paths: Vec<PathBuf>, resolver: &mut Resolver<'_>) -> Result<()> {
    if target_paths.is_empty() {
        println!("No files or directories to clean up.");
        return Ok(());
    }

    for (i, p) in target_paths.iter().enumerate() {
        println!("{}. {}", i + 1, p.display());
    }

    if !Confirm::new()
        .with_description("clear files or folders mentioned above")
        .with_default(true)
        .resolve(resolver)?
    {
        println!("Canceled.");
        return Ok(());
    }

    let mut has_err = false;

    for path in target_paths {
        print!("Deleting {}", path.display());
        if let Err(e) = del_item(&path) {
            println!(", \x1B[31mfailed\x1B[0m: {e}");
            has_err = true;
        } else {
            println!(", \x1B[32msuccess\x1B[0m.");
        }
    }

    if has_err {
        bail!(
            "Some errors occurred during cleanup, at least one file or directory failed to be deleted."
        );
    }

    Ok(())
}

/// Delete a file or directory
fn del_item(path: &Path) -> Result<(), std::io::Error> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }

    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{
        collections::BTreeSet,
        env::{temp_dir, var_os},
    };

    use super::*;
    use crate::dirs::Ensure;

    mod cleanup_target {
        use super::*;

        #[test]
        fn target_dir() {
            let cx = AppContext::for_test_at(Path::new("test"));
            let dirs = cx.dirs();
            assert_eq!(CliCache.target_dir(dirs), dirs.cache());
            assert_eq!(CoreCache.target_dir(dirs), join!(dirs.state(), "cache"));
            assert_eq!(Debug.target_dir(dirs), dirs.log());
            assert_eq!(Log.target_dir(dirs), dirs.log());
        }

        fn create_target_entry(dir: &Path, name: &str) -> Result<DirEntry> {
            let path = dir.join(name);
            if name.ends_with('/') {
                std::fs::create_dir(&path)?;
            } else {
                std::fs::File::create(&path)?;
            };

            for entry in dir.read_dir()? {
                let entry = entry?;
                if entry.path() == path {
                    return Ok(entry);
                }
            }

            bail!("Entry not found");
        }

        #[test]
        fn should_delete() {
            let test_root = join!(temp_dir(), "maa-cli-test-should-delete");

            test_root.ensure().unwrap();

            macro_rules! assert_should_delete {
                ($target:expr, $name:expr, $expected:expr) => {
                    let entry = create_target_entry(&test_root, $name).unwrap();
                    assert_eq!($target.should_delete(&entry), $expected);
                    del_item(&entry.path()).unwrap();
                };
            }

            // Create a directory with some files and subdirectories
            std::fs::create_dir_all(&test_root).unwrap();

            assert_should_delete!(Log, "asst.log", true);
            assert_should_delete!(Log, "asst.bak.log", true);

            assert_should_delete!(Log, "2024", false);
            assert_should_delete!(Log, "2024/", true);
            assert_should_delete!(Log, "20A4", false);
            assert_should_delete!(Log, "2024-01-01", false);

            assert_should_delete!(CliCache, "avatars/", true);
            assert_should_delete!(CliCache, "drops/", true);

            assert_should_delete!(CliCache, "copilot", true);
            assert_should_delete!(CliCache, "copilot/", true);
            assert_should_delete!(
                CliCache,
                "MAA-v5.6.0-beta.2-macos-runtime-universal.zip",
                true
            );

            std::fs::remove_dir(&test_root).unwrap();
        }

        #[test]
        #[ignore = "Need installed MaaCore"]
        fn should_keep() {
            let test_root = join!(temp_dir(), "maa-cli-test-should-keep");

            test_root.ensure().unwrap();

            // Create a directory with some files and subdirectories
            std::fs::create_dir_all(&test_root).unwrap();

            macro_rules! assert_should_keep {
                ($target:expr, $name:expr, $expected:expr) => {
                    let entry = create_target_entry(&test_root, $name).unwrap();
                    assert_eq!($target.should_keep(&entry), $expected);
                    del_item(&entry.path()).unwrap();
                };
            }

            assert_should_keep!(CoreCache, "avatars/", false);

            assert_should_keep!(CliCache, "test", false);
            assert_should_keep!(CliCache, "copilot/", false);

            #[cfg(feature = "core_installer")]
            {
                use semver::Version;

                use crate::installer::maa_core::this_asset_name;

                // No real MaaCore release has this version, so it is never the installed one
                let stale = this_asset_name(&Version::new(0, 0, 1));
                assert_should_keep!(CliCache, &stale, false);
            }

            #[cfg(feature = "core_installer")]
            if var_os("SKIP_CORE_TEST").is_none() {
                let version = crate::state::CORE_VERSION.as_ref().unwrap();
                let name = crate::installer::maa_core::this_asset_name(version);
                assert_should_keep!(CliCache, &name, true);
            }

            std::fs::remove_dir(&test_root).unwrap();
        }
    }

    #[test]
    fn remove_preserves_files_on_eof() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("cache");
        std::fs::write(&path, "data")?;
        let ask = |mut input: &[u8]| {
            remove(
                vec![path.clone()],
                &mut Resolver::io(&mut input, &mut Vec::new()),
            )
        };
        ask(b"n\n")?;
        assert!(path.exists());
        let error = ask(b"").expect_err("end of input cannot confirm deletion");
        assert!(matches!(
            error.downcast_ref::<maa_question::Error>(),
            Some(maa_question::Error::Io(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof
        ));
        assert_eq!(std::fs::read(&path)?, b"data");
        ask(b"\n")?;
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn test_cleanup() {
        let cx = AppContext::for_test_at(Path::new("test"));
        struct All;

        use maa_str_ext::ToUtf8String;

        impl PathProvider for All {
            fn target_dir<'a>(&'a self, _dirs: &'a Dirs) -> Cow<'a, Path> {
                join!(temp_dir(), "maa-cli-test-cleanup").into()
            }
        }

        struct BlackList(Vec<&'static str>);

        impl PathProvider for BlackList {
            fn target_dir<'a>(&'a self, _dirs: &'a Dirs) -> Cow<'a, Path> {
                join!(temp_dir(), "maa-cli-test-cleanup").into()
            }

            fn should_delete(&self, entry: &DirEntry) -> bool {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|x| self.0.contains(&x))
            }
        }

        struct WhiteList(Vec<&'static str>);

        impl PathProvider for WhiteList {
            fn target_dir<'a>(&'a self, _dirs: &'a Dirs) -> Cow<'a, Path> {
                join!(temp_dir(), "maa-cli-test-cleanup").into()
            }

            fn should_keep(&self, entry: &DirEntry) -> bool {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|x| self.0.contains(&x))
            }
        }

        let test_root = join!(temp_dir(), "maa-cli-test-cleanup");

        test_root.ensure().unwrap();

        let create_test_files = || {
            let test_files = ["test1", "test2", "test3"];
            for file in &test_files {
                std::fs::File::create(join!(&test_root, file)).unwrap();
            }
        };

        create_test_files();
        cleanup(&cx, &[All]).unwrap();
        assert!(test_root.read_dir().unwrap().next().is_none());

        create_test_files();
        cleanup(&cx, &[BlackList(vec!["test1", "test2"])]).unwrap();
        assert_eq!(
            test_root
                .read_dir()
                .unwrap()
                .map(|x| x.unwrap().file_name().to_utf8_string().unwrap())
                .collect::<Vec<_>>(),
            vec!["test3"]
        );
        cleanup(&cx, &[All]).unwrap();

        create_test_files();
        cleanup(&cx, &[WhiteList(vec!["test1", "test2"])]).unwrap();
        assert_eq!(
            test_root
                .read_dir()
                .unwrap()
                .map(|x| x.unwrap().file_name().to_utf8_string().unwrap())
                .collect::<BTreeSet<_>>(),
            ["test1", "test2"]
                .iter()
                .map(|x| x.to_string())
                .collect::<BTreeSet<_>>()
        );
        cleanup(&cx, &[All]).unwrap();

        std::fs::remove_dir(&test_root).unwrap();

        // A missing target directory leaves nothing to clean up
        struct Missing(PathBuf);

        impl PathProvider for Missing {
            fn target_dir<'a>(&'a self, _dirs: &'a Dirs) -> Cow<'a, Path> {
                self.0.as_path().into()
            }
        }

        let missing_root = tempfile::tempdir().unwrap();
        cleanup(&cx, &[Missing(join!(missing_root.path(), "missing"))]).unwrap();
    }

    #[test]
    fn test_del_item() {
        let test_root = join!(temp_dir(), "maa-cli-test-del-item");

        test_root.ensure().unwrap();

        let test_file = join!(&test_root, "test");
        std::fs::File::create(&test_file).unwrap();
        assert!(del_item(&test_file).is_ok());
        assert!(!test_file.exists());

        let test_dir = join!(&test_root, "test");
        std::fs::create_dir(&test_dir).unwrap();
        assert!(del_item(&test_dir).is_ok());
        assert!(!test_dir.exists());

        std::fs::remove_dir(&test_root).unwrap();
    }
}
