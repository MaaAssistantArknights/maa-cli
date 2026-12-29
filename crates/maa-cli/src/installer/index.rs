//! Resource files in published snapshots are immutable. Their Git blob IDs let
//! us share files across sources and paths without opening the old files.

use std::{
    collections::HashMap,
    fs, io,
    path::{Component, Path, PathBuf},
};

use maa_installer::reuse;

use super::core_files::RESOURCE;

const INDEX: &str = "resource.index";

// Record the final ID for each path, even if an archive replaces a file.
// A single existing copy of each blob suffices when using the index.
fn read_index(root: &Path) -> Option<HashMap<String, PathBuf>> {
    let bytes = fs::read(root.join(INDEX)).ok()?;
    let files: HashMap<PathBuf, String> = serde_json::from_slice(&bytes).ok()?;
    let dir = root.join(RESOURCE);
    let mut by_id = HashMap::with_capacity(files.len());
    for (path, oid) in files {
        if path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            by_id.insert(oid, dir.join(path));
        }
    }
    Some(by_id)
}

pub(super) struct Resources<'a> {
    root: &'a Path,
    sources: Vec<HashMap<String, PathBuf>>,
    files: HashMap<PathBuf, String>,
}

impl<'a> Resources<'a> {
    pub(super) fn new(root: &'a Path, resource: Option<&Path>, core: Option<&Path>) -> Self {
        // Prefer the current MaaResource, then try the resources bundled with MaaCore.
        let sources = [resource, core]
            .into_iter()
            .flatten()
            .filter_map(read_index)
            .collect();
        Self {
            root,
            sources,
            files: HashMap::new(),
        }
    }

    pub(super) fn write(&mut self, dest: &Path, data: &[u8], mode: Option<u32>) -> io::Result<()> {
        let oid = gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::objs::Kind::Blob, data)
            .map_err(io::Error::other)?;
        self.write_blob(dest, oid, mode, || Ok(data))
    }

    pub(super) fn write_blob<T: AsRef<[u8]>>(
        &mut self,
        dest: &Path,
        oid: gix::ObjectId,
        mode: Option<u32>,
        load: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<()> {
        let relative = dest
            .strip_prefix(self.root.join(RESOURCE))
            .map_err(io::Error::other)?;
        let oid = oid.to_string();
        self.files.insert(relative.to_owned(), oid.clone());
        for source in &self.sources {
            if let Some(path) = source.get(&oid)
                && reuse::share(path, dest, mode)?
            {
                return Ok(());
            }
        }
        reuse::write(dest, load()?.as_ref(), mode)
    }

    pub(super) fn finish(self) -> io::Result<()> {
        fs::write(self.root.join(INDEX), serde_json::to_vec(&self.files)?)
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
            let mut files = Resources::new(root, None, None);
            files
                .write(&root.join("resource/old"), b"hello\n", None)
                .unwrap();
            files.finish().unwrap();
        }

        let mut files = Resources::new(&next, Some(&previous), Some(&core));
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
        files.finish().unwrap();
        assert!(read_index(&next).unwrap().contains_key(HELLO));
    }

    #[test]
    fn unusable_indexes_fall_back_to_the_incoming_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let previous = root.join("previous");
        fs::create_dir_all(previous.join(RESOURCE)).unwrap();
        fs::create_dir(root.join(RESOURCE)).unwrap();
        fs::write(previous.join("outside"), b"wrong").unwrap();
        for (name, index) in [
            ("missing", None),
            ("broken", Some("garbage".to_owned())),
            ("unsafe", Some(format!(r#"{{"../outside":"{HELLO}"}}"#))),
        ] {
            if let Some(index) = index {
                fs::write(previous.join(INDEX), index).unwrap();
            }
            let dest = root.join(RESOURCE).join(name);
            let mut files = Resources::new(root, Some(&previous), None);
            files.write(&dest, b"hello\n", None).unwrap();
            assert_eq!(fs::read(dest).unwrap(), b"hello\n");
        }
    }
}
