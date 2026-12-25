//! Installation of a new version of files without writing the unchanged ones again.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

/// Creates the file `dest` with the content `data`.
///
/// If the file `previous` has the same content, `dest` becomes a clone of it on macOS and a hard
/// link to it on other platforms, which takes no additional space. Neither of them must be edited
/// in place after that. Where the file system does not support this, the content is written.
///
/// # Errors
///
/// Fails if `dest` already exists or cannot be written.
pub fn write(dest: &Path, data: &[u8], previous: Option<&Path>) -> io::Result<()> {
    if let Some(previous) = previous
        && has_content(previous, data)
        && share(previous, dest).is_ok()
    {
        return Ok(());
    }
    File::create_new(dest)?.write_all(data)
}

/// Creates the directory `dest` with the content of the directory `src`.
///
/// The files are shared in the same way as by [`write`].
///
/// # Errors
///
/// Fails if `dest` already exists or if a file cannot be read or written.
pub fn copy_dir(src: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let (src, dest) = (entry.path(), dest.join(entry.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dest)?;
        } else if share(&src, &dest).is_err() {
            fs::copy(&src, &dest)?;
        }
    }
    Ok(())
}

fn has_content(path: &Path, data: &[u8]) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == data.len() as u64)
        && fs::read(path).is_ok_and(|content| content == data)
}

fn share(src: &Path, dest: &Path) -> io::Result<()> {
    // On macOS, `fs::copy` clones the file if the file system supports it.
    #[cfg(target_os = "macos")]
    return fs::copy(src, dest).map(|_| ());
    #[cfg(not(target_os = "macos"))]
    fs::hard_link(src, dest)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn only_unchanged_files_are_shared() {
        let tmp = tempfile::tempdir().unwrap();
        let (previous, dest) = (tmp.path().join("previous"), tmp.path().join("dest"));
        fs::write(&previous, "same").unwrap();
        for (data, shared) in [("same", true), ("diff", false), ("longer", false)] {
            write(&dest, data.as_bytes(), Some(&previous)).unwrap();
            assert_eq!(fs::read_to_string(&dest).unwrap(), data);

            // Clones are separate files, so only a hard link shows the change.
            fs::write(&previous, "edited").unwrap();
            let edited = fs::read_to_string(&dest).unwrap() == "edited";
            assert_eq!(edited, shared && cfg!(not(target_os = "macos")));
            fs::remove_file(&dest).unwrap();
            fs::write(&previous, "same").unwrap();
        }
        write(&dest, b"new", Some(&tmp.path().join("missing"))).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"new");
    }

    #[test]
    fn existing_files_are_not_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        write(&dest, b"first", None).unwrap();
        assert!(write(&dest, b"second", None).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"first");
    }
    #[test]
    fn directories_are_copied() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, dest) = (tmp.path().join("src"), tmp.path().join("dest"));
        fs::create_dir_all(src.join("nested")).unwrap();
        fs::write(src.join("file"), "a").unwrap();
        fs::write(src.join("nested/file"), "b").unwrap();
        copy_dir(&src, &dest).unwrap();
        assert_eq!(fs::read(dest.join("file")).unwrap(), b"a");
        assert_eq!(fs::read(dest.join("nested/file")).unwrap(), b"b");
        assert!(copy_dir(&src, &dest).is_err());
    }
}
