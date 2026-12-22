//! Locks on files, which tell other processes what is in use.
//!
//! The system releases a lock when the process that holds it ends, however it ends. Programs
//! started by that process, such as the adb server, do not keep it: the standard library opens
//! files so that they are closed on exec on Unix and not inherited on Windows.

use std::{
    fs::{File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use fs2::FileExt;

use crate::{CallError, Result};

/// The exclusive right to use a device, held until it is dropped or the process ends.
///
/// It only excludes those who lock the same path. The file is created if it is missing, its
/// directory is not. It must never be deleted: others could then lock a new file at the same path.
#[derive(Debug)]
pub struct DeviceLock(File);

impl DeviceLock {
    /// Returns `None` if the path is already locked, no matter whether by another process or by
    /// this one.
    pub fn try_acquire(path: impl AsRef<Path>) -> Result<Option<Self>> {
        Ok(Self::lock(path.as_ref())?)
    }

    pub(crate) fn lock(path: &Path) -> Result<Option<Self>, CallError> {
        let lock = || {
            let file = create(path)?;
            Ok(acquired(FileExt::try_lock_exclusive(&file))?.then(|| Self(file)))
        };
        lock().map_err(|error| failed(path, &error))
    }
}

impl Drop for DeviceLock {
    fn drop(&mut self) {
        // A forked child may briefly retain the file descriptor before exec.
        let _ = FileExt::unlock(&self.0);
    }
}

/// Lock all files for reading until the process exits.
pub(crate) fn hold_shared(paths: &[PathBuf]) -> Result<(), CallError> {
    let files = paths
        .iter()
        .map(|path| {
            try_lock_shared(path)
                .map_err(|error| failed(path, &error))?
                .ok_or(CallError::UpdateInProgress)
        })
        .collect::<Result<Vec<_>, _>>()?;
    // Never closed: MaaCore stays loaded until the very end of the process.
    std::mem::forget(files);
    Ok(())
}

fn try_lock_shared(path: &Path) -> io::Result<Option<File>> {
    // Reading is enough, the file may belong to another user.
    let file = match File::open(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => create(path)?,
        result => result?,
    };
    Ok(acquired(FileExt::try_lock_shared(&file))?.then_some(file))
}

fn create(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

fn acquired(result: io::Result<()>) -> io::Result<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

fn failed(path: &Path, error: &io::Error) -> CallError {
    CallError::Lock {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::Error;

    #[test]
    fn device_lock_is_exclusive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("device.lock");

        let lock = DeviceLock::try_acquire(&path).unwrap().unwrap();
        assert!(DeviceLock::try_acquire(&path).unwrap().is_none());
        assert!(
            DeviceLock::try_acquire(dir.path().join("other.lock"))
                .unwrap()
                .is_some()
        );

        drop(lock);
        assert!(DeviceLock::try_acquire(&path).unwrap().is_some());
    }

    #[test]
    fn missing_directory() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing/device.lock");
        assert!(matches!(
            DeviceLock::try_acquire(&missing),
            Err(Error::Call(CallError::Lock { path, .. })) if path == missing
        ));
        assert!(matches!(
            hold_shared(std::slice::from_ref(&missing)),
            Err(CallError::Lock { path, .. }) if path == missing
        ));
    }
}
