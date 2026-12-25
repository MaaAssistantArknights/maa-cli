use std::{
    fs::{File, TryLockError},
    io,
    path::{Path, PathBuf},
};

use crate::Rejected;

/// Holds a shared lock on all files until the process ends.
///
/// Programs started by MaaCore, such as the adb server, do not inherit the locks: the standard
/// library opens files so that they are closed on exec on Unix and not inherited on Windows.
pub(crate) fn hold_shared(paths: &[PathBuf]) -> Result<(), Rejected> {
    let files = paths
        .iter()
        .map(|path| {
            lock_shared(path)
                .map_err(|error| Rejected::Lock {
                    path: path.clone(),
                    message: error.to_string(),
                })?
                .ok_or(Rejected::VersionRemoved)
        })
        .collect::<Result<Vec<_>, _>>()?;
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
