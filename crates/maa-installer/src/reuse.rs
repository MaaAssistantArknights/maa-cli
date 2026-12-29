//! Installation of a new version of files without writing the unchanged ones again.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Immutable directories to try in order when writing a new snapshot.
#[derive(Default)]
pub struct Sources(Vec<(PathBuf, PathBuf)>);

impl Sources {
    /// Considers files under `source` for the same relative paths under `dest`.
    pub fn add(&mut self, dest: impl Into<PathBuf>, source: impl Into<PathBuf>) {
        self.0.push((dest.into(), source.into()));
    }

    /// Writes a new file, cloning it on macOS or hard linking it elsewhere when possible.
    ///
    /// Neither snapshot may edit shared files in place. A requested Unix mode must
    /// already match on a hard link, since changing it would also change the source.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be created or its permissions cannot be set.
    pub fn write(&self, dest: &Path, data: &[u8], mode: Option<u32>) -> io::Result<()> {
        let shared = self.0.iter().any(|(root, source)| {
            let Ok(relative) = dest.strip_prefix(root) else {
                return false;
            };
            let path = source.join(relative);
            matches_file(&path, data, mode) && share(&path, dest).is_ok()
        });
        if !shared {
            File::create_new(dest)?.write_all(data)?;
        }
        // APFS clones have independent permissions. Hard links do not.
        #[cfg(unix)]
        if let Some(mode) = mode
            && (!shared || cfg!(target_os = "macos"))
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dest, fs::Permissions::from_mode(mode & 0o777))?;
        }
        Ok(())
    }
}

fn matches_file(
    path: &Path,
    data: &[u8],
    #[cfg_attr(not(unix), expect(unused_variables))] mode: Option<u32>,
) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    if !metadata.is_file() || metadata.len() != data.len() as u64 {
        return false;
    }
    #[cfg(unix)]
    if let Some(mode) = mode
        && !cfg!(target_os = "macos")
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o7777 != mode & 0o777 {
            return false;
        }
    }
    fs::read(path).is_ok_and(|content| content == data)
}

fn share(src: &Path, dest: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        // Unlike hard_link, fs::copy would overwrite an existing destination.
        if dest.symlink_metadata().is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        fs::copy(src, dest).map(|_| ())
    }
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
        let (previous, dest) = (
            tmp.path().join("previous/file"),
            tmp.path().join("dest/file"),
        );
        fs::create_dir(tmp.path().join("previous")).unwrap();
        fs::create_dir(tmp.path().join("dest")).unwrap();
        fs::write(&previous, "same").unwrap();
        let mut sources = Sources::default();
        sources.add(tmp.path().join("dest"), tmp.path().join("previous"));
        for (data, shared) in [("same", true), ("diff", false), ("longer", false)] {
            sources.write(&dest, data.as_bytes(), None).unwrap();
            assert_eq!(fs::read_to_string(&dest).unwrap(), data);

            // Clones are separate files, so only a hard link shows the change.
            fs::write(&previous, "edited").unwrap();
            let edited = fs::read_to_string(&dest).unwrap() == "edited";
            assert_eq!(edited, shared && cfg!(not(target_os = "macos")));
            fs::remove_file(&dest).unwrap();
            fs::write(&previous, "same").unwrap();
        }
        fs::remove_file(&previous).unwrap();
        sources.write(&dest, b"new", None).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"new");
    }

    #[test]
    fn existing_files_are_not_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        let mut sources = Sources::default();
        sources.write(&dest, b"first", None).unwrap();
        let previous = tmp.path().join("previous");
        fs::create_dir(&previous).unwrap();
        fs::write(previous.join("dest"), b"second").unwrap();
        sources.add(tmp.path(), previous);
        assert!(sources.write(&dest, b"second", None).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"first");
    }
}
