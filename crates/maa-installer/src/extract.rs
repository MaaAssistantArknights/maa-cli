//! Archive extraction with optional reuse of immutable snapshot files.

use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use indicatif::ProgressBar;
#[cfg(feature = "zip")]
use zip::result::ZipError;

use crate::{
    error::{Error, ErrorKind, Result, WithDesc},
    index::{ArchiveFiles, Sources},
    reuse,
};

/// Maps archive entries to their destinations, skipping entries mapped to `None`.
pub struct Extractor<'a, M> {
    progress: ProgressBar,
    mapper: M,
    files: Option<ArchiveFiles<'a>>,
}

impl<'a, M: FnMut(&Path) -> Option<PathBuf>> Extractor<'a, M> {
    pub fn new(progress: ProgressBar, mapper: M) -> Self {
        Self {
            progress,
            mapper,
            files: None,
        }
    }

    /// Reuses immutable files and writes an index in the new snapshot on successful extraction.
    /// Map regular files under `root/resource` or `root/lib` to keep the two sources separate.
    pub fn with_reuse(mut self, root: &'a Path, sources: Sources) -> Self {
        self.files = Some(ArchiveFiles::new(root, sources));
        self
    }

    /// Saves the snapshot index only after all entries have been extracted.
    pub fn extract(mut self, path: &Path) -> Result<()> {
        let file = File::open(path)
            .then_with_desc(|| format!("Failed to open archive: {}", path.display()))?;
        match path.file_name().and_then(|n| n.to_str()).unwrap_or("") {
            #[cfg(feature = "zip")]
            name if name.ends_with(".zip") => self.extract_zip(file),
            #[cfg(feature = "gz")]
            name if name.ends_with(".tar.gz") || name.ends_with(".tgz") => {
                self.extract_tar(flate2::read::GzDecoder::new(file))
            }
            #[cfg(feature = "tar")]
            name if name.ends_with(".tar") => self.extract_tar(file),
            _ => {
                let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                Err(Error::new(ErrorKind::Extract)
                    .with_desc(format!("Unsupported archive format: {extension}")))
            }
        }?;
        if let Some(files) = self.files {
            files.finish()?;
        }
        self.progress
            .finish_with_message("Extraction completed successfully!");
        Ok(())
    }

    fn destination(&mut self, src: &Path) -> Result<Option<PathBuf>> {
        let Some(dst) = (self.mapper)(src) else {
            return Ok(None);
        };
        self.progress
            .set_message(format!("Extracting {} to {}", src.display(), dst.display()));
        self.progress.tick();
        if let Some(dir) = dst.parent()
            && !dir.exists()
        {
            fs::create_dir_all(dir).with_desc("Failed to create directory")?;
        }
        Ok(Some(dst))
    }

    fn write_file(&mut self, content: &mut impl Read, dst: &Path, mode: Option<u32>) -> Result<()> {
        let mut data = Vec::new();
        content
            .read_to_end(&mut data)
            .then_with_desc(|| format!("Failed to read file for {}", dst.display()))?;
        if dst.exists() {
            fs::remove_file(dst)?;
        }
        match &mut self.files {
            Some(files) => files.write(dst, &data, mode),
            None => reuse::write(dst, &data, mode),
        }
        .then_with_desc(|| format!("Failed to extract file: {}", dst.display()))
    }

    #[cfg(feature = "zip")]
    fn extract_zip(&mut self, file: File) -> Result<()> {
        let mut archive = zip::ZipArchive::new(file).with_desc("Failed to read zip archive")?;
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .with_desc("Failed to get file from zip archive")?;
            let src = entry.enclosed_name().ok_or_else(|| {
                Error::new(ErrorKind::Extract).with_desc("Bad file path in zip archive")
            })?;
            if entry.is_dir() {
                continue;
            }
            let Some(dst) = self.destination(&src)? else {
                continue;
            };
            #[cfg(unix)]
            if entry.is_symlink() {
                use std::os::unix::{ffi::OsStringExt, fs::symlink};

                let mut contents = Vec::new();
                entry.read_to_end(&mut contents)?;
                if dst.exists() {
                    fs::remove_file(&dst)?;
                }
                symlink(std::ffi::OsString::from_vec(contents), &dst)
                    .then_with_desc(|| format!("Failed to extract file: {}", dst.display()))?;
                continue;
            }
            let mode = entry.unix_mode();
            self.write_file(&mut entry, &dst, mode)?;
        }
        Ok(())
    }

    #[cfg(feature = "tar")]
    fn extract_tar(&mut self, reader: impl Read) -> Result<()> {
        let mut archive = tar::Archive::new(reader);
        for entry in archive
            .entries()
            .with_desc("Failed to read file entry in archive")?
        {
            let mut entry = entry.with_desc("Invalid file entry in archive")?;
            let src = entry.path().with_desc("Invalid file path in archive")?;
            let Some(dst) = self.destination(&src)? else {
                continue;
            };
            if entry.header().entry_type().is_file() {
                let mode = entry.header().mode()?;
                self.write_file(&mut entry, &dst, Some(mode))?;
            } else {
                entry.unpack(&dst)?;
            }
        }
        Ok(())
    }
}

#[cfg(feature = "zip")]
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
            tar.append_data(&mut header, "link.txt", std::io::empty())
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

            Extractor::new(ProgressBar::hidden(), |path| Some(dest.join(path)))
                .extract(&archive_path)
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
    fn unsafe_zip_paths_abort_extraction_without_saving_an_index() {
        use std::io::Write;

        use ::zip::{ZipWriter, write::SimpleFileOptions};

        for entry in ["../escaped.txt", "sub/../../escaped2.txt"] {
            let tmp = TempDir::new().unwrap();
            let archive_path = tmp.path().join("evil.zip");
            let dest = tmp.path().join("extract");
            fs::create_dir(&dest).unwrap();

            let file = fs::File::create(&archive_path).unwrap();
            let mut zip = ZipWriter::new(file);
            zip.start_file("resource/valid", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"valid").unwrap();
            zip.start_file(entry, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"evil").unwrap();
            zip.finish().unwrap();

            let result = Extractor::new(ProgressBar::hidden(), |path| Some(dest.join(path)))
                .with_reuse(&dest, Sources::default())
                .extract(&archive_path);
            assert!(dest.join("resource/valid").is_file());
            assert!(!dest.join("files.index").exists());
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

        Extractor::new(ProgressBar::hidden(), |path| {
            if path == Path::new("keep.txt") {
                Some(dest.join("mapped/renamed.txt"))
            } else {
                None
            }
        })
        .extract(&archive_path)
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

            let result = Extractor::new(ProgressBar::hidden(), |path| Some(path.to_path_buf()))
                .extract(&archive_path);
            let err = result.unwrap_err();
            if let Some(kind) = expected_kind {
                assert_eq!(err.kind(), kind, "archive: {name}");
            }
        }

        let tmp = TempDir::new().unwrap();
        let result = Extractor::new(ProgressBar::hidden(), |path| Some(path.to_path_buf()))
            .extract(&tmp.path().join("nonexistent.zip"));
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Io);
    }

    #[cfg(all(unix, feature = "tar"))]
    #[test]
    fn extracted_files_replace_existing_ones_and_share_unchanged_ones() {
        use std::os::unix::fs::MetadataExt;

        use crate::index::read_index;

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

        Extractor::new(ProgressBar::hidden(), |path| Some(new.join(path)))
            .with_reuse(&root, sources)
            .extract(&path)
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
