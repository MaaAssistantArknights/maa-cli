use maa_worker::Rejected;

use crate::RunId;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// An error returned when a request to the daemon is refused.
///
/// Errors that occur during a run are part of its [`RunInfo`](crate::RunInfo) instead.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    InvalidSpec(String),
    #[error("this version of MaaCore or its resources has been removed")]
    VersionRemoved,
    #[error("the device is used by another run or program")]
    Busy,
    #[error(transparent)]
    Device(maa_executor::Error),
    #[error("there is no run {0}")]
    NotFound(RunId),
    #[error("{0}")]
    RestartRefused(&'static str),
    #[error("the daemon is restarting")]
    Restarting,
    #[error("the daemon is shutting down")]
    ShuttingDown,
}

impl From<maa_executor::Error> for Error {
    fn from(error: maa_executor::Error) -> Self {
        match error {
            maa_executor::Error::InUse => Self::Busy,
            error => Self::Device(error),
        }
    }
}

impl From<Rejected> for Error {
    fn from(error: Rejected) -> Self {
        match error {
            Rejected::VersionRemoved => Self::VersionRemoved,
            error => Self::Device(maa_worker::Error::from(error).into()),
        }
    }
}
