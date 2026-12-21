//! Detect changes of the files a worker has loaded.

use std::{
    ffi::OsString,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::Path,
};

use crate::CoreSpec;

/// Identifies the installed library and resources by path, size and modification time.
///
/// Updates replace files in place, so the paths in [`CoreSpec`] stay the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fingerprint(u64);

impl Fingerprint {
    pub(crate) fn of(spec: &CoreSpec) -> io::Result<Self> {
        let mut hasher = DefaultHasher::new();
        // The library may be a bare name that is looked up by the system.
        hash_path(&spec.library, &mut hasher)?;
        for resource in &spec.resources {
            hash_path(&resource.join("resource"), &mut hasher)?;
        }
        Ok(Self(hasher.finish()))
    }
}

fn hash_path(path: &Path, hasher: &mut impl Hasher) -> io::Result<()> {
    // The target of a link can change without any visible change of its content.
    let path = match path.canonicalize() {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            path.hash(hasher);
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    path.hash(hasher);

    let metadata = fs::metadata(&path)?;
    if metadata.is_dir() {
        hash_dir(&path, hasher)
    } else {
        hash_metadata(&metadata, hasher)
    }
}

fn hash_dir(dir: &Path, hasher: &mut impl Hasher) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| (entry.file_name(), entry)))
        .collect::<io::Result<Vec<(OsString, fs::DirEntry)>>>()?;
    entries.sort_by(|(a, _), (b, _)| a.cmp(b));

    for (name, entry) in entries {
        name.hash(hasher);
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            hash_path(&entry.path(), hasher)?;
        } else if file_type.is_dir() {
            hash_dir(&entry.path(), hasher)?;
        } else {
            hash_metadata(&entry.metadata()?, hasher)?;
        }
    }
    Ok(())
}

fn hash_metadata(metadata: &fs::Metadata, hasher: &mut impl Hasher) -> io::Result<()> {
    metadata.len().hash(hasher);
    metadata.modified()?.hash(hasher);
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn changes_with_content() {
        let dir = tempfile::tempdir().unwrap();
        let spec = testing::spec(dir.path());
        let of = || Fingerprint::of(&spec).unwrap();

        let missing = of();
        fs::write(&spec.library, "1").unwrap();
        let library = of();
        assert_ne!(missing, library);

        let tasks = dir.path().join("resource/tasks");
        fs::create_dir_all(&tasks).unwrap();
        fs::write(tasks.join("tasks.json"), "{}").unwrap();
        let resource = of();
        assert_ne!(library, resource);
        assert_eq!(resource, of());

        fs::write(tasks.join("tasks.json"), "{ }").unwrap();
        assert_ne!(resource, of());
    }

    #[test]
    fn ignores_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let spec = testing::spec(dir.path());
        let before = Fingerprint::of(&spec).unwrap();
        fs::write(dir.path().join("asst.log"), "log").unwrap();
        assert_eq!(before, Fingerprint::of(&spec).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn follows_links() {
        let dir = tempfile::tempdir().unwrap();
        let spec = testing::spec(dir.path());
        let relink = |target: &str| {
            let target = dir.path().join(target);
            fs::write(&target, "same").unwrap();
            let _ = fs::remove_file(&spec.library);
            std::os::unix::fs::symlink(target, &spec.library).unwrap();
            Fingerprint::of(&spec).unwrap()
        };
        assert_ne!(relink("v1"), relink("v2"));
    }
}
