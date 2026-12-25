use std::{io, path::PathBuf, process::ExitStatus, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Clone, Debug, thiserror::Error)]
pub enum Error {
    /// The operation failed. The worker can still be used.
    #[error(transparent)]
    Rejected(#[from] Rejected),
    /// The worker cannot be used any more and must be replaced.
    #[error(transparent)]
    Lost(#[from] Lost),
}

/// Why the worker did not carry out an operation.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum Rejected {
    #[error("MaaCore is still running a task")]
    Busy,
    #[error("The device is not connected")]
    NotConnected,
    /// One of [`CoreSpec::locks`](crate::CoreSpec::locks) is missing or locked exclusively, which
    /// only happens when an old version is deleted.
    #[error(
        "This version of MaaCore or its resources was removed after an update, please try again"
    )]
    VersionRemoved,
    /// MaaCore did not accept the task at this position, which is always 0 for a single one. It
    /// does not return the reason, but sometimes explains it in a message.
    #[error("MaaCore did not accept the parameters of task {}", .index + 1)]
    InvalidTask { index: usize },
    /// The last problem that MaaCore reported, for example `ConnectFailed: ConfigNotFound`.
    #[error("Failed to connect to the device: {0}")]
    ConnectFailed(String),
    #[error("Failed to take a screenshot")]
    ScreenshotFailed,
    #[error("The position is outside of the screenshot, which has 1280 × 720 pixels")]
    OutsideFrame,
    #[error("Failed to click")]
    ClickFailed,
    /// One of [`CoreSpec::locks`](crate::CoreSpec::locks) cannot be opened or locked.
    #[error("Failed to lock {}: {message}", .path.display())]
    Lock { path: PathBuf, message: String },
    /// Any other error of MaaCore.
    #[error("{0}")]
    Core(String),
}

impl From<maa_core::Error> for Rejected {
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

/// Why a worker cannot be used any more.
#[derive(Clone, Debug, thiserror::Error)]
pub enum Lost {
    #[error("Failed to start the MaaCore process")]
    Spawn(#[source] Arc<io::Error>),
    /// The program was replaced by another version after this process had started.
    #[error(
        "The MaaCore process uses protocol {found}, expected {expected}. \
         maa-cli was updated while it was running, please restart it"
    )]
    ProtocolMismatch { expected: u32, found: u32 },
    #[error("The MaaCore process did not answer within {0:?}")]
    Timeout(Duration),
    /// The process has ended, for example because MaaCore crashed or
    /// [`Worker::kill`](crate::Worker::kill) was called.
    #[error("The MaaCore process has ended: {0}")]
    Exited(ExitStatus),
    #[error("Failed to communicate with the MaaCore process")]
    Io(#[source] Arc<io::Error>),
    /// The future of an earlier operation was dropped before it was ready.
    #[error("An earlier operation of the MaaCore process was abandoned")]
    Abandoned,
}

impl From<io::Error> for Lost {
    fn from(error: io::Error) -> Self {
        Self::Io(Arc::new(error))
    }
}
