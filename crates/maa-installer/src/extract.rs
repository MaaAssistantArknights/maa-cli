//! Archive extractors

use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use indicatif::ProgressBar;

use crate::{
    error::{Error, ErrorKind, Result, WithDesc},
    index::ArchiveFiles,
    reuse,
};

fn ensure_dir_exists(path: &Path) -> Result<()> {
    if !path.exists() {
        std::fs::create_dir_all(path).with_desc("Failed to create directory")?;
    }
    Ok(())
}

/// Writes a regular file and replaces an existing one.
fn write_file(
    content: &mut impl Read,
    mode: Option<u32>,
    dst: &Path,
    files: Option<&mut ArchiveFiles<'_>>,
) -> io::Result<()> {
    if dst.exists() {
        fs::remove_file(dst)?;
    }
    let mut data = Vec::new();
    content.read_to_end(&mut data)?;
    match files {
        Some(files) => files.write(dst, &data, mode),
        None => reuse::write(dst, &data, mode),
    }
}

/// A trait for archive formats that can be extracted.
///
/// Implementers of this trait can extract files from an archive to the filesystem,
/// using a mapper function to determine whether and where to extract each file.
pub trait Archive {
    /// Extracts the archive contents.
    ///
    /// # Parameters
    ///
    /// * `mapper` - A function that takes a path from the archive and returns either a destination
    ///   path to extract the file to, or `None` to skip extracting this file.
    /// * `files` - Optional reuse sources and index for the new snapshot.
    ///
    /// # Returns
    ///
    /// A `Result` indicating success or failure of the extraction.
    fn extract(
        self,
        ui: ProgressBar,
        mapper: impl FnMut(&Path) -> Option<PathBuf>,
        files: Option<&mut ArchiveFiles<'_>>,
    ) -> Result<()>;
}

/// A wrapper for archive files that can be extracted.
pub struct ArchiveFile<'a> {
    path: &'a Path,
}

impl<'a> ArchiveFile<'a> {
    /// Create a new archive file wrapper.
    pub fn new(path: &'a Path) -> Self {
        Self { path }
    }

    /// Extract the archive using the provided mapper function.
    pub fn extract(
        self,
        ui: ProgressBar,
        mapper: impl FnMut(&Path) -> Option<PathBuf>,
    ) -> Result<()> {
        self.extract_with(ui, mapper, None)
    }

    /// Extracts a snapshot and saves its optional file index only after extraction succeeds.
    pub fn extract_with(
        self,
        ui: ProgressBar,
        mapper: impl FnMut(&Path) -> Option<PathBuf>,
        mut files: Option<ArchiveFiles<'_>>,
    ) -> Result<()> {
        let file = File::open(self.path)
            .then_with_desc(|| format!("Failed to open archive: {}", self.path.display()))?;
        // Check for compound extensions like .tar.gz
        let file_name = self.path.file_name().and_then(|n| n.to_str()).unwrap_or("");

        let index = files.as_mut();
        match () {
            #[cfg(feature = "zip")]
            _ if file_name.ends_with(".zip") => {
                let archive =
                    ::zip::ZipArchive::new(file).with_desc("Failed to read zip archive")?;
                archive.extract(ui, mapper, index)
            }
            #[cfg(feature = "gz")]
            _ if file_name.ends_with(".tar.gz") || file_name.ends_with(".tgz") => {
                let decoder = flate2::read::GzDecoder::new(file);
                let archive = ::tar::Archive::new(decoder);
                archive.extract(ui, mapper, index)
            }
            #[cfg(feature = "tar")]
            _ if file_name.ends_with(".tar") => {
                let archive = ::tar::Archive::new(file);
                archive.extract(ui, mapper, index)
            }
            _ => {
                let extension = self.path.extension().and_then(|e| e.to_str()).unwrap_or("");
                Err(Error::new(ErrorKind::Extract)
                    .with_desc(format!("Unsupported archive format: {}", extension)))
            }
        }?;
        if let Some(files) = files {
            files.finish()?;
        }
        Ok(())
    }
}

#[cfg(feature = "zip")]
mod zip {
    use std::io::{Read, Seek};

    use ::zip::{ZipArchive, result::ZipError};

    use super::*;

    impl<R: Read + Seek> Archive for ZipArchive<R> {
        fn extract(
            mut self,
            ui: ProgressBar,
            mut mapper: impl FnMut(&Path) -> Option<PathBuf>,
            mut files: Option<&mut ArchiveFiles<'_>>,
        ) -> Result<()> {
            for i in 0..self.len() {
                let mut file = self
                    .by_index(i)
                    .with_desc("Failed to get file from zip archive")?;

                let src_path = file.enclosed_name().ok_or_else(|| {
                    Error::new(ErrorKind::Extract).with_desc("Bad file path in zip archive")
                })?;
                let dst = match mapper(&src_path) {
                    Some(path) => {
                        ui.set_message(format!(
                            "Extracting {} to {}",
                            src_path.display(),
                            path.display()
                        ));
                        ui.tick();
                        path
                    }
                    None => continue,
                };
                let dst = dst.as_path();

                if file.is_dir() {
                    continue;
                }

                if let Some(dir) = dst.parent() {
                    ensure_dir_exists(dir)?;
                }

                // Resolve symlinks
                #[cfg(unix)]
                {
                    use std::os::unix::{ffi::OsStringExt, fs::symlink};

                    const S_IFLNK: u32 = 0o120000;

                    if let Some(mode) = file.unix_mode()
                        && mode & S_IFLNK == S_IFLNK
                    {
                        let mut contents = Vec::new();
                        file.read_to_end(&mut contents)?;
                        let link_target = std::ffi::OsString::from_vec(contents);
                        if dst.exists() {
                            std::fs::remove_file(dst)?;
                        }
                        symlink(link_target, dst).then_with_desc(|| {
                            format!("Failed to extract file: {}", dst.display())
                        })?;
                        continue;
                    }
                }

                let mode = file.unix_mode();
                write_file(&mut file, mode, dst, files.as_deref_mut())
                    .then_with_desc(|| format!("Failed to extract file: {}", dst.display()))?;
            }

            Ok(())
        }
    }

    impl From<ZipError> for Error {
        fn from(err: ZipError) -> Self {
            match err {
                ZipError::Io(e) => Error::new(ErrorKind::Io).with_source(e),
                err => Error::new(ErrorKind::Extract).with_source(err),
            }
        }
    }
}

#[cfg(feature = "tar")]
mod tar {
    use std::io::Read;

    use super::*;

    impl<R: Read> Archive for ::tar::Archive<R> {
        fn extract(
            mut self,
            ui: ProgressBar,
            mut mapper: impl FnMut(&Path) -> Option<PathBuf>,
            mut files: Option<&mut ArchiveFiles<'_>>,
        ) -> Result<()> {
            for entry in self
                .entries()
                .with_desc("Failed to read file entry in archive")?
            {
                let mut entry = entry.with_desc("Invalid file entry in archive")?;
                let entry_path = entry.path().with_desc("Invalid file path in archive")?;
                let dst = match mapper(entry_path.as_ref()) {
                    Some(path) => {
                        ui.set_message(format!(
                            "Extracting {} to {}",
                            entry_path.display(),
                            path.display()
                        ));
                        ui.tick();
                        path
                    }
                    None => continue,
                };

                if let Some(parent) = dst.parent() {
                    ensure_dir_exists(parent)?;
                }

                if entry.header().entry_type().is_file() {
                    let mode = entry.header().mode()?;
                    write_file(&mut entry, Some(mode), &dst, files.as_deref_mut())
                        .then_with_desc(|| format!("Failed to extract file: {}", dst.display()))?;
                } else {
                    entry.unpack(&dst)?;
                }
            }

            Ok(())
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{fs, path::Path};

    use tempfile::TempDir;

    use super::*;

    #[test]
    #[cfg(all(feature = "zip", feature = "tar", feature = "gz"))]
    fn normal_extraction_handles_formats_modes_and_symlinks() {
        use std::io::{Cursor, Write};

        use ::zip::{ZipWriter, write::SimpleFileOptions};

        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(
            "file1.txt",
            SimpleFileOptions::default().unix_permissions(0o755),
        )
        .unwrap();
        zip.write_all(b"content1").unwrap();
        zip.start_file("sub/deep.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"deep content").unwrap();
        #[cfg(unix)]
        zip.add_symlink("link.txt", "file1.txt", SimpleFileOptions::default())
            .unwrap();
        let zip_bytes = zip.finish().unwrap().into_inner();

        let mut tar = ::tar::Builder::new(Vec::new());
        for (name, content, mode) in [
            ("file1.txt", b"content1".as_slice(), 0o755),
            ("sub/deep.txt", b"deep content".as_slice(), 0o644),
        ] {
            let mut header = ::tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(mode);
            tar.append_data(&mut header, name, content).unwrap();
        }
        #[cfg(unix)]
        {
            let mut header = ::tar::Header::new_gnu();
            header.set_entry_type(::tar::EntryType::Symlink);
            header.set_size(0);
            header.set_mode(0o777);
            header.set_link_name("file1.txt").unwrap();
            tar.append_data(&mut header, "link.txt", io::empty())
                .unwrap();
        }
        let tar_bytes = tar.into_inner().unwrap();
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(&tar_bytes).unwrap();
        let gz_bytes = encoder.finish().unwrap();

        for (name, bytes) in [
            ("test.zip", zip_bytes),
            ("test.tar", tar_bytes),
            ("test.tar.gz", gz_bytes.clone()),
            ("test.tgz", gz_bytes),
        ] {
            let tmp = TempDir::new().unwrap();
            let archive_path = tmp.path().join(name);
            fs::write(&archive_path, &bytes).unwrap();
            let dest = tmp.path().join("extract");

            ArchiveFile::new(&archive_path)
                .extract(ProgressBar::hidden(), |path| Some(dest.join(path)))
                .unwrap();

            assert_eq!(
                fs::read_to_string(dest.join("file1.txt")).unwrap(),
                "content1",
                "archive: {name}"
            );
            assert_eq!(
                fs::read_to_string(dest.join("sub/deep.txt")).unwrap(),
                "deep content",
                "archive: {name}"
            );
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;

                let mode = fs::metadata(dest.join("file1.txt")).unwrap().mode();
                assert_eq!(mode & 0o777, 0o755, "archive: {name}");
                assert_eq!(
                    fs::read_link(dest.join("link.txt")).unwrap(),
                    Path::new("file1.txt"),
                    "archive: {name}"
                );
            }
        }
    }

    #[cfg(feature = "zip")]
    #[test]
    fn unsafe_zip_paths_are_rejected() {
        use std::io::Write;

        use ::zip::{ZipWriter, write::SimpleFileOptions};

        for entry in ["../escaped.txt", "sub/../../escaped2.txt"] {
            let tmp = TempDir::new().unwrap();
            let archive_path = tmp.path().join("evil.zip");
            let dest = tmp.path().join("extract");
            fs::create_dir(&dest).unwrap();

            let file = fs::File::create(&archive_path).unwrap();
            let mut zip = ZipWriter::new(file);
            zip.start_file(entry, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"evil").unwrap();
            zip.finish().unwrap();

            let result = ArchiveFile::new(&archive_path)
                .extract(ProgressBar::hidden(), |path| Some(dest.join(path)));
            let err = result.unwrap_err();
            assert_eq!(err.kind(), ErrorKind::Extract);
            assert!(!tmp.path().join("escaped.txt").exists());
            assert!(!tmp.path().join("escaped2.txt").exists());
            assert!(!dest.join("escaped.txt").exists());
        }
    }

    #[cfg(feature = "zip")]
    #[test]
    fn mapper_filters_and_remaps_files() {
        use std::io::Write;

        use ::zip::{ZipWriter, write::SimpleFileOptions};

        let tmp = TempDir::new().unwrap();
        let archive_path = tmp.path().join("test.zip");
        let dest = tmp.path().join("extract");
        fs::create_dir(&dest).unwrap();

        {
            let file = fs::File::create(&archive_path).unwrap();
            let mut zip = ZipWriter::new(file);
            zip.add_directory("empty_dir/", SimpleFileOptions::default())
                .unwrap();
            for (name, content) in [("keep.txt", "kept"), ("skip.txt", "skipped")] {
                zip.start_file(name, SimpleFileOptions::default()).unwrap();
                zip.write_all(content.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }

        ArchiveFile::new(&archive_path)
            .extract(ProgressBar::hidden(), |path| {
                if path == Path::new("keep.txt") {
                    Some(dest.join("mapped/renamed.txt"))
                } else {
                    None
                }
            })
            .unwrap();

        assert_eq!(
            fs::read_to_string(dest.join("mapped/renamed.txt")).unwrap(),
            "kept"
        );
        assert!(!dest.join("keep.txt").exists());
        assert!(!dest.join("skip.txt").exists());
        assert!(!dest.join("empty_dir").exists());
    }

    #[test]
    #[cfg(all(feature = "zip", feature = "tar", feature = "gz"))]
    fn broken_unsupported_and_missing_archives_fail() {
        for (name, bytes, expected_kind) in [
            ("broken.zip", b"not a zip".as_slice(), None),
            ("broken.tar.gz", b"not a gzip".as_slice(), None),
            ("broken.tar", b"not a tar archive".as_slice(), None),
            (
                "test.rar",
                b"not a real archive".as_slice(),
                Some(ErrorKind::Extract),
            ),
            (
                "test.gz",
                b"not a tar.gz".as_slice(),
                Some(ErrorKind::Extract),
            ),
        ] {
            let tmp = TempDir::new().unwrap();
            let archive_path = tmp.path().join(name);
            fs::write(&archive_path, bytes).unwrap();

            let result = ArchiveFile::new(&archive_path)
                .extract(ProgressBar::hidden(), |path| Some(path.to_path_buf()));
            let err = result.unwrap_err();
            if let Some(kind) = expected_kind {
                assert_eq!(err.kind(), kind, "archive: {name}");
            }
        }

        let tmp = TempDir::new().unwrap();
        let result = ArchiveFile::new(&tmp.path().join("nonexistent.zip"))
            .extract(ProgressBar::hidden(), |path| Some(path.to_path_buf()));
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Io);
    }

    #[cfg(all(unix, feature = "tar"))]
    #[test]
    fn extracted_files_replace_existing_ones_and_share_unchanged_ones() {
        use std::os::unix::fs::MetadataExt;

        use crate::index::{Sources, read_index};

        let tmp = TempDir::new().unwrap();
        let (previous, root) = (tmp.path().join("previous"), tmp.path().join("root"));
        let mut files = ArchiveFiles::new(&previous, Sources::default());
        let old = previous.join("resource");
        let new = root.join("resource");
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&new).unwrap();
        for name in ["same", "changed", "mode"] {
            let mode = if name == "mode" { 0o644 } else { 0o600 };
            let data = if name == "changed" { "old" } else { name };
            files
                .write(&old.join(name), data.as_bytes(), Some(mode))
                .unwrap();
            fs::write(new.join(name), "existing").unwrap();
        }
        files.finish().unwrap();
        let sources = Sources::new(read_index(&previous), None);
        let path = tmp.path().join("test.tar");
        let mut tar = ::tar::Builder::new(File::create(&path).unwrap());
        for name in ["same", "changed", "mode"] {
            let mut header = ::tar::Header::new_gnu();
            header.set_size(name.len() as u64);
            header.set_mode(0o600);
            tar.append_data(&mut header, name, name.as_bytes()).unwrap();
        }
        tar.finish().unwrap();

        ArchiveFile::new(&path)
            .extract_with(
                ProgressBar::hidden(),
                |path| Some(new.join(path)),
                Some(ArchiveFiles::new(&root, sources)),
            )
            .unwrap();
        assert_eq!(read_index(&root).unwrap().len(), 3);
        for name in ["same", "changed", "mode"] {
            assert_eq!(fs::read_to_string(new.join(name)).unwrap(), name);
            let metadata = fs::metadata(new.join(name)).unwrap();
            assert_eq!(metadata.mode() & 0o777, 0o600);
            // macOS clones files instead of linking them.
            let shared = cfg!(not(target_os = "macos")) && name == "same";
            assert_eq!(metadata.nlink(), if shared { 2 } else { 1 });
        }
        assert_eq!(fs::read(old.join("changed")).unwrap(), b"old");
        assert_eq!(
            fs::metadata(old.join("mode")).unwrap().mode() & 0o777,
            0o644
        );
    }
}
