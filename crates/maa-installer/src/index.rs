//! Files in published snapshots are immutable. Their Git blob IDs let
//! us share files across sources and paths without opening the old files.

use std::{
    collections::HashMap,
    fs, io,
    path::{Component, Path, PathBuf},
};

use gix_hash::ObjectId;
use gix_object::bstr::ByteSlice;

use crate::reuse;

pub const LIBRARY: &str = "lib";
pub const RESOURCE: &str = "resource";

const INDEX: &str = "files.index";

/// Keeps executable libraries separate from resources even when their content is identical.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileId {
    Resource(ObjectId),
    Library(ObjectId),
}

impl FileId {
    fn from_path(path: &Path, oid: ObjectId) -> Option<Self> {
        if path.starts_with(RESOURCE) {
            Some(Self::Resource(oid))
        } else if path.starts_with(LIBRARY) {
            Some(Self::Library(oid))
        } else {
            None
        }
    }
}

pub type Index = HashMap<FileId, PathBuf>;

/// Accepts only UTF-8 paths within a snapshot, from either a Git tree or a saved index.
pub fn relative_path(name: &[u8]) -> Option<&Path> {
    let path = Path::new(std::str::from_utf8(name).ok()?);
    path.components()
        .all(|part| matches!(part, Component::Normal(_)))
        .then_some(path)
}

/// Reads the raw SHA-1 blob IDs and NUL-terminated UTF-8 paths in a snapshot.
/// A missing or malformed index disables reuse from this snapshot.
pub fn read_index(root: &Path) -> Option<Index> {
    let bytes = fs::read(root.join(INDEX)).ok()?;
    let mut rest = bytes.as_slice();
    let mut index = Index::new();
    while !rest.is_empty() {
        let (oid, tail) = rest.split_first_chunk::<20>()?;
        let end = tail.find_byte(0)?;
        let path = relative_path(&tail[..end])?;
        index.insert(FileId::from_path(path, (*oid).into())?, root.join(path));
        rest = &tail[end + 1..];
    }
    Some(index)
}

/// Immutable snapshots to try in order. Only the previous core may supply libraries.
#[derive(Default)]
pub struct Sources {
    resource: Index,
    core: Index,
}

impl Sources {
    pub fn new(resource: Option<Index>, core: Option<&Path>) -> Self {
        Self {
            resource: resource.unwrap_or_default(),
            core: core.and_then(read_index).unwrap_or_default(),
        }
    }

    /// Writes a known blob, loading its contents only if no source could supply it.
    pub fn write_blob<T: AsRef<[u8]>>(
        &self,
        dest: &Path,
        id: FileId,
        mode: Option<u32>,
        load: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<()> {
        let resource = matches!(id, FileId::Resource(_)).then_some(&self.resource);
        for source in resource.into_iter().chain([&self.core]) {
            if let Some(path) = source.get(&id)
                && reuse::share(path, dest, mode)?
            {
                return Ok(());
            }
        }
        reuse::write(dest, load()?.as_ref(), mode)
    }
}

/// Records only the final ID for each path, even if an archive replaces a file.
pub struct ArchiveFiles<'a> {
    root: &'a Path,
    sources: Sources,
    files: HashMap<PathBuf, ObjectId>,
}

impl<'a> ArchiveFiles<'a> {
    pub fn new(root: &'a Path, sources: Sources) -> Self {
        Self {
            root,
            sources,
            files: HashMap::new(),
        }
    }

    pub fn write(&mut self, dest: &Path, data: &[u8], mode: Option<u32>) -> io::Result<()> {
        let oid = gix_object::compute_hash(gix_hash::Kind::Sha1, gix_object::Kind::Blob, data)
            .map_err(io::Error::other)?;
        let relative = dest.strip_prefix(self.root).map_err(io::Error::other)?;
        let id = FileId::from_path(relative, oid).ok_or(io::ErrorKind::InvalidInput)?;
        self.sources.write_blob(dest, id, mode, || Ok(data))?;
        self.files.insert(relative.to_owned(), oid);
        Ok(())
    }

    pub fn finish(self) -> io::Result<()> {
        let mut bytes = Vec::new();
        for (path, id) in self.files {
            let path = path.to_str().ok_or(io::ErrorKind::InvalidData)?;
            bytes.extend_from_slice(id.as_slice());
            bytes.extend_from_slice(path.as_bytes());
            bytes.push(0);
        }
        fs::write(self.root.join(INDEX), bytes)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    // git hash-object for "hello\n".
    const HELLO: &str = "ce013625030ba8dba906f756967f9e9ca394464a";

    #[test]
    fn git_reuses_archive_files_by_id_without_loading_the_blob() {
        let tmp = tempfile::tempdir().unwrap();
        let [previous, core, next] = ["previous", "core", "next"].map(|name| {
            let root = tmp.path().join(name);
            fs::create_dir_all(root.join(RESOURCE)).unwrap();
            root
        });
        for root in [&previous, &core] {
            let mut files = ArchiveFiles::new(root, Sources::default());
            files
                .write(&root.join("resource/old"), b"hello\n", None)
                .unwrap();
            files.finish().unwrap();
        }

        let files = Sources::new(read_index(&previous), Some(&core));
        for (name, source) in [("renamed", previous), ("fallback", core)] {
            let dest = next.join(RESOURCE).join(name);
            files
                .write_blob(
                    &dest,
                    FileId::Resource(HELLO.parse().unwrap()),
                    None,
                    || -> io::Result<Vec<u8>> { panic!("unexpected blob read") },
                )
                .unwrap();
            assert_eq!(fs::read(&dest).unwrap(), b"hello\n");
            let src = source.join("resource/old");
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                use std::os::unix::fs::MetadataExt;
                assert_eq!(
                    fs::metadata(&dest).unwrap().ino(),
                    fs::metadata(&src).unwrap().ino()
                );
            }
            fs::remove_file(src).unwrap();
        }
    }

    #[test]
    fn libraries_only_reuse_libraries_from_the_previous_core() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let library = root.join("lib/old");
        let resource = root.join("resource/old");
        fs::create_dir(root.join(LIBRARY)).unwrap();
        fs::create_dir(root.join(RESOURCE)).unwrap();
        let mut files = ArchiveFiles::new(root, Sources::default());
        for path in [&library, &resource] {
            files.write(path, b"hello\n", None).unwrap();
        }
        files.finish().unwrap();

        let oid = HELLO.parse::<ObjectId>().unwrap();
        let id = FileId::Library(oid);
        let index = read_index(root).unwrap();
        assert_eq!(index[&FileId::Resource(oid)], resource);
        assert_eq!(index[&id], library);

        // Even a library entry in the MaaResource index must never supply a library.
        let sources = Sources::new(Some(index), None);
        let mut loaded = false;
        sources
            .write_blob(&root.join("lib/new"), id, None, || {
                loaded = true;
                Ok(b"hello\n")
            })
            .unwrap();
        assert!(loaded);
    }

    #[test]
    fn unusable_indexes_fall_back_to_the_incoming_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let previous = root.join("previous");
        fs::create_dir_all(previous.join(RESOURCE)).unwrap();
        fs::create_dir(root.join(RESOURCE)).unwrap();
        fs::write(previous.join("outside"), b"wrong").unwrap();
        let oid = HELLO.parse::<ObjectId>().unwrap();
        for (name, index) in [
            ("missing", None),
            ("broken", Some(b"garbage".to_vec())),
            ("truncated", Some(oid.as_slice().to_vec())),
            (
                "unsafe",
                Some([oid.as_slice(), b"resource/../outside\0"].concat()),
            ),
        ] {
            if let Some(index) = index {
                fs::write(previous.join(INDEX), index).unwrap();
            }
            let dest = root.join(RESOURCE).join(name);
            let mut files = ArchiveFiles::new(root, Sources::new(read_index(&previous), None));
            files.write(&dest, b"hello\n", None).unwrap();
            assert_eq!(fs::read(dest).unwrap(), b"hello\n");
        }
    }
}
