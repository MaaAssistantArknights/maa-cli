//! What has to run before MaaCore can connect: an emulator, a Waydroid session, or a game in
//! PlayCover.
//!
//! This keeps no state. Every operation asks the system, so it also sees what other programs and
//! the user have done. Dropping the future of an operation cancels it, but undoes nothing.

mod avd;
mod playcover;
mod process;
mod waydroid;
mod windows;

use std::{io, process::ExitStatus, time::Duration};

use maa_types::TouchMode;
use tokio::time::timeout;

#[cfg(all(test, unix))]
pub(crate) use self::waydroid::tests::fake::{Fake as FakeWaydroid, START as START_WAYDROID};
pub(crate) use self::windows::{Status as WindowsStatus, ldplayer_address};
use self::{avd::Avd, playcover::PlayCover, waydroid::Waydroid};
use crate::{DeviceSpec, Env};

const START_LIMIT: Duration = Duration::from_secs(60);
const STOP_LIMIT: Duration = Duration::from_secs(30);
/// A cold boot of Android can take longer than a minute.
const EMULATOR_START_LIMIT: Duration = Duration::from_secs(180);
/// The emulator saves the memory of the device before it exits.
const AVD_STOP_LIMIT: Duration = Duration::from_secs(60);
const QUERY_LIMIT: Duration = Duration::from_secs(10);

/// What may be started if it is not running.
#[derive(Clone, Copy, Default)]
pub(crate) struct MayStart {
    pub env: bool,
    pub game: bool,
}

/// The running instance to which a worker connects.
#[derive(Debug, PartialEq)]
pub(crate) struct Target {
    pub address: String,
    pub pid: Option<u32>,
}

pub(crate) enum Environment {
    /// The user takes care of the device, which is assumed to be running.
    Manual {
        address: String,
    },
    Avd(Avd),
    Windows(windows::Emulator),
    Waydroid(Waydroid),
    /// There is no environment, but MaaCore connects to the game instead of the device.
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
    #[error("expected AVD `{expected}` at {address}, found `{actual}`, check `device.address`")]
    OtherAvd {
        address: String,
        expected: String,
        actual: String,
    },
    #[error("emulator manager: {0}")]
    Manager(String),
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
        Ok(match &spec.environment {
            None if spec.connection.touch_mode == TouchMode::MacPlayTools => {
                Self::PlayCover(PlayCover {
                    programs: process::system(),
                    address,
                    client_type: spec.connection.client_type,
                })
            }
            None => Self::Manual { address },
            Some(Env::MuMu { manager, index } | Env::LdPlayer { manager, index }) => {
                if !cfg!(windows) {
                    return Err(EnvError::Unsupported(
                        "MuMu and LDPlayer require Windows".to_owned(),
                    ));
                }
                Self::Windows(windows::Emulator {
                    manager: manager.clone(),
                    adb: spec.connection.adb_path.clone(),
                    index: *index,
                    mumu: matches!(spec.environment, Some(Env::MuMu { .. })),
                    programs: process::system(),
                })
            }
            Some(Env::Avd {
                name,
                emulator,
                args,
            }) => Self::Avd(Avd::new(&spec.connection, name, emulator, args)?),
            Some(Env::Waydroid) if !cfg!(target_os = "linux") => {
                return Err(EnvError::Unsupported(
                    "Waydroid is only available on Linux".to_owned(),
                ));
            }
            Some(Env::Waydroid) => Self::Waydroid(Waydroid {
                programs: process::system(),
                adb: spec.connection.adb_path.clone(),
            }),
        })
    }

    /// Waits until everything has finished starting, and returns the ADB address and optional
    /// LDPlayer PID.
    ///
    /// `started` tells whether this call has started something, even if it fails or is cancelled
    /// later on. It stays false for a Waydroid session that only had to be unfrozen or still had to
    /// boot.
    ///
    /// # Errors
    ///
    /// Returns [`EnvError::NotRunning`] if something is not running that may not be started.
    pub async fn ensure_running(&self, may_start: MayStart, started: &mut bool) -> Result<Target> {
        *started = false;
        let address = match self {
            Self::Windows(device) => {
                return limited(
                    EMULATOR_START_LIMIT,
                    "the emulator to boot",
                    device.ensure_running(may_start.env, started),
                )
                .await;
            }
            Self::Manual { address } => Ok(address.clone()),
            Self::Avd(avd) => {
                let running = avd.ensure_running(may_start.env, started);
                limited(EMULATOR_START_LIMIT, "the AVD to boot", running).await
            }
            Self::Waydroid(waydroid) => {
                waydroid
                    .ensure_running(may_start.env, started, START_LIMIT)
                    .await
            }
            Self::PlayCover(game) => {
                game.ensure_running(may_start.game, started, START_LIMIT)
                    .await?;
                Ok(game.address.clone())
            }
        }?;
        Ok(Target { address, pid: None })
    }

    /// Returns whether there can be a game to close.
    ///
    /// This does not mean that MaaCore can connect: a Waydroid session also runs while its
    /// container is frozen or still boots.
    pub async fn is_running(&self) -> Result<bool> {
        match self {
            Self::Windows(device) => Ok(device.query().await? != WindowsStatus::Stopped),
            Self::Manual { .. } => Ok(true),
            Self::Avd(avd) => limited(QUERY_LIMIT, "the AVD status", avd.is_running()).await,
            Self::Waydroid(waydroid) => {
                limited(QUERY_LIMIT, "`waydroid status`", waydroid.is_running()).await
            }
            Self::PlayCover(game) => Ok(game.is_running().await),
        }
    }

    /// Returns whether there is an environment that can be started and stopped.
    pub fn exists(&self) -> bool {
        matches!(self, Self::Waydroid(_) | Self::Avd(_) | Self::Windows(_))
    }

    /// Stops the environment. For a Windows emulator the caller checks its status first.
    pub async fn stop(&self) -> Result<()> {
        match self {
            Self::Windows(device) => {
                limited(STOP_LIMIT, "the emulator to stop", device.stop()).await
            }
            Self::Avd(avd) => limited(AVD_STOP_LIMIT, "the AVD to stop", avd.stop()).await,
            Self::Waydroid(waydroid) => {
                limited(STOP_LIMIT, "the Waydroid session to stop", waydroid.stop()).await
            }
            Self::Manual { .. } | Self::PlayCover(_) => Err(EnvError::Unsupported(
                "there is no environment to stop".to_owned(),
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
    use maa_types::ClientType;
    use maa_worker::{Connection, CoreSpec};

    use super::*;

    fn spec(touch_mode: TouchMode, environment: Option<Env>) -> DeviceSpec {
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
                extras: None,
                client_type: ClientType::Official,
                touch_mode,
                adb_lite: false,
            },
            environment,
        }
    }

    #[tokio::test]
    async fn user_manages_other_devices() {
        let device = Environment::new(&spec(TouchMode::MaaTouch, None)).unwrap();
        let mut started = true;
        let address = device.ensure_running(MayStart::default(), &mut started);
        assert_eq!(address.await.unwrap().address, "127.0.0.1:1");
        assert!(!started);
        assert!(device.is_running().await.unwrap());
        assert!(!device.exists());
        assert!(matches!(device.stop().await, Err(EnvError::Unsupported(_))));
    }

    #[tokio::test]
    async fn playcover_has_no_environment() {
        let game = Environment::new(&spec(TouchMode::MacPlayTools, None)).unwrap();
        assert!(!game.is_running().await.unwrap());
        assert!(!game.exists());
        // This does not allow starting the game.
        let env = MayStart {
            env: true,
            game: false,
        };
        let address = game.ensure_running(env, &mut false).await;
        assert!(matches!(address, Err(EnvError::NotRunning(_))));
        assert!(matches!(game.stop().await, Err(EnvError::Unsupported(_))));
    }

    #[test]
    fn waydroid_needs_linux() {
        let waydroid = Environment::new(&spec(TouchMode::MaaTouch, Some(Env::Waydroid)));
        assert_eq!(waydroid.is_ok(), cfg!(target_os = "linux"));
    }
}
