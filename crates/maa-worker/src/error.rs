use std::{io, path::PathBuf, process::ExitStatus, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// An error returned by the operations of a [`Worker`](crate::Worker).
#[derive(Clone, Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Rejected(#[from] Rejected),
    #[error(transparent)]
    Lost(#[from] Lost),
}

/// An error after which the worker can still be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum Rejected {
    #[error("MaaCore is still running a task")]
    Busy,
    #[error("The device is not connected")]
    NotConnected,
    #[error(
        "This version of MaaCore or its resources was removed after an update, please try again"
    )]
    VersionRemoved,
    #[error("MaaCore did not accept the parameters of task {}", .index + 1)]
    InvalidTask { index: usize },
    #[error("Failed to connect to the device: {0}")]
    ConnectFailed(String),
    #[error("Failed to take a screenshot")]
    ScreenshotFailed,
    #[error("The position is outside of the screenshot, which has 1280 × 720 pixels")]
    OutsideFrame,
    #[error("Failed to click")]
    ClickFailed,
    #[error("Failed to lock {}: {message}", .path.display())]
    Lock { path: PathBuf, message: String },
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

/// An error after which the worker must be replaced. Every later operation returns the same error.
#[derive(Clone, Debug, thiserror::Error)]
pub enum Lost {
    #[error("Failed to start the MaaCore process")]
    Spawn(#[source] Arc<io::Error>),
    #[error(
        "The MaaCore process uses protocol {found}, expected {expected}. \
         maa-cli was updated while it was running, please restart it"
    )]
    ProtocolMismatch { expected: u32, found: u32 },
    #[error("The MaaCore process did not answer within {0:?}")]
    Timeout(Duration),
    #[error("The MaaCore process has ended: {0}")]
    Exited(ExitStatus),
    #[error("Failed to communicate with the MaaCore process")]
    Io(#[source] Arc<io::Error>),
    #[error("An earlier operation of the MaaCore process was abandoned")]
    Abandoned,
}

impl From<io::Error> for Lost {
    fn from(error: io::Error) -> Self {
        Self::Io(Arc::new(error))
    }
}
