use std::{
    fs::{File, TryLockError},
    io,
    path::{Path, PathBuf},
};

use crate::{CoreSpec, Rejected};

impl CoreSpec {
    /// Takes a shared lock on all [`locks`](Self::locks), so that the library and the resources
    /// are not removed until the returned files are dropped.
    ///
    /// # Errors
    ///
    /// - [`Rejected::VersionRemoved`]: A file is missing or locked by a program that is about to
    ///   remove it.
    /// - [`Rejected::Lock`]: A file could not be opened or locked.
    pub fn lock_shared(&self) -> Result<Vec<File>, Rejected> {
        let lock = |path: &PathBuf| {
            lock_shared(path)
                .map_err(|error| Rejected::Lock {
                    path: path.clone(),
                    message: error.to_string(),
                })?
                .ok_or(Rejected::VersionRemoved)
        };
        self.locks.iter().map(lock).collect()
    }
}

/// Holds a shared lock on all files until the process ends.
///
/// Programs started by MaaCore, such as the adb server, do not inherit the locks: the standard
/// library opens files so that they are closed on exec on Unix and not inherited on Windows.
pub(crate) fn hold_shared(core: &CoreSpec) -> Result<(), Rejected> {
    let files = core.lock_shared()?;
    // Dropping the files would unlock them, but the library is never unloaded. The system unlocks
    // them when the process ends.
    std::mem::forget(files);
    Ok(())
}

/// Locks a file for reading. Returns `None` if it is missing or locked by a process that is about
/// to delete it.
fn lock_shared(path: &Path) -> io::Result<Option<File>> {
    // Reading is enough, the file may belong to another user.
    let file = match File::open(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    match file.try_lock_shared() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}
