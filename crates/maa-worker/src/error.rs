use std::{io, path::PathBuf, process::ExitStatus, time::Duration};

use serde::{Deserialize, Serialize};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The worker refused the call or MaaCore failed. The worker can still be used.
    #[error(transparent)]
    Call(#[from] CallError),
    #[error("Failed to start the MaaCore worker")]
    Spawn(#[source] io::Error),
    /// The program was replaced by another version after this process had started.
    #[error(
        "The MaaCore worker uses protocol {found}, expected {expected}. \
         maa-cli was updated while `maa serve` was running, please restart `maa serve`"
    )]
    ProtocolMismatch { expected: u32, found: u32 },
    /// The worker did not answer in time and was killed.
    #[error("The MaaCore worker did not answer within {0:?}")]
    Timeout(Duration),
    /// The worker is gone, for example because MaaCore crashed.
    #[error("The MaaCore worker exited unexpectedly: {0}")]
    Exited(ExitStatus),
    #[error("The MaaCore worker sent an unexpected message")]
    UnexpectedMessage,
    #[error("Failed to exchange messages with the MaaCore worker")]
    Io(#[source] io::Error),
}

/// An error reported by a worker that is still usable.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum CallError {
    /// Tasks are running, or were stopped but have not finished yet.
    #[error("MaaCore is still running tasks")]
    Busy,
    #[error("MaaCore is already loaded in this worker")]
    AlreadyLoaded,
    #[error("No MaaCore instance has been created")]
    NoInstance,
    /// Another process holds the exclusive lock on one of [`CoreSpec::locks`].
    ///
    /// [`CoreSpec::locks`]: crate::CoreSpec::locks
    #[error("MaaCore or its resources are being updated")]
    UpdateInProgress,
    #[error("The device is in use by another process")]
    DeviceInUse,
    #[error("This MaaCore worker already serves another device")]
    OtherDevice,
    /// A lock file cannot be opened or locked for any other reason than a conflict.
    #[error("Failed to lock {}: {message}", .path.display())]
    Lock { path: PathBuf, message: String },
    #[error("{0}")]
    Core(String),
}

impl From<maa_core::Error> for CallError {
    fn from(error: maa_core::Error) -> Self {
        let mut message = error.to_string();
        let mut source = std::error::Error::source(&error);
        while let Some(error) = source {
            message = format!("{message}: {error}");
            source = error.source();
        }
        Self::Core(message)
    }
}
