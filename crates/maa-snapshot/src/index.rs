//! Git blob identifiers let different package sources share files without reading their contents.

use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

pub use gix_hash::ObjectId;

/// A source of immutable bytes. The ID must identify the exact bytes written by `write_to`.
pub trait Blob {
    /// Returns the SHA-1 Git blob ID, without loading a Git object if already known.
    ///
    /// # Errors
    ///
    /// Returns an error if the identifier cannot be computed.
    fn id(&self) -> io::Result<ObjectId>;
    /// Streams the blob when no snapshot can supply it.
    ///
    /// # Errors
    ///
    /// Propagates failures to read the source or write the destination.
    fn write_to(self, writer: &mut impl Write) -> io::Result<()>;
}

impl Blob for &[u8] {
    fn id(&self) -> io::Result<ObjectId> {
        gix_object::compute_hash(gix_hash::Kind::Sha1, gix_object::Kind::Blob, self)
            .map_err(io::Error::other)
    }

    fn write_to(self, writer: &mut impl Write) -> io::Result<()> {
        writer.write_all(self)
    }
}

/// One relative path per blob. The on-disk format records all paths.
pub type Index = HashMap<ObjectId, PathBuf>;

pub(super) fn read(root: &Path) -> Option<Index> {
    let bytes = fs::read(root.join(super::INDEX)).ok()?;
    let mut rest = bytes.as_slice();
    let mut index = Index::new();
    while !rest.is_empty() {
        let (oid, tail) = rest.split_first_chunk::<20>()?;
        let end = tail.iter().position(|&byte| byte == 0)?;
        let path = Path::new(std::str::from_utf8(&tail[..end]).ok()?);
        if !relative(path) {
            return None;
        }
        index.insert((*oid).into(), path.to_owned());
        rest = &tail[end + 1..];
    }
    Some(index)
}

pub(super) fn relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|c| matches!(c, Component::Normal(_)))
        && !path.starts_with(super::INDEX)
        && !path.starts_with(super::USAGE_LOCK)
}

/// Reject symlink parents in an on-disk index. `maa_fs::reuse` checks the file itself.
pub(super) fn source_path(root: &Path, relative: &Path) -> Option<PathBuf> {
    let mut path = root.to_owned();
    for part in relative.parent()?.components() {
        path.push(part);
        if !path.symlink_metadata().ok()?.is_dir() {
            return None;
        }
    }
    path.push(relative.file_name()?);
    Some(path)
}
