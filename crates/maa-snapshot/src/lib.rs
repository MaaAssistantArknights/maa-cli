#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Immutable directory snapshots. A store serializes publication and garbage collection.
//! Existing readers retain a shared lock on their own directory across updates.

use std::{
    fs::{self, File, TryLockError},
    io::{self, BufWriter, ErrorKind, Write},
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

pub use index::{Blob, Index, ObjectId};
use log::warn;

mod index;

const USAGE_LOCK: &str = "usage.lock";
const INDEX: &str = "files.index";

/// A directory of snapshots and an atomic pointer to the active one.
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// Creates a handle without accessing the filesystem.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Pins the current snapshot before letting the next writer proceed.
    /// Returns None only if there is no current record.
    ///
    /// # Errors
    ///
    /// Returns an error if the record is invalid or its directory or lock cannot be opened.
    pub fn current(&self) -> io::Result<Option<Snapshot>> {
        let path = self.root.join("update.lock");
        let lock = match File::open(&path) {
            Ok(lock) => lock,
            Err(e) if e.kind() == ErrorKind::NotFound && !self.record().try_exists()? => {
                if !self.legacy_record().try_exists()? {
                    return Ok(None);
                }
                File::options()
                    .create(true)
                    .truncate(false)
                    .read(true)
                    .write(true)
                    .open(&path)
                    .map_err(at("failed to open", &path))?
            }
            Err(e) => return Err(at("failed to open", &path)(e)),
        };
        lock.lock_shared().map_err(at("failed to lock", &path))?;
        self.read_current()
    }

    /// Takes the exclusive store lock and prepares a private directory for publication.
    ///
    /// # Errors
    ///
    /// Fails if the store cannot be locked or the new snapshot cannot be initialized.
    pub fn create(&self) -> io::Result<Writer<'_>> {
        let lock = self.lock()?;
        let root = self.snapshots();
        fs::create_dir_all(&root)?;
        let dir = tempfile::Builder::new().prefix(".tmp-").tempdir_in(root)?;
        File::create_new(dir.path().join(USAGE_LOCK))?;
        let index = BufWriter::new(File::create_new(dir.path().join(INDEX))?);
        Ok(Writer {
            store: self,
            index,
            dir,
            _lock: lock,
            failed: false,
        })
    }

    /// Removes obsolete, unused snapshots and abandoned staging directories.
    ///
    /// # Errors
    ///
    /// Returns an error if the current record is invalid or a directory cannot be checked or
    /// removed.
    pub fn gc(&self) -> io::Result<()> {
        let _lock = self.lock()?;
        let current = self.read_current()?;
        self.collect(current.as_ref().map(Snapshot::path))
    }

    /// Checks for active readers before starting an expensive offline repair.
    /// Repeat the check on the writer once new readers are excluded.
    ///
    /// # Errors
    ///
    /// Returns `WouldBlock` for active readers, or an I/O error if the check could not complete.
    pub fn ensure_unused(&self) -> io::Result<()> {
        let _lock = self.lock()?;
        self.check_unused(None)
    }

    fn check_unused(&self, staging: Option<&Path>) -> io::Result<()> {
        for root in [self.snapshots(), self.root.join("versions")] {
            visit_dirs(&root, staging, |path| {
                if !unused(path)? {
                    return Err(io::Error::new(
                        ErrorKind::WouldBlock,
                        format!("snapshot {} is in use", path.display()),
                    ));
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    fn snapshots(&self) -> PathBuf {
        self.root.join("snapshots")
    }

    fn record(&self) -> PathBuf {
        self.root.join("current")
    }

    fn legacy_record(&self) -> PathBuf {
        self.root.join("current.json")
    }

    fn read_current(&self) -> io::Result<Option<Snapshot>> {
        let record = self.record();
        let name = match fs::read_to_string(&record) {
            Ok(name) => name,
            Err(e) if e.kind() == ErrorKind::NotFound => return self.read_legacy(),
            Err(e) => return Err(at("failed to read", &record)(e)),
        };
        check_name(&name).map_err(at("failed to parse", &record))?;
        Snapshot::open(self.snapshots().join(name)).map(Some)
    }

    fn read_legacy(&self) -> io::Result<Option<Snapshot>> {
        let record_path = self.legacy_record();
        let file = match File::open(&record_path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(at("failed to open", &record_path)(e)),
        };
        let record: serde_json::Value = serde_json::from_reader(file)
            .map_err(|e| at("failed to parse", &record_path)(e.into()))?;
        let directory = record["directory"].as_str().ok_or_else(|| {
            io_err(
                ErrorKind::InvalidData,
                "missing snapshot directory in",
                &record_path,
            )
        })?;
        check_name(directory).map_err(at("failed to parse", &record_path))?;
        let mut snapshot = Snapshot::open(self.root.join("versions").join(directory))?;
        if let Some(name) = record["info"].as_str() {
            snapshot.name = name.to_owned();
        }
        Ok(Some(snapshot))
    }

    fn lock(&self) -> io::Result<File> {
        fs::create_dir_all(&self.root)?;
        let path = self.root.join("update.lock");
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(at("failed to open", &path))?;
        lock.lock().map_err(at("failed to lock", &path))?;
        Ok(lock)
    }

    fn collect(&self, current: Option<&Path>) -> io::Result<()> {
        let remove_unused = |path: &Path| {
            if unused(path)? {
                fs::remove_dir_all(path)?;
            }
            Ok(())
        };
        let snapshots = self.snapshots();
        visit_dirs(&snapshots, current, remove_unused)?;
        // Only retire the old layout after publication or during offline repair.
        if current.is_some_and(|path| path.starts_with(&snapshots)) {
            remove_record(&self.legacy_record())?;
            let versions = self.root.join("versions");
            visit_dirs(&versions, None, remove_unused)?;
            match fs::remove_dir(versions) {
                Err(e)
                    if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty) => {}
                result => result?,
            }
        }
        Ok(())
    }
}

/// A read-only snapshot. Keep it alive until the last user has taken its own lock.
pub struct Snapshot {
    path: PathBuf,
    name: String,
    _lock: File,
    index: OnceLock<Option<Index>>,
}

impl Snapshot {
    /// Opens a directory pinned by another reader or a legacy record.
    ///
    /// # Errors
    ///
    /// Fails if the path is not a directory or its shared lock cannot be taken.
    pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        if !path
            .symlink_metadata()
            .map_err(at("failed to access snapshot", &path))?
            .is_dir()
        {
            return Err(io_err(
                ErrorKind::InvalidData,
                "snapshot is not a directory:",
                &path,
            ));
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| io_err(ErrorKind::InvalidData, "invalid snapshot path:", &path))?
            .to_owned();
        let lock_path = path.join(USAGE_LOCK);
        let lock = File::open(&lock_path).map_err(at("failed to open", &lock_path))?;
        lock.lock_shared()
            .map_err(at("failed to lock", &lock_path))?;
        Ok(Self {
            path,
            name,
            _lock: lock,
            index: OnceLock::new(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The published directory name, or the string label from a legacy record.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the shared lock path for handoff to another process.
    pub fn lock_path(&self) -> PathBuf {
        self.path.join(USAGE_LOCK)
    }

    /// Lazily loads the index. Missing and malformed indexes disable reuse.
    pub fn index(&self) -> Option<&Index> {
        self.index.get_or_init(|| index::read(&self.path)).as_ref()
    }
}

/// A new snapshot. Dropping it before publication discards all pending changes.
pub struct Writer<'a> {
    store: &'a Store,
    index: BufWriter<File>,
    dir: tempfile::TempDir,
    _lock: File,
    failed: bool,
}

impl Writer<'_> {
    /// Reads the current snapshot without recursively locking the store.
    pub fn current(&self) -> io::Result<Option<Snapshot>> {
        self.store.read_current()
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Checks that no published snapshot is in use, for offline maintenance.
    pub fn ensure_unused(&self) -> io::Result<()> {
        self.store.check_unused(Some(self.path()))
    }

    /// Removes the installed snapshots before an offline rebuild. An interrupted
    /// rebuild leaves the store empty, even if the old record was unreadable.
    pub fn clear(&mut self) -> io::Result<()> {
        self.ensure_unused()?;
        remove_record(&self.store.legacy_record())?;
        remove_record(&self.store.record())?;
        self.store.collect(Some(self.path()))
    }

    /// Creates a new regular file and indexes it. Sources are tried in order.
    ///
    /// # Errors
    ///
    /// Rejects duplicate or invalid paths. Any failure to obtain, write or index the blob prevents
    /// publication.
    pub fn write(&mut self, path: &Path, blob: impl Blob, sources: &[&Snapshot]) -> io::Result<()> {
        self.start_entry()?;
        let name = path.to_str().ok_or(ErrorKind::InvalidInput)?;
        let dest = self.destination(path)?;
        let oid = blob.id()?;
        let mut reused = false;
        for source in sources {
            if let Some(relative) = source.index().and_then(|index| index.get(&oid))
                && let Some(path) = index::source_path(source.path(), relative)
                && maa_fs::reuse(&path, &dest)?
            {
                reused = true;
                break;
            }
        }
        if !reused {
            blob.write_to(&mut File::create_new(&dest)?)?;
        }
        self.index.write_all(oid.as_slice())?;
        self.index.write_all(name.as_bytes())?;
        self.index.write_all(&[0])?;
        self.failed = false;
        Ok(())
    }

    /// Creates a relative file link without requiring the target to exist.
    ///
    /// # Errors
    ///
    /// Rejects unsafe targets, existing destinations and writes through symlink parents.
    pub fn symlink(&mut self, path: &Path, target: &Path) -> io::Result<()> {
        self.start_entry()?;
        let dest = self.destination(path)?;
        // A named component can itself be a link. Only leading ".." components
        // have a known parent, because destination() verified the parent directories.
        let mut parents = path.components().count() - 1;
        for part in target.components() {
            match part {
                Component::Normal(_) => parents = 0,
                Component::CurDir => {}
                Component::ParentDir if parents > 0 => parents -= 1,
                _ => return Err(ErrorKind::InvalidInput.into()),
            }
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, dest)?;
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(target, dest)?;
        self.failed = false;
        Ok(())
    }

    /// Publishes a fresh directory, then atomically switches the pointer.
    ///
    /// # Errors
    ///
    /// Fails on a name collision, previous write failure, or failure to flush, rename or switch the
    /// record.
    pub fn publish(mut self, name: &str) -> io::Result<()> {
        check_name(name)?;
        self.check_writable()?;
        self.index.flush()?;
        drop(self.index);
        let dest = self.store.snapshots().join(name);
        if dest.try_exists()? {
            // A crash after rename can leave an unreferenced directory with this name.
            let current = self.store.read_current()?;
            if current.as_ref().is_some_and(|s| s.path() == dest)
                || !dest.symlink_metadata()?.is_dir()
                || !unused(&dest)?
            {
                return Err(io_err(
                    ErrorKind::AlreadyExists,
                    "snapshot already exists:",
                    &dest,
                ));
            }
            fs::remove_dir_all(&dest)?;
        }
        fs::rename(self.dir.path(), &dest).map_err(at("failed to publish snapshot", &dest))?;
        let _ = self.dir.keep();
        let record = self.store.record();
        if let Err(e) = maa_fs::atomic::write(&record, name) {
            let _ = fs::remove_dir_all(&dest);
            return Err(at("failed to update", &record)(e));
        }
        if let Err(e) = self.store.collect(Some(&dest)) {
            warn!("Failed to collect obsolete snapshots: {e}");
        }
        Ok(())
    }

    fn start_entry(&mut self) -> io::Result<()> {
        self.check_writable()?;
        // A partial file or index record must never become visible, even if
        // the caller handles a write error and still tries to publish.
        self.failed = true;
        Ok(())
    }

    fn check_writable(&self) -> io::Result<()> {
        if self.failed {
            return Err(io::Error::other("a previous snapshot write failed"));
        }
        Ok(())
    }

    fn destination(&self, path: &Path) -> io::Result<PathBuf> {
        if !index::relative(path) {
            return Err(ErrorKind::InvalidInput.into());
        }
        let mut dest = self.path().to_owned();
        let mut components = path.components().peekable();
        while let Some(part) = components.next() {
            dest.push(part);
            if components.peek().is_some() {
                match dest.symlink_metadata() {
                    Ok(m) if m.is_dir() => {}
                    Ok(_) => return Err(ErrorKind::NotADirectory.into()),
                    Err(e) if e.kind() == ErrorKind::NotFound => fs::create_dir(&dest)?,
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(dest)
    }
}

fn remove_record(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn visit_dirs(
    root: &Path,
    skip: Option<&Path>,
    mut visit: impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<()> {
    match root.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(ErrorKind::NotADirectory.into()),
        Err(e) => return Err(e),
    }
    for entry in root.read_dir()? {
        let entry = entry?;
        let path = entry.path();
        if Some(path.as_path()) != skip && entry.file_type()?.is_dir() {
            visit(&path)?;
        }
    }
    Ok(())
}

fn check_name(name: &str) -> io::Result<()> {
    if Path::new(name).file_name() != Some(name.as_ref())
        || name.contains(['/', '\\', '\0'])
        || name.starts_with(".tmp-")
    {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!("invalid snapshot directory name {name:?}"),
        ));
    }
    Ok(())
}

/// The store lock blocks new readers. Close the file before removing the directory on Windows.
fn unused(path: &Path) -> io::Result<bool> {
    let file = match File::options().write(true).open(path.join(USAGE_LOCK)) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(e),
    };
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

fn at<'a>(action: &'a str, path: &'a Path) -> impl FnOnce(io::Error) -> io::Error + 'a {
    move |error| {
        io::Error::new(
            error.kind(),
            format!("{action} {}: {error}", path.display()),
        )
    }
}

fn io_err(kind: ErrorKind, action: &str, path: &Path) -> io::Error {
    io::Error::new(kind, format!("{action} {}", path.display()))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests;
