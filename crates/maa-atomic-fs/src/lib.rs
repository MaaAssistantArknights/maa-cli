#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Utilities for creating or atomically replacing individual files.
//!
//! Writes are staged in a temporary file beside the destination and synchronized
//! before the complete file is published. A failure during staging leaves the
//! destination unchanged.
//!
//! When replacing a symbolic link, the file it points to is replaced and the
//! link itself is kept, matching [`fs::write`]. [`create_new_with`] rejects links.
//!
//! On Unix, an existing destination keeps its permission bits, while a new
//! destination uses normal file creation permissions (`0o666` filtered by the
//! process umask). Other file metadata is not preserved.
//!
//! On Windows, the replaced file inherits its ACL from the parent directory and
//! loses other attributes of the old file. Replacing a read-only file fails, as
//! does replacing a file that another process holds open without
//! `FILE_SHARE_DELETE`.
//!
//! These operations do not provide multi-file or directory transactions, file
//! locking, or parent-directory synchronization for power-loss durability.

use std::{
    borrow::Cow,
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

use tempfile::NamedTempFile;

/// Atomically replaces `path` with `content`.
pub fn write(path: impl AsRef<Path>, content: impl AsRef<[u8]>) -> io::Result<()> {
    write_with(path, |file| file.write_all(content.as_ref()))
}

/// Atomically replaces `path` with all bytes read from `reader`.
pub fn write_from(path: impl AsRef<Path>, reader: &mut impl Read) -> io::Result<u64> {
    write_with(path, |file| io::copy(reader, file))
}

/// Atomically replaces `to` with the content of `from`.
///
/// Permissions follow the same rules as [`write()`], not those of `from`.
///
/// The content is copied with [`io::copy`], which uses `copy_file_range` on
/// Linux, so filesystems such as Btrfs and XFS may share extents instead of
/// duplicating data. Platform clone APIs such as `clonefile` on macOS are not
/// used, as this is meant for small files like configs.
pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<u64> {
    let mut source = File::open(from)?;
    write_from(to, &mut source)
}

/// Creates a file at `path` only if it does not exist when `fill` finishes staging.
///
/// Even if another writer creates the destination during `fill`, this fails
/// without overwriting it. Existing symbolic links are never replaced.
pub fn create_new_with<P, F, T, E>(path: P, fill: F) -> Result<T, E>
where
    P: AsRef<Path>,
    F: FnOnce(&mut File) -> Result<T, E>,
    E: From<io::Error>,
{
    write_with_inner(path.as_ref(), WriteMode::CreateNew, fill)
}

/// Atomically replaces `path` after `fill` populates a staging file.
///
/// `fill` may return any error type that can absorb [`io::Error`]. The
/// destination remains unchanged if filling, synchronizing, or replacing the
/// file fails.
pub fn write_with<P, F, T, E>(path: P, fill: F) -> Result<T, E>
where
    P: AsRef<Path>,
    F: FnOnce(&mut File) -> Result<T, E>,
    E: From<io::Error>,
{
    write_with_inner(path.as_ref(), WriteMode::Replace, fill)
}

enum WriteMode {
    Replace,
    CreateNew,
}

fn write_with_inner<T, E: From<io::Error>>(
    path: &Path,
    mode: WriteMode,
    fill: impl FnOnce(&mut File) -> Result<T, E>,
) -> Result<T, E> {
    let path = match mode {
        WriteMode::Replace => resolve_symlink(path)?,
        WriteMode::CreateNew => Cow::Borrowed(path),
    };

    let mut temp = create_temp(&path)?;
    #[cfg(unix)]
    if let WriteMode::Replace = mode {
        match fs::metadata(&path) {
            Ok(metadata) => temp.as_file().set_permissions(metadata.permissions())?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let result = fill(temp.as_file_mut())?;
    temp.as_file().sync_all()?;

    let temp = temp.into_temp_path();
    if let WriteMode::CreateNew = mode {
        temp.persist_noclobber(&path).map_err(|error| error.error)?;
        return Ok(result);
    }
    // Unlike `persist`, `fs::rename` can replace a file that is open on Windows.
    let temp = temp.keep().map_err(|error| error.error)?;
    if let Err(error) = fs::rename(&temp, &path) {
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    Ok(result)
}

/// Returns the file a symbolic link points to, so that the link is kept.
///
/// A dangling link is returned unchanged and is replaced by a regular file.
/// Regular paths are returned as is; only links go through
/// [`fs::canonicalize`], which yields a `\\?\` path on Windows.
fn resolve_symlink(path: &Path) -> io::Result<Cow<'_, Path>> {
    if !path.is_symlink() {
        return Ok(Cow::Borrowed(path));
    }
    match fs::canonicalize(path) {
        Ok(target) => Ok(Cow::Owned(target)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Cow::Borrowed(path)),
        Err(error) => Err(error),
    }
}

fn create_temp(path: &Path) -> io::Result<NamedTempFile> {
    let parent = parent_dir(path)?;

    // tempfile creates files with mode 0o600 on Unix, which would make the
    // replaced file private. Use regular creation permissions instead.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        // The creation mode is filtered by the umask, like a regular new file.
        tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o666))
            .tempfile_in(parent)
    }

    // Elsewhere the default already matches a regular new file: on Windows the
    // ACL is inherited from the parent directory, and the read-only flag is the
    // only portable permission, which tempfile refuses to set.
    #[cfg(not(unix))]
    NamedTempFile::new_in(parent)
}

fn parent_dir(path: &Path) -> io::Result<&Path> {
    match path.parent() {
        None => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Path {} has no parent directory", path.display()),
        )),
        Some(parent) if parent.as_os_str().is_empty() => Ok(Path::new(".")),
        Some(parent) => Ok(parent),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    #[cfg(unix)]
    fn mode(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;

        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn create_new_preserves_a_file_created_during_staging() -> io::Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("config.json");
        let result = create_new_with(&path, |file| {
            file.write_all(b"new")?;
            fs::write(&path, "other writer")
        });
        assert!(matches!(result, Err(e) if e.kind() == io::ErrorKind::AlreadyExists));
        assert_eq!(fs::read_to_string(&path)?, "other writer");
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn create_new_preserves_symlinks_without_following_them() -> io::Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("config.json");
        let target = dir.path().join("missing.json");
        std::os::unix::fs::symlink(&target, &path)?;
        assert!(create_new_with(&path, |file| file.write_all(b"new")).is_err());
        assert_eq!(fs::read_link(&path)?, target);
        assert!(!target.exists());

        // Close the loop so following the link would fail before publication.
        std::os::unix::fs::symlink(&path, &target)?;
        let result = create_new_with(&path, |file| file.write_all(b"new"));
        assert!(matches!(result, Err(e) if e.kind() == io::ErrorKind::AlreadyExists));
        assert_eq!(fs::read_link(path)?, target);
        Ok(())
    }

    mod write_with {
        use super::*;

        #[test]
        fn returns_fill_result() {
            let temp_dir = tempdir().unwrap();
            let path = temp_dir.path().join("config.json");
            fs::write(&path, "old").unwrap();

            let result = write_with::<_, _, _, io::Error>(&path, |file| {
                file.write_all(b"new")?;
                Ok(42)
            })
            .unwrap();

            assert_eq!(result, 42);
            assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        }

        #[test]
        fn failed_fill_leaves_original_intact() {
            let temp_dir = tempdir().unwrap();
            let path = temp_dir.path().join("config.json");
            fs::write(&path, "original").unwrap();

            let result = write_with::<_, _, (), io::Error>(&path, |_file| {
                Err(io::Error::other("simulated failure"))
            });

            assert!(result.is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "original");
        }

        #[test]
        fn failed_replacement_removes_staging_file() {
            let temp_dir = tempdir().unwrap();
            let path = temp_dir.path().join("config.json");
            fs::create_dir(&path).unwrap();
            fs::write(path.join("file"), "original").unwrap();

            assert!(write(&path, "new").is_err());

            assert_eq!(fs::read_dir(&temp_dir).unwrap().count(), 1);
            assert_eq!(fs::read_to_string(path.join("file")).unwrap(), "original");
        }

        #[test]
        fn replaces_open_file() {
            let temp_dir = tempdir().unwrap();
            let path = temp_dir.path().join("config.json");
            fs::write(&path, "old").unwrap();
            let reader = File::open(&path).unwrap();

            write(&path, "new").unwrap();

            assert_eq!(fs::read_to_string(&path).unwrap(), "new");
            assert_eq!(io::read_to_string(reader).unwrap(), "old");
        }

        #[test]
        fn rejects_root_path() {
            let error = write("/", "new").unwrap_err();

            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }

        #[test]
        fn bare_filename_uses_current_directory() {
            assert_eq!(
                parent_dir(Path::new("output.json")).unwrap(),
                Path::new(".")
            );
        }

        #[cfg(unix)]
        mod permissions {
            use std::os::unix::fs::PermissionsExt;

            use super::*;

            #[test]
            fn existing_file_keeps_its_mode() {
                let temp_dir = tempdir().unwrap();
                let path = temp_dir.path().join("config.json");
                fs::write(&path, "old").unwrap();
                fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

                write(&path, "new").unwrap();

                assert_eq!(mode(&path), 0o640);
            }

            #[test]
            fn new_file_uses_regular_creation_mode() {
                let temp_dir = tempdir().unwrap();
                let regular = temp_dir.path().join("regular.json");
                let atomic = temp_dir.path().join("atomic.json");
                File::create(&regular).unwrap();

                write(&atomic, "new").unwrap();

                assert_eq!(mode(&atomic), mode(&regular));
            }
        }

        #[cfg(unix)]
        mod symlink {
            use std::os::unix::fs::symlink;

            use super::*;

            #[test]
            fn replaces_target_and_keeps_link() {
                let temp_dir = tempdir().unwrap();
                let target_dir = temp_dir.path().join("store");
                fs::create_dir(&target_dir).unwrap();
                let target = target_dir.join("config.json");
                let link = temp_dir.path().join("config.json");
                fs::write(&target, "old").unwrap();
                symlink(&target, &link).unwrap();

                write(&link, "new").unwrap();

                assert!(
                    fs::symlink_metadata(&link)
                        .unwrap()
                        .file_type()
                        .is_symlink()
                );
                assert_eq!(fs::read_to_string(&target).unwrap(), "new");
            }

            #[test]
            fn dangling_link_is_replaced_by_file() {
                let temp_dir = tempdir().unwrap();
                let link = temp_dir.path().join("config.json");
                symlink(temp_dir.path().join("missing.json"), &link).unwrap();

                write(&link, "new").unwrap();

                assert!(fs::symlink_metadata(&link).unwrap().file_type().is_file());
                assert_eq!(fs::read_to_string(&link).unwrap(), "new");
            }
        }
    }

    mod write {
        use super::*;

        #[test]
        fn replaces_existing_content() {
            let temp_dir = tempdir().unwrap();
            let path = temp_dir.path().join("config.json");
            fs::write(&path, "old").unwrap();

            write(&path, "new").unwrap();

            assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        }
    }

    mod write_from {
        use std::io::Cursor;

        use super::*;

        #[test]
        fn replaces_existing_content() {
            let temp_dir = tempdir().unwrap();
            let path = temp_dir.path().join("config.json");
            fs::write(&path, "old").unwrap();
            let mut reader = Cursor::new(br#"{"foo":"bar"}"#);

            let written = write_from(&path, &mut reader).unwrap();

            assert_eq!(written, 13);
            assert_eq!(fs::read(&path).unwrap(), br#"{"foo":"bar"}"#);
        }
    }

    mod copy {
        use super::*;

        #[test]
        fn replaces_existing_content() {
            let temp_dir = tempdir().unwrap();
            let source = temp_dir.path().join("source.json");
            let target = temp_dir.path().join("target.json");
            fs::write(&source, "new").unwrap();
            fs::write(&target, "old").unwrap();

            copy(&source, &target).unwrap();

            assert_eq!(fs::read_to_string(&target).unwrap(), "new");
        }

        #[cfg(unix)]
        #[test]
        fn keeps_destination_mode() {
            use std::os::unix::fs::PermissionsExt;

            let temp_dir = tempdir().unwrap();
            let source = temp_dir.path().join("source.json");
            let target = temp_dir.path().join("target.json");
            fs::write(&source, "new").unwrap();
            fs::set_permissions(&source, fs::Permissions::from_mode(0o644)).unwrap();
            fs::write(&target, "old").unwrap();
            fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();

            copy(&source, &target).unwrap();

            assert_eq!(fs::read_to_string(&target).unwrap(), "new");
            assert_eq!(mode(&target), 0o600);
        }
    }
}
