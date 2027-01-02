use std::{
    fs::{self, DirEntry, read_dir},
    io,
    path::{Path, PathBuf},
};

use anyhow::{Result, bail};
use log::warn;
use maa_executor::DeviceLock;
use maa_question::{Confirm, Resolver};

use crate::{context::AppContext, dirs::Dirs, installer::resource};

pub trait PathProvider {
    /// Returns the paths to remove after confirmation.
    fn paths(&self, dirs: &Dirs) -> Vec<PathBuf>;

    fn paths_in(&self, dir: &Path) -> Vec<PathBuf> {
        entries(dir)
            .filter(|entry| self.should_delete(entry))
            .map(|entry| entry.path())
            .collect()
    }

    /// Name of a directory to be cleaned up as well in the state directory of every device
    fn device_dir(&self) -> Option<&'static str> {
        None
    }

    /// Selects all entries for deletion by default.
    #[expect(
        unused_variables,
        reason = "Keep the name `entry` for IDE-generated trait implementations"
    )]
    fn should_delete(&self, entry: &DirEntry) -> bool {
        true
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
    /// MaaCore and resources installed by maa-cli 0.7 that are no longer used
    OldInstall,
}

use CleanupTarget::*;

impl PathProvider for CleanupTarget {
    fn paths(&self, dirs: &Dirs) -> Vec<PathBuf> {
        match *self {
            CliCache => self.paths_in(dirs.cache()),
            CoreCache => self.paths_in(&dirs.state().join("cache")),
            Debug | Log => self.paths_in(dirs.log()),
            OldInstall => old_install_paths(dirs),
        }
    }

    fn device_dir(&self) -> Option<&'static str> {
        match self {
            CliCache | OldInstall => None,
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
}

/// Files left by maa-cli 0.7, excluding user configuration and directories still in use.
pub(crate) fn old_install_paths(dirs: &Dirs) -> Vec<PathBuf> {
    // An override or a symbolic link may still point into an old directory.
    let in_use: Vec<_> = [
        dirs.data(),
        dirs.config(),
        dirs.cache(),
        dirs.state(),
        &dirs.config().join("resource"),
        dirs.hot_update_resource(),
    ]
    .into_iter()
    .filter_map(|dir| dir.canonicalize().ok())
    .collect();
    let unused = |path: &Path| {
        path.canonicalize()
            .is_ok_and(|root| !in_use.iter().any(|dir| dir.starts_with(&root)))
    };
    let mut paths: Vec<_> = ["lib", "resource", "MaaResource", "MirrorChyan"]
        .map(|name| dirs.data().join(name))
        .into_iter()
        .filter(|dir| dir.is_dir() && unused(dir))
        .collect();
    for root in dirs.old_data.iter().chain(&dirs.old_cache) {
        if unused(root) {
            paths.extend(
                entries(root)
                    .filter(|entry| entry.file_name() != "config")
                    .map(|entry| entry.path()),
            );
        }
    }
    paths
}

/// Deletes the files and directories of the targets after a confirmation.
///
/// The files of devices that are in use are kept.
pub fn cleanup<T>(cx: &AppContext, targets: &[T]) -> Result<()>
where
    T: PathProvider,
{
    let devices = if targets.iter().any(|target| target.device_dir().is_some()) {
        lock_devices(cx.dirs())
    } else {
        Vec::new()
    };
    remove(
        collect(targets, cx.dirs(), &devices),
        cx.dirs(),
        &mut cx.resolver(),
    )
}

/// Lock all devices that are not in use, so that none of them is used before the end of the cleanup
fn lock_devices(dirs: &Dirs) -> Vec<(PathBuf, DeviceLock)> {
    entries(&dirs.state().join("devices"))
        .map(|entry| entry.path())
        .filter(|dir| dir.is_dir())
        .filter_map(|dir| match DeviceLock::new(&dir) {
            Ok(lock) => Some((dir, lock)),
            Err(error) => {
                warn!("Skipping {}: {error}", dir.display());
                None
            }
        })
        .collect()
}

/// Collect entries in the target directories that should be deleted
fn collect<T>(targets: &[T], dirs: &Dirs, devices: &[(PathBuf, DeviceLock)]) -> Vec<PathBuf>
where
    T: PathProvider,
{
    let mut paths = Vec::new();
    for target in targets {
        paths.extend(target.paths(dirs));
        if let Some(name) = target.device_dir() {
            for (dir, _) in devices {
                paths.extend(target.paths_in(&dir.join(name)));
            }
        }
    }
    paths
}

/// List the entries of a directory, or nothing if it cannot be read
fn entries(dir: &Path) -> impl Iterator<Item = DirEntry> + use<> {
    read_dir(dir).into_iter().flatten().flatten()
}

/// List the cleanup actions and run them after confirmation.
fn remove(mut target_paths: Vec<PathBuf>, dirs: &Dirs, resolver: &mut Resolver<'_>) -> Result<()> {
    let cache = dirs.cache().join(resource::GIT_CACHE);
    if target_paths.is_empty() {
        println!("No files or directories to clean up.");
        return Ok(());
    }

    let gc = target_paths.contains(&cache);
    if gc {
        target_paths.retain(|p| p != &cache);
        println!(
            "Keep {} and run git gc --auto if Git is installed.",
            cache.display()
        );
    }
    for (i, p) in target_paths.iter().enumerate() {
        println!("{}. {}", i + 1, p.display());
    }

    if !Confirm::new()
        .with_description("proceed with cleanup")
        .with_default(true)
        .resolve(resolver)?
    {
        println!("Canceled.");
        return Ok(());
    }

    if gc && let Err(error) = resource::gc(&cache) {
        warn!("Failed to maintain {}: {error}", cache.display());
    }

    let mut has_err = false;

    for path in target_paths {
        let result = if path.parent() == Some(dirs.cache()) {
            remove_cache_entry(&path)
        } else {
            del_item(&path)
        };
        match result {
            Ok(()) => println!("Deleting {}, \x1B[32msuccess\x1B[0m.", path.display()),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                println!("Skipping {} (in use).", path.display());
            }
            Err(e) => {
                println!("Deleting {}, \x1B[31mfailed\x1B[0m: {e}", path.display());
                has_err = true;
            }
        }
    }

    if has_err {
        bail!(
            "Some errors occurred during cleanup, at least one file or directory failed to be deleted."
        );
    }

    Ok(())
}

fn remove_cache_entry(path: &Path) -> io::Result<()> {
    let meta = match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    if !meta.is_dir() {
        return maa_installer::download::remove_cached_file(path);
    }
    // Hot update files have independent locks inside the resource directory.
    for entry in path.read_dir()? {
        match remove_cache_entry(&entry?.path()) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
            result => result?,
        }
    }
    match fs::remove_dir(path) {
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {
            Err(io::ErrorKind::WouldBlock.into())
        }
        result => result,
    }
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
    use std::env::temp_dir;

    use super::*;
    use crate::dirs::Ensure;

    mod cleanup_target {
        use super::*;

        #[test]
        fn target_paths() {
            let tmp = tempfile::tempdir().unwrap();
            let cx = AppContext::for_test_at(tmp.path());
            let dirs = cx.dirs();
            for (target, dir) in [
                (CliCache, dirs.cache()),
                (CoreCache, &dirs.state().join("cache")),
                (Debug, dirs.log()),
                (Log, dirs.log()),
            ] {
                dir.ensure().unwrap();
                let file = dir.join("asst.log");
                std::fs::write(&file, "").unwrap();
                assert_eq!(target.paths(dirs), [file]);
            }
            assert!(OldInstall.paths(dirs).is_empty());
        }

        #[test]
        fn old_install_keeps_config_and_active_directories() -> io::Result<()> {
            let tmp = tempfile::tempdir()?;
            let path = |name| tmp.path().join(name);
            let mut dirs =
                Dirs::from_roots(path("data"), path("data"), path("cache"), path("state"));
            dirs.old_data = Some(path("old"));
            dirs.old_cache = Some(path("old-cache"));
            for dir in [
                "data/lib",
                "data/resource",
                "old/config",
                "old/resources",
                "old-cache/git",
            ] {
                fs::create_dir_all(path(dir))?;
            }
            assert_eq!(
                OldInstall.paths(&dirs),
                ["data/lib", "old/resources", "old-cache/git"].map(path)
            );

            dirs.old_data = Some(path("data"));
            assert_eq!(OldInstall.paths(&dirs), [
                path("data/lib"),
                path("old-cache/git")
            ]);
            Ok(())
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
    }

    #[test]
    fn remove_preserves_files_on_eof() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("cache");
        std::fs::write(&path, "data")?;
        let ask = |mut input: &[u8]| {
            remove(
                vec![path.clone()],
                AppContext::for_test_at(dir.path()).dirs(),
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
            fn paths(&self, _dirs: &Dirs) -> Vec<PathBuf> {
                self.paths_in(&join!(temp_dir(), "maa-cli-test-cleanup"))
            }
        }

        struct BlackList(Vec<&'static str>);

        impl PathProvider for BlackList {
            fn paths(&self, _dirs: &Dirs) -> Vec<PathBuf> {
                self.paths_in(&join!(temp_dir(), "maa-cli-test-cleanup"))
            }

            fn should_delete(&self, entry: &DirEntry) -> bool {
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

        std::fs::remove_dir(&test_root).unwrap();

        // A missing target directory leaves nothing to clean up
        struct Missing(PathBuf);

        impl PathProvider for Missing {
            fn paths(&self, _dirs: &Dirs) -> Vec<PathBuf> {
                self.paths_in(&self.0)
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
