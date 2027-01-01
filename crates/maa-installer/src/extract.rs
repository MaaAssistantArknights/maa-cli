//! Sequential access to ZIP, TAR and gzip-compressed TAR archives.

use std::{
    fs::File,
    io::{self, Read},
    ops::Range,
    path::{Component, Path, PathBuf},
};

use flate2::read::GzDecoder;
use zip::{ZipArchive, read::ZipFile, result::ZipError};

use crate::error::{Error, ErrorKind, Result, WithDesc};

/// An open archive. Entries borrow its reader and are consumed in order.
pub struct Archive(Reader);

impl Archive {
    /// Opens a file ending in `.zip`, `.tar`, `.tar.gz` or `.tgz`.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be opened, the extension is
    /// unsupported, or the ZIP directory cannot be read.
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)
            .then_with_desc(|| format!("Failed to open archive: {}", path.display()))?;
        let name = path.file_name().unwrap_or_default().to_ascii_lowercase();
        let name = name.as_encoded_bytes();
        let reader = if name.ends_with(b".zip") {
            Reader::Zip(ZipArchive::new(file)?)
        } else if name.ends_with(b".tar.gz") || name.ends_with(b".tgz") {
            Reader::Tar(tar::Archive::new(Box::new(GzDecoder::new(file))))
        } else if name.ends_with(b".tar") {
            Reader::Tar(tar::Archive::new(Box::new(file)))
        } else {
            return Err(Error::new(ErrorKind::Extract)
                .with_desc(format!("Unsupported archive format: {}", path.display())));
        };
        Ok(Self(reader))
    }

    /// Starts a traversal.
    ///
    /// # Errors
    ///
    /// Returns an error if a streaming TAR archive has already been read.
    pub fn entries(&mut self) -> Result<Entries<'_>> {
        Ok(Entries(match &mut self.0 {
            Reader::Zip(zip) => Cursor::Zip(0..zip.len(), zip),
            Reader::Tar(tar) => Cursor::Tar(tar.entries()?),
        }))
    }
}

enum Reader {
    Zip(ZipArchive<File>),
    Tar(tar::Archive<Box<dyn Read>>),
}

/// A cursor over the entries of an archive.
pub struct Entries<'a>(Cursor<'a>);

impl Entries<'_> {
    /// Borrows the next entry, skipping any unread data from the previous one.
    ///
    /// # Errors
    ///
    /// Rejects malformed entries, unsafe paths and unsupported TAR entries,
    /// including hard links.
    pub fn next_entry(&mut self) -> Result<Option<Entry<'_>>> {
        match &mut self.0 {
            Cursor::Zip(indices, zip) => indices
                .next()
                .map(|index| Entry::zip(zip.by_index(index)?))
                .transpose(),
            Cursor::Tar(entries) => {
                for item in entries {
                    let file = item.map_err(invalid_tar)?;
                    // A global PAX header carries archive metadata, not a file.
                    if !file.header().entry_type().is_pax_global_extensions() {
                        return Entry::tar(file).map(Some);
                    }
                }
                Ok(None)
            }
        }
    }
}

enum Cursor<'a> {
    Zip(Range<usize>, &'a mut ZipArchive<File>),
    Tar(tar::Entries<'a, Box<dyn Read>>),
}

/// A single archive entry. Only regular files have a readable body.
pub struct Entry<'a> {
    path: PathBuf,
    contents: Contents<'a>,
}

impl<'a> Entry<'a> {
    /// Returns the relative path inside the archive.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the type of this entry.
    pub fn kind(&self) -> EntryKind {
        match self.contents {
            Contents::File(..) => EntryKind::File,
            Contents::Directory => EntryKind::Directory,
            Contents::Symlink(_) => EntryKind::Symlink,
        }
    }

    /// Returns the uncompressed file size, or zero for a directory or link.
    pub fn size(&self) -> u64 {
        match self.contents {
            Contents::File(size, _) => size,
            _ => 0,
        }
    }

    /// Returns the raw target of a symbolic link. The caller must validate it
    /// relative to the destination after mapping the entry path.
    pub fn link_target(&self) -> Option<&Path> {
        match &self.contents {
            Contents::Symlink(target) => Some(target),
            _ => None,
        }
    }

    fn zip(file: ZipFile<'a, File>) -> Result<Self> {
        let mut path = file.enclosed_name().ok_or_else(invalid_path)?;
        if Path::new(file.name()?.as_ref()).has_root() {
            return Err(invalid_path());
        }
        if path.as_os_str().is_empty() {
            if !file.is_dir() {
                return Err(invalid_path());
            }
            path.push(".");
        }
        let contents = if file.is_symlink() {
            Contents::Symlink(zip_target(file)?)
        } else if file.is_dir() {
            Contents::Directory
        } else {
            Contents::File(file.size(), Box::new(file))
        };
        Ok(Self { path, contents })
    }

    fn tar(file: tar::Entry<'a, Box<dyn Read>>) -> Result<Self> {
        let path = file.path().map_err(invalid_tar)?;
        if path.as_os_str().is_empty()
            || path.as_os_str().as_encoded_bytes().contains(&0)
            || path
                .components()
                .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
        {
            return Err(invalid_path());
        }
        let path = match path.strip_prefix(".") {
            Ok(rest) if !rest.as_os_str().is_empty() => rest.to_owned(),
            _ => path.into_owned(),
        };
        let kind = file.header().entry_type();
        let contents = if kind.is_symlink() {
            let target = file
                .link_name()
                .map_err(invalid_tar)?
                .filter(|target| {
                    !target.as_os_str().is_empty()
                        && !target.as_os_str().as_encoded_bytes().contains(&0)
                })
                .ok_or_else(invalid_path)?;
            Contents::Symlink(target.into_owned())
        } else if kind.is_dir() {
            Contents::Directory
        } else if kind.is_file() {
            Contents::File(file.size(), Box::new(file))
        } else {
            return Err(Error::new(ErrorKind::Extract).with_desc(format!(
                "Unsupported TAR entry type {kind:?} for {}",
                path.display()
            )));
        };
        Ok(Self { path, contents })
    }
}

impl Read for Entry<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match &mut self.contents {
            Contents::File(_, reader) => reader.read(buf),
            _ => Ok(0),
        }
    }
}

/// The types of entries supported by the archive reader.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryKind {
    File,
    Directory,
    Symlink,
}

enum Contents<'a> {
    File(u64, Box<dyn Read + 'a>),
    Directory,
    Symlink(PathBuf),
}

fn zip_target(file: ZipFile<'_, File>) -> Result<PathBuf> {
    // ZIP stores a link target in the data stream. Bound the read even for
    // entries whose uncompressed size in the directory is incorrect.
    const LIMIT: u64 = 65_535;
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() as u64 > LIMIT || bytes.contains(&0) {
        return Err(invalid_path());
    }
    #[cfg(unix)]
    {
        use std::{ffi::OsString, os::unix::ffi::OsStringExt};
        Ok(OsString::from_vec(bytes).into())
    }
    #[cfg(not(unix))]
    {
        Ok(String::from_utf8(bytes).map_err(|_| invalid_path())?.into())
    }
}

fn invalid_path() -> Error {
    Error::new(ErrorKind::Extract).with_desc("Invalid path in archive")
}

fn invalid_tar(err: io::Error) -> Error {
    Error::new(ErrorKind::Extract)
        .with_source(err)
        .with_desc("Invalid TAR entry")
}

impl From<ZipError> for Error {
    fn from(err: ZipError) -> Self {
        match err {
            ZipError::Io(e) => Error::new(ErrorKind::Io).with_source(e),
            err => Error::new(ErrorKind::Extract).with_source(err),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{
        fs,
        io::{Cursor, Write},
    };

    use flate2::{Compression, write::GzEncoder};
    use tar::{Builder, EntryType, Header};
    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;

    #[test]
    fn reads_selected_files_and_link_metadata_in_all_formats() {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        zip.add_directory("dir/", options).unwrap();
        zip.start_file("skip", options).unwrap();
        zip.write_all(&[0; 4096]).unwrap();
        zip.add_symlink("dir/link", "../file", options).unwrap();
        zip.start_file("file", options).unwrap();
        zip.write_all(b"selected").unwrap();
        let zip = zip.finish().unwrap().into_inner();

        let mut tar = Builder::new(Vec::new());
        for (path, kind, data) in [
            (
                "pax_global_header",
                EntryType::XGlobalHeader,
                b"12 key=test\n".as_slice(),
            ),
            ("dir/", EntryType::Directory, b"".as_slice()),
            ("skip", EntryType::Regular, &[0; 4096]),
            ("dir/link", EntryType::Symlink, b""),
            ("file", EntryType::Regular, b"selected"),
        ] {
            let mut header = Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_entry_type(kind);
            if kind.is_symlink() {
                header.set_link_name("../file").unwrap();
            }
            tar.append_data(&mut header, path, data).unwrap();
        }
        let tar = tar.into_inner().unwrap();
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&tar).unwrap();
        let gz = gz.finish().unwrap();

        let tmp = tempfile::tempdir().unwrap();
        for (name, bytes) in [
            ("test.zip", &zip),
            ("test.tar", &tar),
            ("test.tar.gz", &gz),
            ("test.tgz", &gz),
        ] {
            let path = tmp.path().join(name);
            fs::write(&path, bytes).unwrap();
            let mut archive = Archive::open(&path).unwrap();
            let mut entries = archive.entries().unwrap();
            let dir = entries.next_entry().unwrap().unwrap();
            assert_eq!(dir.path(), Path::new("dir"));
            assert_eq!(dir.kind(), EntryKind::Directory);
            drop(dir);
            let mut skip = entries.next_entry().unwrap().unwrap();
            assert_eq!(skip.size(), 4096);
            skip.read_exact(&mut [0; 3]).unwrap();
            drop(skip);
            let link = entries.next_entry().unwrap().unwrap();
            assert_eq!(link.path(), Path::new("dir/link"));
            assert_eq!(link.kind(), EntryKind::Symlink);
            assert_eq!(link.link_target(), Some(Path::new("../file")));
            drop(link);
            let mut file = entries.next_entry().unwrap().unwrap();
            assert_eq!(file.path(), Path::new("file"));
            assert_eq!(file.kind(), EntryKind::File);
            assert_eq!(file.size(), 8);
            assert!(file.link_target().is_none());
            let mut body = String::new();
            file.read_to_string(&mut body).unwrap();
            assert_eq!(body, "selected");
            drop(file);
            assert!(entries.next_entry().unwrap().is_none());
        }
    }

    #[test]
    fn zip_does_not_read_skipped_file_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test.zip");
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("skip", options).unwrap();
        zip.write_all(b"corrupt me").unwrap();
        zip.start_file("keep", options).unwrap();
        zip.write_all(b"ok").unwrap();
        let mut bytes = zip.finish().unwrap().into_inner();
        let start = bytes.windows(10).position(|s| s == b"corrupt me").unwrap();
        bytes[start] ^= 1;
        fs::write(&path, bytes).unwrap();

        let mut archive = Archive::open(&path).unwrap();
        let mut entries = archive.entries().unwrap();
        assert_eq!(
            entries.next_entry().unwrap().unwrap().path(),
            Path::new("skip")
        );
        let file = entries.next_entry().unwrap().unwrap();
        assert_eq!(io::read_to_string(file).unwrap(), "ok");
        let mut entries = archive.entries().unwrap();
        assert!(io::read_to_string(entries.next_entry().unwrap().unwrap()).is_err());
    }

    #[test]
    fn rejects_invalid_paths_and_unsupported_tar_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("test.zip");
        let tar_path = tmp.path().join("test.tar");
        for name in ["../escape", "sub/../../escape", "/absolute"] {
            let mut zip = ZipWriter::new(File::create(&zip_path).unwrap());
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.finish().unwrap();
            assert_eq!(read_all(&zip_path).unwrap_err().kind(), ErrorKind::Extract);
            let mut tar = Builder::new(File::create(&tar_path).unwrap());
            let mut header = Header::new_gnu();
            header.set_size(0);
            header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            header.set_cksum();
            tar.append(&header, io::empty()).unwrap();
            tar.finish().unwrap();
            assert_eq!(read_all(&tar_path).unwrap_err().kind(), ErrorKind::Extract);
        }

        for kind in [EntryType::Link, EntryType::Fifo] {
            let mut tar = Builder::new(File::create(&tar_path).unwrap());
            let mut header = Header::new_gnu();
            header.set_entry_type(kind);
            header.set_size(0);
            header.set_link_name("source").unwrap();
            tar.append_data(&mut header, "target", io::empty()).unwrap();
            tar.finish().unwrap();
            assert_eq!(read_all(&tar_path).unwrap_err().kind(), ErrorKind::Extract);
        }
    }

    #[test]
    fn broken_unsupported_and_missing_archives_fail() {
        let tmp = tempfile::tempdir().unwrap();
        for name in [
            "broken.zip",
            "broken.tar.gz",
            "broken.tar",
            "test.rar",
            "test.gz",
        ] {
            let path = tmp.path().join(name);
            fs::write(&path, b"not an archive").unwrap();
            assert!(read_all(&path).is_err(), "{name}");
        }
        assert_eq!(
            read_all(&tmp.path().join("missing.zip"))
                .unwrap_err()
                .kind(),
            ErrorKind::Io
        );
    }

    fn read_all(path: &Path) -> Result<()> {
        let mut archive = Archive::open(path)?;
        let mut entries = archive.entries()?;
        while let Some(mut entry) = entries.next_entry()? {
            io::copy(&mut entry, &mut io::sink())?;
        }
        Ok(())
    }
}
