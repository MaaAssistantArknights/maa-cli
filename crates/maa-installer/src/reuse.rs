//! Writing immutable files in a new snapshot.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

/// Creates a file with the requested Unix permissions.
pub fn write(dest: &Path, data: &[u8], mode: Option<u32>) -> io::Result<()> {
    File::create_new(dest)?.write_all(data)?;
    set_mode(dest, mode)
}

/// Reuses an unindexed file only if it matches the new contents.
pub fn write_matching(
    source: &Path,
    dest: &Path,
    data: &[u8],
    mode: Option<u32>,
) -> io::Result<()> {
    if source
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == data.len() as u64)
        && fs::read(source).is_ok_and(|old| old == data)
        && share(source, dest, mode)?
    {
        return Ok(());
    }
    write(dest, data, mode)
}

/// Tries to share an immutable regular file known to have the required content.
/// Returns false if the caller should write the file instead.
pub fn share(source: &Path, dest: &Path, mode: Option<u32>) -> io::Result<bool> {
    let Ok(metadata) = source.symlink_metadata() else {
        return Ok(false);
    };
    if !metadata.is_file() {
        return Ok(false);
    }

    #[cfg(target_os = "macos")]
    {
        // APFS clones have independent permissions. Unlike hard_link, copy can overwrite.
        if dest.symlink_metadata().is_ok() || fs::copy(source, dest).is_err() {
            return Ok(false);
        }
        set_mode(dest, mode)?;
        Ok(true)
    }
    #[cfg(not(target_os = "macos"))]
    {
        // A chmod on a hard link would change the source as well.
        #[cfg(unix)]
        if let Some(mode) = mode {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o7777 != mode & 0o777 {
                return Ok(false);
            }
        }
        #[cfg(not(unix))]
        let _ = mode;
        Ok(fs::hard_link(source, dest).is_ok())
    }
}

#[cfg(unix)]
fn set_mode(dest: &Path, mode: Option<u32>) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(mode) = mode {
        fs::set_permissions(dest, fs::Permissions::from_mode(mode & 0o777))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn set_mode(_: &Path, _: Option<u32>) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn existing_destinations_are_not_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        let dest = tmp.path().join("dest");
        fs::write(&source, b"second").unwrap();
        fs::write(&dest, b"first").unwrap();
        assert!(!share(&source, &dest, None).unwrap());
        assert!(write(&dest, b"second", None).is_err());
        assert_eq!(fs::read(dest).unwrap(), b"first");
    }
}
