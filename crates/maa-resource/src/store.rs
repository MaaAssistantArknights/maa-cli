use std::{
    fs::{self, File, TryLockError},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use log::warn;
use serde::{Deserialize, Serialize};

use super::{Revision, validate};

#[derive(Serialize, Deserialize)]
pub(super) struct Installed {
    pub snapshot: String,
    pub revision: Revision,
    pub resource_version: Option<String>,
}

/// The directory stays readable until the last reader drops its handle.
pub struct Snapshot {
    resource: PathBuf,
    _usage: Option<File>,
}

impl Snapshot {
    pub(super) fn legacy(resource: PathBuf) -> Self {
        Self {
            resource,
            _usage: None,
        }
    }

    /// Keep this handle alive while using the returned directory. Never edit its files in place.
    pub fn resource_dir(&self) -> &Path {
        &self.resource
    }
}

pub(super) struct Store {
    pub root: PathBuf,
}

pub(super) struct Writer<'a> {
    store: &'a Store,
    lock: File,
}

impl Drop for Writer<'_> {
    fn drop(&mut self) {
        // A forked child may briefly retain a duplicate descriptor.
        let _ = self.lock.unlock();
    }
}

fn snapshot_name(name: &str) -> bool {
    name.strip_prefix("snapshot-")
        .is_some_and(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}

impl Store {
    fn pointer(&self) -> PathBuf {
        self.root.join("current.json")
    }

    fn snapshots(&self) -> Result<PathBuf> {
        let dir = self.root.join("snapshots");
        ensure!(
            !self.root.is_symlink() && !dir.is_symlink(),
            "Invalid resource store directory"
        );
        Ok(dir)
    }

    pub fn current(&self) -> Result<Option<Installed>> {
        let path = self.pointer();
        ensure!(!path.is_symlink(), "Invalid resource snapshot pointer");
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err).context("Cannot read resource snapshot pointer"),
        };
        let installed: Installed =
            serde_json::from_slice(&bytes).context("Invalid resource snapshot metadata")?;
        ensure!(
            snapshot_name(&installed.snapshot),
            "Invalid resource snapshot name"
        );
        Ok(Some(installed))
    }

    pub fn fresh(&self, interval: Duration) -> bool {
        !interval.is_zero()
            && fs::metadata(self.pointer())
                .and_then(|m| m.modified())
                .is_ok_and(|time| time.elapsed().is_ok_and(|age| age < interval))
    }

    pub fn writer(&self) -> Result<Option<Writer<'_>>> {
        fs::create_dir_all(&self.root)?;
        ensure!(!self.root.is_symlink(), "Invalid resource store directory");
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.root.join("update.lock"))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Writer { store: self, lock })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e.into()),
        }
    }

    pub fn acquire(&self) -> Result<Option<Snapshot>> {
        Ok(self.read()?.map(|(_, snapshot)| snapshot))
    }

    pub fn read(&self) -> Result<Option<(Installed, Snapshot)>> {
        while let Some(current) = self.current()? {
            let pinned = self.pin(&current);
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

    fn pin(&self, current: &Installed) -> Result<Snapshot> {
        let path = self.snapshots()?.join(&current.snapshot);
        ensure!(!path.is_symlink(), "Invalid resource snapshot directory");
        let usage = File::open(path.join("usage.lock")).context("Cannot open snapshot lock")?;
        usage
            .lock_shared()
            .context("Cannot lock resource snapshot")?;
        let resource = path.join("resource");
        ensure!(
            resource.is_dir() && !resource.is_symlink(),
            "Missing resource snapshot"
        );
        Ok(Snapshot {
            resource,
            _usage: Some(usage),
        })
    }
}

impl Writer<'_> {
    pub fn stage(&self) -> Result<Staging> {
        let dir = self.store.snapshots()?;
        fs::create_dir_all(&dir)?;
        let tmp = tempfile::Builder::new()
            .prefix("snapshot-")
            .rand_bytes(16)
            .tempdir_in(dir)?;
        File::create_new(tmp.path().join("usage.lock"))?;
        let resource = tmp.path().join("resource");
        fs::create_dir(&resource)?;
        Ok(Staging { tmp, resource })
    }

    pub fn publish(&self, ready: Validated) -> Result<()> {
        let dir = ready.tmp.keep();
        if let Err(e) = self.record(&ready.installed) {
            // Unpublished directories are also reclaimed after interrupted writes.
            let _ = fs::remove_dir_all(dir);
            return Err(e);
        }
        Ok(())
    }

    pub fn record(&self, installed: &Installed) -> Result<()> {
        let path = self.store.pointer();
        ensure!(!path.is_symlink(), "Invalid resource snapshot pointer");
        maa_atomic_fs::write(path, serde_json::to_vec(installed)?)
            .context("Failed to publish the resource snapshot")
    }

    pub fn collect(&self) -> Result<()> {
        let current = self.store.current()?;
        let dir = self.store.snapshots()?;
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err.into()),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !entry.file_type()?.is_dir() || current.as_ref().is_some_and(|c| c.snapshot == name)
            {
                continue;
            }
            let result = if snapshot_name(name) {
                retire(&entry.path(), &dir.join(format!("retired-{name}")))
            } else if name.strip_prefix("retired-").is_some_and(snapshot_name) {
                fs::remove_dir_all(entry.path()).map_err(Into::into)
            } else {
                continue;
            };
            if let Err(e) = result {
                warn!("Could not remove {name}: {e:#}");
            }
        }
        Ok(())
    }
}

fn retire(path: &Path, retired: &Path) -> Result<()> {
    let lock = match File::options()
        .read(true)
        .write(true)
        .open(path.join("usage.lock"))
    {
        Ok(lock) => lock,
        // A crash before the first file was created can leave an empty directory.
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(fs::remove_dir(path)?),
        Err(e) => return Err(e.into()),
    };
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(()),
        Err(TryLockError::Error(e)) => return Err(e.into()),
    }
    // The writer lock prevents reactivation. Late readers must recheck current.json.
    // Windows may reject a directory rename while a child file is open.
    drop(lock);
    fs::rename(path, retired)?;
    fs::remove_dir_all(retired)?;
    Ok(())
}

pub(super) struct Staging {
    tmp: tempfile::TempDir,
    pub resource: PathBuf,
}

pub(super) struct Validated {
    tmp: tempfile::TempDir,
    installed: Installed,
}

impl Staging {
    pub fn validate(self, revision: Revision, full: bool) -> Result<Validated> {
        let resource_version = validate_resource(&self.resource, &revision, full)?;
        let snapshot = self
            .tmp
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .context("Invalid snapshot name")?
            .to_owned();
        ensure!(snapshot_name(&snapshot), "Invalid generated snapshot name");
        Ok(Validated {
            tmp: self.tmp,
            installed: Installed {
                snapshot,
                revision,
                resource_version,
            },
        })
    }
}

pub(super) fn validate_resource(
    resource: &Path,
    revision: &Revision,
    full: bool,
) -> Result<Option<String>> {
    if let Revision::MirrorChyan { version } = revision {
        validate::full(resource, version)?;
        return Ok(Some(version.clone()));
    }
    validate::git(resource, full)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
    };

    use super::*;

    fn publish(writer: &Writer<'_>, value: &str) -> Result<()> {
        let staging = writer.stage()?;
        fs::write(staging.resource.join(value), value)?;
        let revision = Revision::Git {
            commit: value.into(),
            tree: value.into(),
            branch: "main".into(),
        };
        writer.publish(staging.validate(revision, false)?)
    }

    #[test]
    fn lifetime_across_processes() -> Result<()> {
        const ENV: &str = "MAA_TEST_PINNED_STORE";
        if let Some(root) = std::env::var_os(ENV) {
            let store = Store { root: root.into() };
            let snapshot = store.acquire()?.context("No published version")?;
            println!("pinned");
            std::io::stdout().flush()?;
            std::io::stdin().read_line(&mut String::new())?;
            assert_eq!(fs::read(snapshot.resource_dir().join("old"))?, b"old");
            return Ok(());
        }
        let tmp = tempfile::tempdir()?;
        let store = Store {
            root: tmp.path().to_owned(),
        };
        let writer = store.writer()?.context("writer")?;
        publish(&writer, "old")?;
        let local = store.acquire()?.context("first version")?;
        let previous = local.resource_dir().to_owned();
        let mut reader = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "store::tests::lifetime_across_processes",
                "--nocapture",
            ])
            .env(ENV, &store.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut out = BufReader::new(reader.stdout.take().context("child stdout")?);
        let mut line = String::new();
        while !line.contains("pinned") {
            ensure!(
                out.read_line(&mut line)? > 0,
                "Child did not acquire a snapshot"
            );
        }
        publish(&writer, "new")?;
        drop(local);
        writer.collect()?;
        assert!(previous.exists());
        let new = store.acquire()?.context("new version")?;
        assert!(!new.resource_dir().join("old").exists());
        assert!(new.resource_dir().join("new").is_file());
        drop(reader.stdin.take());
        assert!(reader.wait()?.success());
        writer.collect()?;
        assert!(!previous.exists());
        assert!(new.resource_dir().exists());
        Ok(())
    }

    #[test]
    fn interrupted_update_is_never_selected_and_is_reclaimed() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store {
            root: tmp.path().to_owned(),
        };
        let writer = store.writer()?.context("writer")?;
        assert!(store.writer()?.is_none());
        let inherited = writer.lock.try_clone()?;
        publish(&writer, "old")?;
        let interrupted = writer.stage()?.tmp.keep();
        let unknown = store.snapshots()?.join("unmanaged");
        fs::create_dir(&unknown)?;
        let current = store.acquire()?.context("version")?;
        assert!(current.resource_dir().join("old").is_file());
        drop(writer);
        let writer = store.writer()?.context("writer after unlock")?;
        drop(inherited);
        writer.collect()?;
        assert!(!interrupted.exists());
        assert!(unknown.exists());
        assert!(current.resource_dir().exists());
        assert!(store.fresh(Duration::from_secs(600)));
        assert!(!store.fresh(Duration::ZERO));
        Ok(())
    }

    #[test]
    fn corrupt_pointer_blocks_reads_and_collection() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = Store {
            root: tmp.path().to_owned(),
        };
        let writer = store.writer()?.context("writer")?;
        publish(&writer, "old")?;
        let mut installed = store.current()?.context("version")?;
        let previous = store.snapshots()?.join(&installed.snapshot);
        installed.snapshot = "../outside".into();
        fs::write(store.pointer(), serde_json::to_vec(&installed)?)?;
        assert!(store.acquire().is_err());
        assert!(writer.collect().is_err());
        assert!(previous.exists());
        Ok(())
    }
}
