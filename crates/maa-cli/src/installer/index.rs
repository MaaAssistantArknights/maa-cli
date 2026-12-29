//! Resource files in published snapshots are immutable. Their Git blob IDs let
//! us share files across sources and paths without opening the old files.

use std::{
    collections::HashMap,
    fs, io,
    path::{Component, Path, PathBuf},
};

use gix::{ObjectId, bstr::ByteSlice};
use maa_installer::reuse;

use super::core_files::RESOURCE;

const INDEX: &str = "resource.index";

pub(super) type Index = HashMap<ObjectId, PathBuf>;

fn resource_path(dir: &Path, name: &[u8]) -> Option<PathBuf> {
    let path = Path::new(std::str::from_utf8(name).ok()?);
    path.components()
        .all(|part| matches!(part, Component::Normal(_)))
        .then(|| dir.join(path))
}

pub(super) fn tree_index(root: &Path, tree: &gix::Tree<'_>) -> Option<Index> {
    let dir = root.join(RESOURCE);
    let mut index = Index::new();
    for entry in tree.traverse().breadthfirst.files().ok()? {
        if entry.mode.is_blob() {
            index.insert(entry.oid, resource_path(&dir, entry.filepath.as_bytes())?);
        }
    }
    Some(index)
}

// Archive indexes contain a raw SHA-1 blob ID followed by a NUL-terminated UTF-8 path.
pub(super) fn read_index(root: &Path) -> Option<Index> {
    let bytes = fs::read(root.join(INDEX)).ok()?;
    let mut rest = bytes.as_slice();
    let mut index = Index::new();
    let dir = root.join(RESOURCE);
    while !rest.is_empty() {
        let (oid, tail) = rest.split_first_chunk::<20>()?;
        let end = tail.find_byte(0)?;
        index.insert(ObjectId::from(*oid), resource_path(&dir, &tail[..end])?);
        rest = &tail[end + 1..];
    }
    Some(index)
}

#[derive(Default)]
pub(super) struct Sources([Option<Index>; 2]);

impl Sources {
    pub(super) fn new(resource: Option<Index>, core: Option<&Path>) -> Self {
        // Prefer MaaResource, then try the resources bundled with MaaCore.
        Self([resource, core.and_then(read_index)])
    }

    pub(super) fn write_blob<T: AsRef<[u8]>>(
        &self,
        dest: &Path,
        oid: ObjectId,
        mode: Option<u32>,
        load: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<()> {
        for source in self.0.iter().flatten() {
            if let Some(path) = source.get(&oid)
                && reuse::share(path, dest, mode)?
            {
                return Ok(());
            }
        }
        reuse::write(dest, load()?.as_ref(), mode)
    }
}

/// Records only the final ID for each path, even if an archive replaces a file.
pub(super) struct Resources<'a> {
    root: &'a Path,
    sources: Sources,
    files: HashMap<PathBuf, ObjectId>,
}

impl<'a> Resources<'a> {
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
        let relative = dest
            .strip_prefix(self.root.join(RESOURCE))
            .map_err(io::Error::other)?;
        self.sources.write_blob(dest, oid, mode, || Ok(data))?;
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
            let mut files = Resources::new(root, Sources::default());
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
            ("unsafe", Some([oid.as_slice(), b"../outside\0"].concat())),
        ] {
            if let Some(index) = index {
                fs::write(previous.join(INDEX), index).unwrap();
            }
            let dest = root.join(RESOURCE).join(name);
            let mut files = Resources::new(root, Sources::new(read_index(&previous), None));
            files.write(&dest, b"hello\n", None).unwrap();
            assert_eq!(fs::read(dest).unwrap(), b"hello\n");
        }
    }
}
