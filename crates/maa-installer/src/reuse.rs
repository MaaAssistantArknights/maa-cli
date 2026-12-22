//! Install a new version of files without writing the unchanged ones again.

use std::{
    fs::{self, File},
    io::{self, ErrorKind, Read, Seek, Write},
    path::{Path, PathBuf},
};

/// Where the previous version of the files to be installed is.
#[derive(Clone)]
pub struct Previous {
    installed: PathBuf,
    dest: PathBuf,
}

impl Previous {
    /// A file under `dest` replaces the file at the same path under `installed`.
    pub fn new(installed: impl Into<PathBuf>, dest: impl Into<PathBuf>) -> Self {
        Self {
            installed: installed.into(),
            dest: dest.into(),
        }
    }

    fn of(&self, dest: &Path) -> Option<PathBuf> {
        Some(self.installed.join(dest.strip_prefix(&self.dest).ok()?))
    }
}

/// Create `dest` with the content of `src` without writing it again.
///
/// This makes a clone on macOS and a hard link elsewhere, so `dest` must never be edited in place.
/// `opened` is the open `src`. The file system may not support it, then the caller has to copy.
pub fn share(src: &Path, opened: &File, dest: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use rustix::fs::{CWD, CloneFlags, fclonefileat};
        let _ = src;
        Ok(fclonefileat(opened, CWD, dest, CloneFlags::empty())?)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = opened;
        fs::hard_link(src, dest)
    }
}

/// Create the directory `dest` with the content of `src`, sharing its files if possible.
pub fn share_tree(src: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let (src, dest) = (entry.path(), dest.join(entry.file_name()));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            share_tree(&src, &dest)?;
            continue;
        }
        #[cfg(unix)]
        if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&src)?, &dest)?;
            continue;
        }
        if kind.is_symlink() || share(&src, &File::open(&src)?, &dest).is_err() {
            fs::copy(&src, &dest)?;
        }
    }
    Ok(())
}

/// Create `dest` from the `size` bytes of `content`, or share the previous version of the file if
/// it has the same content and permissions.
///
/// `content` is always read to the end, which is where archives report a wrong checksum.
pub(crate) fn write(
    content: &mut impl Read,
    size: u64,
    mode: Option<u32>,
    dest: &Path,
    previous: Option<&Previous>,
) -> io::Result<()> {
    if previous.is_some() && dest.symlink_metadata().is_ok() {
        // Never write through a file that is shared with the previous version.
        fs::remove_file(dest)?;
    }
    let mut candidate = previous
        .and_then(|previous| previous.of(dest))
        .and_then(|src| Some((unchanged_metadata(&src, size, mode)?, src)));

    let mut out = None;
    if let Some((old, src)) = &mut candidate {
        let mut equal = 0;
        let mut chunk = [0; 64 * 1024];
        let mut old_chunk = [0; 64 * 1024];
        loop {
            let len = match content.read(&mut chunk) {
                Ok(len) => len,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if len == 0 && equal == size {
                if share(src, old, dest).is_ok() {
                    return Ok(());
                }
            } else if len > 0
                && old.read_exact(&mut old_chunk[..len]).is_ok()
                && chunk[..len] == old_chunk[..len]
            {
                equal += len as u64;
                continue;
            }
            // Continue after the part that was compared.
            let mut file = File::create(dest)?;
            old.rewind()?;
            io::copy(&mut old.take(equal), &mut file)?;
            file.write_all(&chunk[..len])?;
            out = Some(file);
            break;
        }
    }

    let mut out = match out {
        Some(out) => out,
        None => File::create(dest)?,
    };
    io::copy(content, &mut out)?;
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(fs::Permissions::from_mode(mode & 0o777))?;
    }
    Ok(())
}

/// Open `src` if it may be the same as a file with this size and these permissions.
fn unchanged_metadata(src: &Path, size: u64, mode: Option<u32>) -> Option<File> {
    let metadata = fs::symlink_metadata(src).ok()?;
    #[cfg(unix)]
    let same_mode = {
        use std::os::unix::fs::PermissionsExt;
        mode.is_none_or(|mode| mode & 0o777 == metadata.permissions().mode() & 0o777)
    };
    #[cfg(not(unix))]
    let same_mode = {
        let _ = mode;
        !metadata.permissions().readonly()
    };
    (metadata.is_file() && metadata.len() == size && same_mode)
        .then(|| File::open(src).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LARGE: usize = 200 * 1024;

    fn install(old: Option<&[u8]>, new: &[u8]) -> io::Result<(Vec<u8>, Vec<u8>, bool)> {
        let tmp = tempfile::tempdir()?;
        let (installed, dest) = (tmp.path().join("old"), tmp.path().join("new"));
        fs::create_dir(&installed)?;
        fs::create_dir(&dest)?;
        if let Some(old) = old {
            write(
                &mut &old[..],
                old.len() as u64,
                Some(0o644),
                &installed.join("file"),
                None,
            )?;
        }
        write(
            &mut &new[..],
            new.len() as u64,
            Some(0o644),
            &dest.join("file"),
            Some(&Previous::new(&installed, &dest)),
        )?;
        let shared = old.is_some() && shares_storage(&installed.join("file"), &dest.join("file"))?;
        let old = old.map_or(Ok(vec![]), |_| fs::read(installed.join("file")))?;
        Ok((old, fs::read(dest.join("file"))?, shared))
    }

    #[cfg(target_os = "macos")]
    fn shares_storage(a: &Path, b: &Path) -> io::Result<bool> {
        // Clones are separate files. A rewritten file has a birth time of its own.
        Ok(fs::metadata(a)?.created()? == fs::metadata(b)?.created()?)
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn shares_storage(a: &Path, b: &Path) -> io::Result<bool> {
        use std::os::unix::fs::MetadataExt;
        Ok(fs::metadata(a)?.ino() == fs::metadata(b)?.ino())
    }

    #[cfg(windows)]
    fn shares_storage(a: &Path, b: &Path) -> io::Result<bool> {
        let before = fs::read(b)?;
        // Appending alone does not allow to truncate the file again.
        let mut file = File::options().write(true).open(a)?;
        file.seek(io::SeekFrom::End(0))?;
        file.write_all(b"!")?;
        let shared = fs::read(b)? != before;
        file.set_len(before.len() as u64)?;
        Ok(shared)
    }

    #[test]
    fn unchanged_files_are_shared() -> io::Result<()> {
        for content in [vec![], b"small".to_vec(), vec![7; LARGE]] {
            assert_eq!(
                install(Some(&content), &content)?,
                (content.clone(), content, true)
            );
        }
        Ok(())
    }

    #[test]
    fn changed_files_are_written_and_leave_the_previous_version_alone() -> io::Result<()> {
        let old = vec![7; LARGE];
        for position in [0, 64 * 1024 - 1, 64 * 1024, LARGE - 1] {
            let mut new = old.clone();
            new[position] = 8;
            assert_eq!(install(Some(&old), &new)?, (old.clone(), new, false));
        }
        for new in [vec![7; LARGE - 1], vec![7; LARGE + 1], vec![]] {
            assert_eq!(install(Some(&old), &new)?, (old.clone(), new, false));
        }
        assert_eq!(install(None, &old)?, (vec![], old, false));
        Ok(())
    }

    #[test]
    fn truncated_or_corrupt_content_is_never_replaced_by_the_previous_version() -> io::Result<()> {
        struct Broken<'a>(&'a [u8]);
        impl Read for Broken<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                match self.0.read(buf)? {
                    0 => Err(io::Error::other("Invalid checksum")),
                    len => Ok(len),
                }
            }
        }
        let tmp = tempfile::tempdir()?;
        let (installed, dest) = (tmp.path().join("old"), tmp.path().join("new"));
        fs::create_dir(&installed)?;
        fs::create_dir(&dest)?;
        fs::write(installed.join("file"), "content")?;
        let previous = Previous::new(&installed, &dest);
        let file = dest.join("file");
        assert!(write(&mut Broken(b"content"), 7, None, &file, Some(&previous)).is_err());
        assert!(!file.exists());

        write(&mut &b"cont"[..], 7, None, &file, Some(&previous))?;
        assert_eq!(fs::read(&file)?, b"cont");

        // The same destination twice in one archive.
        write(&mut &b"content"[..], 7, None, &file, Some(&previous))?;
        write(&mut &b"changed"[..], 7, None, &file, Some(&previous))?;
        assert_eq!(fs::read(&file)?, b"changed");
        assert_eq!(fs::read(installed.join("file"))?, b"content");
        Ok(())
    }

    #[test]
    fn directories_are_shared() -> io::Result<()> {
        let tmp = tempfile::tempdir()?;
        let (src, dest) = (tmp.path().join("old"), tmp.path().join("new"));
        fs::create_dir_all(src.join("nested/empty"))?;
        fs::write(src.join("nested/file"), "content")?;
        #[cfg(unix)]
        std::os::unix::fs::symlink("nested/file", src.join("link"))?;
        share_tree(&src, &dest)?;
        assert!(dest.join("nested/empty").is_dir());
        assert_eq!(fs::read(dest.join("nested/file"))?, b"content");
        assert!(shares_storage(
            &src.join("nested/file"),
            &dest.join("nested/file")
        )?);
        #[cfg(unix)]
        assert_eq!(fs::read_link(dest.join("link"))?, Path::new("nested/file"));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn files_with_other_permissions_are_written() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir()?;
        let (installed, dest) = (tmp.path().join("old"), tmp.path().join("new"));
        fs::create_dir(&installed)?;
        fs::create_dir(&dest)?;
        fs::write(installed.join("file"), "content")?;
        fs::set_permissions(installed.join("file"), fs::Permissions::from_mode(0o644))?;
        write(
            &mut &b"content"[..],
            7,
            Some(0o100755),
            &dest.join("file"),
            Some(&Previous::new(&installed, &dest)),
        )?;
        let mode = |dir: &Path| -> io::Result<u32> {
            Ok(fs::metadata(dir.join("file"))?.permissions().mode() & 0o777)
        };
        assert_eq!((mode(&installed)?, mode(&dest)?), (0o644, 0o755));
        Ok(())
    }
}
