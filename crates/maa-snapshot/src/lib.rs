//! Versions of a directory that stay on disk while they are in use.
//!
//! A [Store] publishes each version in a directory of its own and then replaces the pointer to the
//! current one. A [Snapshot] keeps its version on disk until it is dropped or the process ends, so
//! that an update never changes files that are being read.

use std::{
    fs::{self, File, TryLockError},
    io::{self, ErrorKind},
    marker::PhantomData,
    path::{Path, PathBuf},
    time::Duration,
};

use log::warn;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

const LOCK: &str = "usage.lock";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(&'static str, #[source] io::Error),
    #[error("Invalid snapshot store: {0}")]
    Invalid(&'static str),
    #[error("Invalid snapshot pointer")]
    Pointer(#[from] serde_json::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

trait Context<T> {
    fn context(self, action: &'static str) -> Result<T>;
}

impl<T> Context<T> for io::Result<T> {
    fn context(self, action: &'static str) -> Result<T> {
        self.map_err(|e| Error::Io(action, e))
    }
}

fn ensure(valid: bool, reason: &'static str) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(Error::Invalid(reason))
    }
}

/// The published version and what the caller recorded about it.
#[derive(Serialize, Deserialize)]
pub struct Published<T> {
    snapshot: String,
    #[serde(flatten)]
    pub info: T,
}

impl<T> Published<T> {
    pub fn name(&self) -> &str {
        &self.snapshot
    }
}

/// One version of the directory. It stays on disk until the last reader drops its handle.
pub struct Snapshot {
    path: PathBuf,
    _usage: File,
}

impl Snapshot {
    /// Keep this handle alive while using the directory. Never edit its files in place, other
    /// versions may share them.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Another process keeps the version on disk with a shared lock on this file. It must take the
    /// lock while this handle is alive.
    pub fn lock_path(&self) -> PathBuf {
        self.path.join(LOCK)
    }
}

/// The versions under one directory and the pointer to the current one.
pub struct Store<T> {
    root: PathBuf,
    _info: PhantomData<fn() -> T>,
}

/// The exclusive right to publish and remove versions.
pub struct Writer<'a, T> {
    store: &'a Store<T>,
    lock: File,
}

impl<T> Drop for Writer<'_, T> {
    fn drop(&mut self) {
        // A forked child may briefly retain a duplicate descriptor.
        let _ = self.lock.unlock();
    }
}

/// A version that is not published yet. It is removed when dropped.
pub struct Staging(tempfile::TempDir);

impl Staging {
    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

fn snapshot_name(name: &str) -> bool {
    name.strip_prefix("snapshot-")
        .is_some_and(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}

impl<T> Store<T> {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            _info: PhantomData,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn pointer(&self) -> PathBuf {
        self.root.join("current.json")
    }

    fn snapshots(&self) -> Result<PathBuf> {
        let dir = self.root.join("snapshots");
        ensure(
            !self.root.is_symlink() && !dir.is_symlink(),
            "its directory is a symlink",
        )?;
        Ok(dir)
    }

    /// Whether the current version was published or confirmed within `interval`.
    pub fn fresh(&self, interval: Duration) -> bool {
        !interval.is_zero()
            && fs::metadata(self.pointer())
                .and_then(|m| m.modified())
                .is_ok_and(|time| time.elapsed().is_ok_and(|age| age < interval))
    }

    /// Returns `None` while another writer is active.
    pub fn writer(&self) -> Result<Option<Writer<'_, T>>> {
        fs::create_dir_all(&self.root).context("Cannot create snapshot store")?;
        ensure(!self.root.is_symlink(), "its directory is a symlink")?;
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.root.join("update.lock"))
            .context("Cannot open snapshot store lock")?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Writer { store: self, lock })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e).context("Cannot lock snapshot store"),
        }
    }

    fn pin(&self, name: &str) -> Result<Snapshot> {
        let path = self.snapshots()?.join(name);
        ensure(!path.is_symlink(), "the snapshot is a symlink")?;
        let usage = File::open(path.join(LOCK)).context("Cannot open snapshot lock")?;
        usage.lock_shared().context("Cannot lock snapshot")?;
        Ok(Snapshot {
            path,
            _usage: usage,
        })
    }
}

impl<T: DeserializeOwned> Store<T> {
    pub fn current(&self) -> Result<Option<Published<T>>> {
        let path = self.pointer();
        ensure(!path.is_symlink(), "the pointer is a symlink")?;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err).context("Cannot read snapshot pointer"),
        };
        let published: Published<T> = serde_json::from_slice(&bytes)?;
        ensure(
            snapshot_name(&published.snapshot),
            "the pointer names no snapshot",
        )?;
        Ok(Some(published))
    }

    /// Keep the current version on disk.
    pub fn acquire(&self) -> Result<Option<Snapshot>> {
        Ok(self.read()?.map(|(_, snapshot)| snapshot))
    }

    pub fn read(&self) -> Result<Option<(Published<T>, Snapshot)>> {
        while let Some(current) = self.current()? {
            let pinned = self.pin(&current.snapshot);
            // GC can retire a directory between reading the pointer and locking it.
            // An open handle can even outlive the directory on Unix.
            if self
                .current()?
                .is_some_and(|next| next.snapshot == current.snapshot)
            {
                return Ok(Some((current, pinned?)));
            }
        }
        Ok(None)
    }
}

impl<T: Serialize + DeserializeOwned> Writer<'_, T> {
    pub fn stage(&self) -> Result<Staging> {
        let dir = self.store.snapshots()?;
        fs::create_dir_all(&dir).context("Cannot create snapshot store")?;
        let tmp = tempfile::Builder::new()
            .prefix("snapshot-")
            .rand_bytes(16)
            .tempdir_in(dir)
            .context("Cannot create snapshot")?;
        File::create_new(tmp.path().join(LOCK)).context("Cannot create snapshot lock")?;
        Ok(Staging(tmp))
    }

    /// Make a complete version the current one.
    pub fn publish(&self, staging: Staging, info: T) -> Result<()> {
        let name = staging.path().file_name().and_then(|s| s.to_str());
        let name = name.filter(|name| snapshot_name(name));
        let snapshot = name
            .ok_or(Error::Invalid("the snapshot has an unexpected name"))?
            .to_owned();
        let dir = staging.0.keep();
        if let Err(e) = self.record(&Published { snapshot, info }) {
            // Unpublished directories are also reclaimed after interrupted writes.
            let _ = fs::remove_dir_all(dir);
            return Err(e);
        }
        Ok(())
    }

    /// Replace what is recorded about the current version, which also makes it fresh.
    pub fn record(&self, published: &Published<T>) -> Result<()> {
        let path = self.store.pointer();
        ensure(!path.is_symlink(), "the pointer is a symlink")?;
        maa_atomic_fs::write(path, serde_json::to_vec(published)?)
            .context("Failed to publish the snapshot")
    }

    /// Remove the versions that are neither current nor in use.
    pub fn collect(&self) -> Result<()> {
        let current = self.store.current()?;
        let dir = self.store.snapshots()?;
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err).context("Cannot read snapshot store"),
        };
        for entry in entries {
            let entry = entry.context("Cannot read snapshot store")?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !entry.file_type().is_ok_and(|kind| kind.is_dir())
                || current.as_ref().is_some_and(|c| c.snapshot == name)
            {
                continue;
            }
            let result = if snapshot_name(name) {
                retire(&entry.path(), &dir.join(format!("retired-{name}")))
            } else if name.strip_prefix("retired-").is_some_and(snapshot_name) {
                fs::remove_dir_all(entry.path())
            } else {
                continue;
            };
            if let Err(e) = result {
                warn!("Could not remove {name}: {e}");
            }
        }
        Ok(())
    }
}

fn retire(path: &Path, retired: &Path) -> io::Result<()> {
    let lock = match File::options().read(true).write(true).open(path.join(LOCK)) {
        Ok(lock) => lock,
        // A crash before the first file was created can leave an empty directory.
        Err(e) if e.kind() == ErrorKind::NotFound => return fs::remove_dir(path),
        Err(e) => return Err(e),
    };
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(()),
        Err(TryLockError::Error(e)) => return Err(e),
    }
    // The writer lock prevents reactivation. Late readers must recheck current.json.
    // Windows may reject a directory rename while a child file is open.
    drop(lock);
    fs::rename(path, retired)?;
    fs::remove_dir_all(retired)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
    };

    use super::*;

    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    #[derive(Serialize, Deserialize)]
    struct Info {
        version: String,
    }

    fn publish(writer: &Writer<'_, Info>, value: &str) -> TestResult {
        let staging = writer.stage()?;
        fs::write(staging.path().join(value), value)?;
        Ok(writer.publish(staging, Info {
            version: value.to_owned(),
        })?)
    }

    #[test]
    fn lifetime_across_processes() -> TestResult {
        const ENV: &str = "MAA_TEST_PINNED_STORE";
        if let Some(root) = std::env::var_os(ENV) {
            let store = Store::<Info>::new(root.into());
            let snapshot = store.acquire()?.ok_or("No published version")?;
            println!("pinned");
            std::io::stdout().flush()?;
            std::io::stdin().read_line(&mut String::new())?;
            assert_eq!(fs::read(snapshot.path().join("old"))?, b"old");
            return Ok(());
        }
        let tmp = tempfile::tempdir()?;
        let store = Store::<Info>::new(tmp.path().to_owned());
        let writer = store.writer()?.ok_or("writer")?;
        publish(&writer, "old")?;
        let local = store.acquire()?.ok_or("first version")?;
        let previous = local.path().to_owned();
        let mut reader = Command::new(std::env::current_exe()?)
            .args(["--exact", "tests::lifetime_across_processes", "--nocapture"])
            .env(ENV, &store.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut out = BufReader::new(reader.stdout.take().ok_or("child stdout")?);
        let mut line = String::new();
        while !line.contains("pinned") {
            assert!(
                out.read_line(&mut line)? > 0,
                "Child did not acquire a snapshot"
            );
        }
        publish(&writer, "new")?;
        drop(local);
        writer.collect()?;
        assert!(previous.exists());
        let new = store.acquire()?.ok_or("new version")?;
        assert_eq!(store.current()?.ok_or("new version")?.info.version, "new");
        assert!(!new.path().join("old").exists());
        assert!(new.path().join("new").is_file());
        drop(reader.stdin.take());
        assert!(reader.wait()?.success());
        writer.collect()?;
        assert!(!previous.exists());
        assert!(new.path().exists());
        Ok(())
    }

    #[test]
    fn interrupted_update_is_never_selected_and_is_reclaimed() -> TestResult {
        let tmp = tempfile::tempdir()?;
        let store = Store::<Info>::new(tmp.path().to_owned());
        let writer = store.writer()?.ok_or("writer")?;
        assert!(store.writer()?.is_none());
        let inherited = writer.lock.try_clone()?;
        publish(&writer, "old")?;
        let interrupted = writer.stage()?.0.keep();
        let unknown = store.snapshots()?.join("unmanaged");
        fs::create_dir(&unknown)?;
        let current = store.acquire()?.ok_or("version")?;
        assert!(current.path().join("old").is_file());
        drop(writer);
        let writer = store.writer()?.ok_or("writer after unlock")?;
        drop(inherited);
        writer.collect()?;
        assert!(!interrupted.exists());
        assert!(unknown.exists());
        assert!(current.path().exists());
        assert!(store.fresh(Duration::from_secs(600)));
        assert!(!store.fresh(Duration::ZERO));
        Ok(())
    }

    #[test]
    fn corrupt_pointer_blocks_reads_and_collection() -> TestResult {
        let tmp = tempfile::tempdir()?;
        let store = Store::<Info>::new(tmp.path().to_owned());
        let writer = store.writer()?.ok_or("writer")?;
        publish(&writer, "old")?;
        let mut installed = store.current()?.ok_or("version")?;
        let previous = store.snapshots()?.join(&installed.snapshot);
        installed.snapshot = "../outside".into();
        fs::write(store.pointer(), serde_json::to_vec(&installed)?)?;
        assert!(store.acquire().is_err());
        assert!(writer.collect().is_err());
        assert!(previous.exists());
        Ok(())
    }
}
