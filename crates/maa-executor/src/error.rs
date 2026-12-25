use std::io;

use crate::EnvError;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// An error returned when a device is opened or controlled.
///
/// Errors that occur during a run are part of its [`RunStatus`](crate::RunStatus) instead.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the device is used by another program")]
    InUse,
    #[error("the device is busy")]
    Busy,
    #[error("the run was interrupted")]
    Interrupted,
    #[error("invalid device: {0}")]
    InvalidSpec(&'static str),
    #[error("failed to lock the device: {0}")]
    Lock(#[source] io::Error),
    #[error(transparent)]
    Env(#[from] EnvError),
    #[error(transparent)]
    Worker(#[from] maa_worker::Error),
}

/// Returns the message of an error together with its causes, unless it already contains them.
pub(crate) fn describe(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        let cause = error.to_string();
        if !message.contains(&cause) {
            message = format!("{message}: {cause}");
        }
        source = error.source();
    }
    message
}
