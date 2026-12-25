#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Versions of a directory that stay on disk while they are in use.
//!
//! A [`Store`] keeps every version in a directory of its own and records which one is current. An
//! update writes a new version, makes it the current one and removes the versions that nobody uses
//! any more. It never changes files that another process is reading.

use std::{
    fs::{self, File, TryLockError},
    io::{self, ErrorKind},
    marker::PhantomData,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use log::{info, warn};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// The file in every version that its readers lock.
const USAGE_LOCK: &str = "usage.lock";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Failed to access {}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("Invalid record of the current version in {}", path.display())]
    Record {
        path: PathBuf,
        source: serde_json::Error,
    },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

fn at(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Error {
    let path = path.into();
    |source| Error::Io { path, source }
}

/// The content of `current.json`.
#[derive(Serialize, Deserialize)]
struct Record<T> {
    directory: String,
    info: T,
}

/// A version that stays on disk until this is dropped or the process ends.
pub struct Snapshot {
    path: PathBuf,
    _lock: File,
}

impl Snapshot {
    /// Returns the directory of the version.
    ///
    /// Its files must not be edited in place, because other versions may share them.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the file that is locked to keep the version on disk.
    ///
    /// Another process can lock it as well, so that the version outlives this one. It must take a
    /// shared lock before this is dropped.
    pub fn lock_path(&self) -> PathBuf {
        self.path.join(USAGE_LOCK)
    }
}

/// The versions of a directory, with information of type `T` about the current one.
pub struct Store<T> {
    root: PathBuf,
    _info: PhantomData<fn() -> T>,
}

impl<T: Serialize + DeserializeOwned> Store<T> {
    /// Creates a store that keeps its files under `root`, without accessing them.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            _info: PhantomData,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn record_path(&self) -> PathBuf {
        self.root.join("current.json")
    }

    fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }

    fn record(&self) -> Result<Option<Record<T>>> {
        let path = self.record_path();
        match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|source| Error::Record { path, source }),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(at(path)(e)),
        }
    }

    /// Returns the current version and keeps it on disk.
    ///
    /// Returns `None` if no version was published, or if its directory was deleted by hand.
    pub fn current(&self) -> Result<Option<(T, Snapshot)>> {
        let mut record = self.record()?;
        while let Some(Record { directory, info }) = record {
            let path = self.versions().join(&directory);
            let lock = File::open(path.join(USAGE_LOCK))
                .and_then(|lock| lock.lock_shared().map(|()| lock));
            // An update may have replaced and removed the version before it was locked.
            record = self.record()?;
            if record.as_ref().is_some_and(|r| r.directory == directory) {
                return match lock {
                    Ok(_lock) => Ok(Some((info, Snapshot { path, _lock }))),
                    Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(at(path)(e)),
                };
            }
        }
        Ok(None)
    }

    /// Returns the time since the current version was published or confirmed.
    ///
    /// Returns `None` if there is no current version or the clock was set back.
    pub fn age(&self) -> Option<Duration> {
        let modified = fs::metadata(self.record_path()).and_then(|m| m.modified());
        modified.ok()?.elapsed().ok()
    }

    /// Starts an update, after waiting until no other process is updating the store.
    pub fn lock(&self) -> Result<Writer<'_, T>> {
        let versions = self.versions();
        fs::create_dir_all(&versions).map_err(at(versions))?;
        let path = self.root.join("update.lock");
        let wait = || {
            let lock = File::options()
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path)?;
            match lock.try_lock() {
                Err(TryLockError::WouldBlock) => {
                    info!("Waiting for another update to finish...");
                    lock.lock()?;
                }
                result => result?,
            }
            Ok(lock)
        };
        Ok(Writer {
            _lock: wait().map_err(at(&path))?,
            store: self,
        })
    }
}

/// The exclusive right to update a [`Store`].
pub struct Writer<'a, T> {
    store: &'a Store<T>,
    _lock: File,
}

/// A version that is not published yet and is deleted when this is dropped.
pub struct Staging(tempfile::TempDir);

impl Staging {
    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

impl<T: Serialize + DeserializeOwned> Writer<'_, T> {
    /// Returns the current version and its directory, which exists until a new one is published.
    pub fn current(&self) -> Result<Option<(T, PathBuf)>> {
        let Some(Record { directory, info }) = self.store.record()? else {
            return Ok(None);
        };
        let path = self.store.versions().join(directory);
        Ok(path.is_dir().then_some((info, path)))
    }

    /// Creates the directory of a new version.
    pub fn stage(&self) -> Result<Staging> {
        let versions = self.store.versions();
        let staging = tempfile::Builder::new()
            .prefix("")
            .tempdir_in(&versions)
            .map_err(at(versions))?;
        let lock = staging.path().join(USAGE_LOCK);
        File::create(&lock).map_err(at(lock))?;
        Ok(Staging(staging))
    }

    /// Makes `staging` the current version and removes the versions that are not in use.
    pub fn publish(self, staging: Staging, info: T) -> Result<()> {
        let name = staging.path().file_name().unwrap_or_default();
        let record = Record {
            directory: name.to_string_lossy().into_owned(),
            info,
        };
        let path = self.store.record_path();
        serde_json::to_vec(&record)
            .map_err(io::Error::from)
            .and_then(|record| maa_atomic_fs::write(&path, record))
            .map_err(at(path))?;
        // From now on the directory must outlive this process.
        let _ = staging.0.keep();
        self.collect(&record.directory)
    }

    /// Records that the current version is up to date and removes the versions that are not in
    /// use.
    pub fn confirm(self) -> Result<()> {
        let Some(record) = self.store.record()? else {
            return Ok(());
        };
        let path = self.store.record_path();
        File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(SystemTime::now()))
            .map_err(at(path))?;
        self.collect(&record.directory)
    }

    fn collect(&self, current: &str) -> Result<()> {
        let versions = self.store.versions();
        for entry in fs::read_dir(&versions).map_err(at(&versions))? {
            let entry = entry.map_err(at(&versions))?;
            if entry.file_name() == current {
                continue;
            }
            let path = entry.path();
            // Without the file, the version was never published or its removal was interrupted.
            // The lock is released before the removal, because Windows may refuse to delete an open
            // file. A process that still finds the version then notices that it is not current.
            let in_use =
                File::open(path.join(USAGE_LOCK)).is_ok_and(|lock| lock.try_lock().is_err());
            if !in_use && let Err(e) = fs::remove_dir_all(&path) {
                warn!("Failed to remove {}: {e}", path.display());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
        sync::mpsc,
        thread,
    };

    use super::*;

    fn publish(store: &Store<String>, name: &str) {
        let writer = store.lock().unwrap();
        let staging = writer.stage().unwrap();
        fs::write(staging.path().join("name"), name).unwrap();
        writer.publish(staging, name.to_owned()).unwrap();
    }

    fn name(snapshot: &Snapshot) -> String {
        fs::read_to_string(snapshot.path().join("name")).unwrap()
    }

    fn count_versions(store: &Store<String>) -> usize {
        fs::read_dir(store.versions()).unwrap().count()
    }

    #[test]
    fn versions_stay_on_disk_while_they_are_in_use() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        assert!(store.current().unwrap().is_none());

        publish(&store, "v1");
        let (info, v1) = store.current().unwrap().unwrap();
        assert_eq!((info.as_str(), name(&v1).as_str()), ("v1", "v1"));

        publish(&store, "v2");
        assert_eq!(name(&store.current().unwrap().unwrap().1), "v2");
        assert_eq!(name(&v1), "v1");

        // An update that finds nothing new removes the old version as well.
        drop(v1);
        store.lock().unwrap().confirm().unwrap();
        assert_eq!(count_versions(&store), 1);
        assert_eq!(name(&store.current().unwrap().unwrap().1), "v2");
    }

    #[test]
    fn versions_stay_on_disk_while_another_process_uses_them() {
        const ENV: &str = "MAA_TEST_SNAPSHOT_STORE";
        if let Some(root) = std::env::var_os(ENV) {
            let (_, snapshot) = Store::<String>::new(root).current().unwrap().unwrap();
            println!("ready");
            io::stdin().read_line(&mut String::new()).unwrap();
            assert_eq!(name(&snapshot), "v1");
            return;
        }

        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        publish(&store, "v1");
        let mut reader = Command::new(std::env::current_exe().unwrap())
            .args([
                "tests::versions_stay_on_disk_while_another_process_uses_them",
                "--exact",
                "--nocapture",
            ])
            .env(ENV, store.root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(reader.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap().contains("ready")));

        publish(&store, "v2");
        assert_eq!(count_versions(&store), 2);
        reader.stdin.take().unwrap().write_all(b"\n").unwrap();
        assert!(reader.wait().unwrap().success());
        store.lock().unwrap().confirm().unwrap();
        assert_eq!(count_versions(&store), 1);
    }

    #[test]
    fn unpublished_versions_are_never_current() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        publish(&store, "v1");

        let writer = store.lock().unwrap();
        drop(writer.stage().unwrap());
        assert_eq!(count_versions(&store), 1);
        // The process was killed during an update.
        let _ = writer.stage().unwrap().0.keep();
        fs::create_dir(store.versions().join("empty")).unwrap();
        drop(writer);
        assert_eq!(name(&store.current().unwrap().unwrap().1), "v1");
        store.lock().unwrap().confirm().unwrap();
        assert_eq!(count_versions(&store), 1);
    }

    #[test]
    fn a_deleted_version_can_be_installed_again() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        publish(&store, "v1");
        fs::remove_dir_all(store.versions()).unwrap();
        assert!(store.current().unwrap().is_none());
        assert!(store.lock().unwrap().current().unwrap().is_none());
        publish(&store, "v2");
        assert_eq!(name(&store.current().unwrap().unwrap().1), "v2");
    }

    #[test]
    fn confirming_resets_the_age() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        assert!(store.age().is_none());
        publish(&store, "v1");
        let hour = Duration::from_secs(3600);
        File::options()
            .write(true)
            .open(store.record_path())
            .unwrap()
            .set_modified(SystemTime::now() - hour)
            .unwrap();
        assert!(store.age().unwrap() >= hour);
        store.lock().unwrap().confirm().unwrap();
        assert!(store.age().unwrap() < hour);
    }

    #[test]
    fn updates_wait_for_each_other() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        publish(&store, "v1");
        let writer = store.lock().unwrap();
        let (sender, receiver) = mpsc::channel();
        thread::scope(|scope| {
            scope.spawn(|| {
                publish(&store, "v3");
                sender.send(()).unwrap();
            });
            assert!(receiver.recv_timeout(Duration::from_millis(50)).is_err());
            let staging = writer.stage().unwrap();
            writer.publish(staging, "v2".to_owned()).unwrap();
        });
        assert_eq!(store.current().unwrap().unwrap().0, "v3");
    }
}
