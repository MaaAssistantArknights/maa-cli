//! Files in published snapshots are immutable. Their Git blob IDs let
//! us share files across sources and paths without opening the old files.

use std::{
    collections::HashMap,
    fs, io,
    path::{Component, Path, PathBuf},
};

use gix::{ObjectId, bstr::ByteSlice};
use maa_installer::reuse;

use super::core_files::{LIBRARY, RESOURCE};

const INDEX: &str = "files.index";

pub(super) type Index = HashMap<ObjectId, PathBuf>;

#[derive(Default)]
pub(super) struct FileIndex {
    pub(super) resources: Index,
    libraries: Index,
}

fn relative_path(name: &[u8]) -> Option<&Path> {
    let path = Path::new(std::str::from_utf8(name).ok()?);
    path.components()
        .all(|part| matches!(part, Component::Normal(_)))
        .then_some(path)
}

pub(super) fn tree_index(root: &Path, tree: &gix::Tree<'_>) -> Option<Index> {
    let dir = root.join(RESOURCE);
    let mut index = Index::new();
    for entry in tree.traverse().breadthfirst.files().ok()? {
        if entry.mode.is_blob() {
            index.insert(
                entry.oid,
                dir.join(relative_path(entry.filepath.as_bytes())?),
            );
        }
    }
    Some(index)
}

// Archive indexes contain a raw SHA-1 blob ID followed by a NUL-terminated UTF-8 path relative to
// the snapshot root.
pub(super) fn read_index(root: &Path) -> Option<FileIndex> {
    let bytes = fs::read(root.join(INDEX)).ok()?;
    let mut rest = bytes.as_slice();
    let mut index = FileIndex::default();
    while !rest.is_empty() {
        let (oid, tail) = rest.split_first_chunk::<20>()?;
        let end = tail.find_byte(0)?;
        let path = relative_path(&tail[..end])?;
        let files = if path.starts_with(LIBRARY) {
            &mut index.libraries
        } else if path.starts_with(RESOURCE) {
            &mut index.resources
        } else {
            return None;
        };
        files.insert(ObjectId::from(*oid), root.join(path));
        rest = &tail[end + 1..];
    }
    Some(index)
}

#[derive(Default)]
pub(super) struct Sources {
    pub(super) resources: [Index; 2],
    libraries: Index,
}

impl Sources {
    pub(super) fn new(resource: Option<Index>, core: Option<&Path>) -> Self {
        let core = core.and_then(read_index).unwrap_or_default();
        Self {
            resources: [resource.unwrap_or_default(), core.resources],
            libraries: core.libraries,
        }
    }

    fn for_path(&self, path: &Path) -> io::Result<&[Index]> {
        if path.starts_with(LIBRARY) {
            Ok(std::slice::from_ref(&self.libraries))
        } else if path.starts_with(RESOURCE) {
            Ok(&self.resources)
        } else {
            Err(io::ErrorKind::InvalidInput.into())
        }
    }
}

pub(super) fn write_blob<T: AsRef<[u8]>>(
    sources: &[Index],
    dest: &Path,
    oid: ObjectId,
    mode: Option<u32>,
    load: impl FnOnce() -> io::Result<T>,
) -> io::Result<()> {
    for source in sources {
        if let Some(path) = source.get(&oid)
            && reuse::share(path, dest, mode)?
        {
            return Ok(());
        }
    }
    reuse::write(dest, load()?.as_ref(), mode)
}

/// Records only the final ID for each path, even if an archive replaces a file.
pub(super) struct ArchiveFiles<'a> {
    root: &'a Path,
    sources: Sources,
    files: HashMap<PathBuf, ObjectId>,
}

impl<'a> ArchiveFiles<'a> {
    pub(super) fn new(root: &'a Path, sources: Sources) -> Self {
        Self {
            root,
            sources,
            files: HashMap::new(),
        }
    }

    pub(super) fn write(&mut self, dest: &Path, data: &[u8], mode: Option<u32>) -> io::Result<()> {
        let oid = gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::objs::Kind::Blob, data)
            .map_err(io::Error::other)?;
        let relative = dest.strip_prefix(self.root).map_err(io::Error::other)?;
        write_blob(self.sources.for_path(relative)?, dest, oid, mode, || {
            Ok(data)
        })?;
        self.files.insert(relative.to_owned(), oid);
        Ok(())
    }

    pub(super) fn finish(self) -> io::Result<()> {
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

        let files = Sources::new(read_index(&previous).map(|i| i.resources), Some(&core));
        for (name, source) in [("renamed", previous), ("fallback", core)] {
            let dest = next.join(RESOURCE).join(name);
            write_blob(
                &files.resources,
                &dest,
                HELLO.parse().unwrap(),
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
        let remote = Index::from([(oid, root.join("other/resource/file"))]);
        let sources = Sources::new(Some(remote), Some(root));
        let candidates = |path: &str| {
            sources
                .for_path(Path::new(path))
                .unwrap()
                .iter()
                .filter_map(|index| index.get(&oid))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(candidates("lib/new"), [library]);
        assert_eq!(candidates("resource/new"), [
            root.join("other/resource/file"),
            resource
        ]);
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
            let mut files = ArchiveFiles::new(
                root,
                Sources::new(read_index(&previous).map(|i| i.resources), None),
            );
            files.write(&dest, b"hello\n", None).unwrap();
            assert_eq!(fs::read(dest).unwrap(), b"hello\n");
        }
    }
}
