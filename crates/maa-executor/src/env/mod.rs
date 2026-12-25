//! What the game runs in: a Waydroid session, or PlayCover, which is the game itself.
//!
//! This keeps no state. Every operation asks the system, so it also sees what other programs and
//! the user have done. Dropping the future of an operation cancels it, but undoes nothing.

mod playcover;
mod process;
mod waydroid;

use std::{io, process::ExitStatus, time::Duration};

use tokio::time::timeout;

#[cfg(all(test, unix))]
pub(crate) use self::waydroid::tests::fake::{Fake as FakeWaydroid, START as START_WAYDROID};
use self::{playcover::PlayCover, waydroid::Waydroid};
use crate::{DeviceSpec, Env};

const START_LIMIT: Duration = Duration::from_secs(60);
const STOP_LIMIT: Duration = Duration::from_secs(30);
const QUERY_LIMIT: Duration = Duration::from_secs(10);

pub(crate) enum Environment {
    /// The user takes care of the environment, which is assumed to be running.
    Manual {
        address: String,
    },
    Waydroid(Waydroid),
    PlayCover(PlayCover),
}

/// An error returned when the environment is started, stopped or queried.
#[derive(Debug, thiserror::Error)]
pub enum EnvError {
    #[error("{0} is not running")]
    NotRunning(String),
    #[error("timed out after {limit:?} waiting for {what}")]
    TimedOut { what: String, limit: Duration },
    #[error("{0}")]
    Unsupported(String),
    #[error(
        "`{command}` failed ({status}): {}",
        if .output.is_empty() { "no output" } else { .output }
    )]
    Failed {
        command: String,
        status: ExitStatus,
        output: String,
    },
    #[error("failed to run `{command}`: {source}")]
    Run { command: String, source: io::Error },
    #[error("unexpected output of `waydroid status`: {0}")]
    UnexpectedStatus(String),
    #[error("adb cannot use the Waydroid device {address}: {reason}")]
    Adb {
        address: String,
        reason: &'static str,
    },
}

type Result<T, E = EnvError> = std::result::Result<T, E>;

impl Environment {
    pub fn new(spec: &DeviceSpec) -> Result<Self> {
        let address = spec.connection.address.clone();
        Ok(match spec.env {
            None => Self::Manual { address },
            Some(Env::Waydroid) if !cfg!(target_os = "linux") => {
                return Err(EnvError::Unsupported(
                    "Waydroid is only available on Linux".to_owned(),
                ));
            }
            Some(Env::Waydroid) => Self::Waydroid(Waydroid {
                programs: process::system(),
                adb: spec.connection.adb_path.clone(),
            }),
            Some(Env::PlayCover) => Self::PlayCover(PlayCover {
                programs: process::system(),
                address,
                client_type: spec.connection.client_type,
            }),
        })
    }

    /// Waits until the environment has finished starting, and returns the address of the device.
    ///
    /// The environment is started if it is not running and `start` is true.
    ///
    /// `started` tells whether this call has started it, even if it fails or is cancelled later on.
    /// It stays false for a Waydroid session that only had to be unfrozen or still had to boot.
    ///
    /// # Errors
    ///
    /// Returns [`EnvError::NotRunning`] if the environment is not running and `start` is false.
    pub async fn ensure_running(&self, start: bool, started: &mut bool) -> Result<String> {
        *started = false;
        match self {
            Self::Manual { address } => Ok(address.clone()),
            Self::Waydroid(waydroid) => waydroid.ensure_running(start, started, START_LIMIT).await,
            Self::PlayCover(game) => {
                game.ensure_running(start, started, START_LIMIT).await?;
                Ok(game.address.clone())
            }
        }
    }

    /// Returns whether the environment is running.
    ///
    /// This does not mean that MaaCore can connect: a Waydroid session also runs while its
    /// container is frozen or still boots.
    pub async fn is_running(&self) -> Result<bool> {
        match self {
            Self::Manual { .. } => Ok(true),
            Self::Waydroid(waydroid) => {
                limited(QUERY_LIMIT, "`waydroid status`", waydroid.is_running()).await
            }
            Self::PlayCover(game) => Ok(game.is_running().await),
        }
    }

    /// Returns whether [`stop`](Self::stop) is supported.
    pub fn can_stop(&self) -> bool {
        matches!(self, Self::Waydroid(_))
    }

    /// Stops the environment. Succeeds if it is not running.
    pub async fn stop(&self) -> Result<()> {
        match self {
            Self::Manual { .. } => Err(EnvError::Unsupported(
                "there is no environment to stop".to_owned(),
            )),
            Self::Waydroid(waydroid) => {
                limited(STOP_LIMIT, "the Waydroid session to stop", waydroid.stop()).await
            }
            Self::PlayCover(_) => Err(EnvError::Unsupported(
                "PlayCover has nothing to stop but the game itself".to_owned(),
            )),
        }
    }
}

async fn limited<T>(
    limit: Duration,
    what: &str,
    operation: impl Future<Output = Result<T>>,
) -> Result<T> {
    let result = timeout(limit, operation).await;
    result.unwrap_or_else(|_| {
        Err(EnvError::TimedOut {
            what: what.to_owned(),
            limit,
        })
    })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_types::{ClientType, TouchMode};
    use maa_worker::{Connection, CoreSpec};

    use super::*;

    fn spec(env: Option<Env>) -> DeviceSpec {
        DeviceSpec {
            core: CoreSpec {
                library: "".into(),
                ocr: None,
                resources: vec![],
                locks: vec![],
            },
            connection: Connection {
                adb_path: "adb".to_owned(),
                address: "127.0.0.1:1".to_owned(),
                config: "General".to_owned(),
                client_type: ClientType::Official,
                touch_mode: TouchMode::MaaTouch,
                adb_lite: false,
            },
            env,
        }
    }

    #[tokio::test]
    async fn user_manages_other_devices() {
        let device = Environment::new(&spec(None)).unwrap();
        for start in [true, false] {
            let mut started = true;
            let address = device.ensure_running(start, &mut started).await.unwrap();
            assert_eq!((address.as_str(), started), ("127.0.0.1:1", false));
        }
        assert!(device.is_running().await.unwrap());
        assert!(!device.can_stop());
        assert!(matches!(device.stop().await, Err(EnvError::Unsupported(_))));
    }

    #[tokio::test]
    async fn only_the_game_itself_can_be_stopped_in_playcover() {
        let game = Environment::new(&spec(Some(Env::PlayCover))).unwrap();
        assert!(!game.is_running().await.unwrap());
        assert!(!game.can_stop());
        assert!(matches!(game.stop().await, Err(EnvError::Unsupported(_))));
    }

    #[test]
    fn waydroid_needs_linux() {
        let waydroid = Environment::new(&spec(Some(Env::Waydroid)));
        assert_eq!(waydroid.is_ok(), cfg!(target_os = "linux"));
    }
}
