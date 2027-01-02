#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Operations on files shared between installations.

use std::{fs, io, path::Path};

pub mod atomic;

/// Shares an immutable file with a new path. The caller must own the destination directory.
/// Returns false if the source is unavailable. A successful hard link shares permissions too.
///
/// # Errors
///
/// Returns an error if the destination already exists or the copy cannot be completed.
pub fn reuse(src: &Path, dest: &Path) -> io::Result<bool> {
    if !src.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Ok(false);
    }
    #[cfg(target_os = "macos")]
    {
        // APFS can clone the file. copy would otherwise replace an existing entry.
        match dest.symlink_metadata() {
            Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            Err(_) => {}
        }
        fs::copy(src, dest)?;
    }
    #[cfg(not(target_os = "macos"))]
    if let Err(err) = fs::hard_link(src, dest) {
        if err.kind() == io::ErrorKind::AlreadyExists {
            return Err(err);
        }
        let Ok(mut source) = fs::File::open(src) else {
            return Ok(false);
        };
        let mut output = fs::File::create_new(dest)?;
        io::copy(&mut source, &mut output)?;
        output.set_permissions(source.metadata()?.permissions())?;
    }
    Ok(true)
}

/// Makes a newly installed, independently owned executable runnable on Unix.
///
/// # Errors
///
/// Returns an error if Unix permissions cannot be read or changed.
pub fn make_executable(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path)?.permissions().mode();
        fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o100))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn reuse_never_overwrites_a_destination() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        let dest = tmp.path().join("dest");
        assert!(!reuse(&source, &dest).unwrap());
        fs::write(&source, b"source").unwrap();
        fs::write(&dest, b"existing").unwrap();
        assert!(reuse(&source, &dest).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"existing");
        fs::remove_file(&dest).unwrap();
        assert!(reuse(&source, &dest).unwrap());
        fs::remove_file(&source).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"source");
    }
}
