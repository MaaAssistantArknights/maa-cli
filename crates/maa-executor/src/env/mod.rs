//! Device-specific steps for starting, connecting to and stopping a game.
//!
//! This keeps no state. Every operation asks the system, so it also sees what other programs and
//! the user have done. Dropping the future of an operation cancels it, but undoes nothing.

mod avd;
mod playcover;
mod process;
mod waydroid;
mod windows;

use std::{io, pin::Pin, process::ExitStatus, time::Duration};

use maa_run_types::{
    Adb, AdbConnection, AdbTouchMode, Connection, Controller, DeviceKind, LdPlayerController,
};
use maa_types::ClientType;
use tokio::time::timeout;

#[cfg(all(test, unix))]
pub(crate) use self::waydroid::tests::fake::{Fake as FakeWaydroid, START as START_WAYDROID};
use self::{playcover::PlayCover, waydroid::Waydroid, windows::Emulator};
pub(crate) use self::{process::Programs, windows::ldplayer_address};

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

type Step<'a, T = ()> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

pub(crate) enum CloseAction {
    MaaCore,
    Closed,
}

/// Device-specific steps. By default, MaaCore opens and closes the game.
pub(crate) trait DeviceBackend: Send + Sync {
    /// Resolves an existing instance without waiting for boot.
    fn connection(&self) -> Step<'_, Connection>;

    /// Waits for boot and returns the connection parameters found while waiting. Set `started` as
    /// soon as this run starts the environment, even if waiting subsequently fails.
    fn ensure_env<'a>(
        &'a self,
        _allow_start: bool,
        _started: &'a mut bool,
    ) -> Step<'a, Connection> {
        self.connection()
    }

    /// Opens the game before connecting. Returns whether the previous connection is obsolete.
    fn start_game(&self) -> Step<'_, bool> {
        Box::pin(async { Ok(false) })
    }

    fn prepare_connection<'a>(&'a self, _controller: &'a Controller) -> Step<'a> {
        Box::pin(async { Ok(()) })
    }

    /// Returns the current connection parameters and whether MaaCore still needs to run CloseDown.
    fn close_game(&self) -> Step<'_, (Connection, CloseAction)> {
        Box::pin(async { Ok((self.connection().await?, CloseAction::MaaCore)) })
    }

    fn stop_env(&self) -> Step<'_> {
        Box::pin(async { Ok(()) })
    }
}

impl DeviceBackend for Connection {
    fn connection(&self) -> Step<'_, Connection> {
        Box::pin(async { Ok(self.clone()) })
    }
}

fn adb(adb: AdbConnection, config: &str, touch_mode: AdbTouchMode) -> Controller {
    Controller::Adb(Adb {
        adb,
        config: config.to_owned(),
        touch_mode,
    })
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

pub(crate) fn system(device: &DeviceKind) -> Result<Programs> {
    match device {
        DeviceKind::MuMu { .. } | DeviceKind::LdPlayer { .. } if !cfg!(windows) => Err(
            EnvError::Unsupported("MuMu and LDPlayer require Windows".to_owned()),
        ),
        DeviceKind::Waydroid { .. } if !cfg!(target_os = "linux") => Err(EnvError::Unsupported(
            "Waydroid is only available on Linux".to_owned(),
        )),
        _ => Ok(process::system()),
    }
}

pub(crate) fn backend(
    device: DeviceKind,
    client_type: ClientType,
    programs: Programs,
) -> Result<Box<dyn DeviceBackend>> {
    let connection = |controller| Connection {
        client_type,
        controller,
    };
    let emulator = |programs, instance, controller| {
        Box::new(Emulator {
            programs,
            instance,
            controller,
            client_type,
        })
    };
    Ok(match device {
        DeviceKind::Generic(settings) => Box::new(connection(Controller::Adb(settings))),
        DeviceKind::PlayCover(play) => Box::new(PlayCover {
            programs,
            address: play.address.clone(),
            connection: connection(Controller::PlayTools(play)),
        }),
        DeviceKind::MuMu {
            instance,
            controller,
        } => emulator(programs, instance, windows::Kind::MuMu(controller)),
        DeviceKind::LdPlayer {
            instance,
            controller,
        } => {
            let controller = match controller {
                LdPlayerController::Adb { touch_mode } => {
                    let endpoint = windows::endpoint(&instance, ldplayer_address(instance.index));
                    windows::Kind::LdPlayerAdb(connection(adb(endpoint, "LDPlayer", touch_mode)))
                }
                LdPlayerController::LdPlayer { touch_mode } => windows::Kind::LdPlayer(touch_mode),
            };
            emulator(programs, instance, controller)
        }
        DeviceKind::Avd {
            adb,
            launch,
            controller,
        } => return avd::backend(programs, client_type, adb, launch, controller),
        DeviceKind::Waydroid {
            adb_path,
            adb_lite,
            config,
            touch_mode,
        } => Box::new(Waydroid {
            programs,
            client_type,
            adb: adb_path,
            adb_lite,
            config,
            touch_mode,
        }),
    })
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
    use maa_run_types::{AvdController, PlayTools};

    use super::*;
    use crate::testing::{self, spec, waydroid_spec};

    #[tokio::test]
    async fn user_manages_other_devices() {
        let spec = spec("127.0.0.1:1");
        let device = backend(spec.device, spec.client_type, process::system()).unwrap();
        let mut started = false;
        assert_eq!(
            device.ensure_env(false, &mut started).await.unwrap(),
            device.connection().await.unwrap()
        );
        assert!(!started);
        assert!(!device.start_game().await.unwrap());
        assert!(matches!(
            device.close_game().await,
            Ok((_, CloseAction::MaaCore))
        ));
        device.stop_env().await.unwrap();
    }

    #[tokio::test]
    async fn playcover_has_no_environment() {
        let play = PlayTools {
            address: "127.0.0.1:1".into(),
            screencap_mode: maa_run_types::ScreencapMode::Sck,
        };
        let client = ClientType::YoStarEN;
        let device = DeviceKind::PlayCover(play.clone());
        let game = backend(device, client, process::system()).unwrap();
        let mut started = false;
        assert_eq!(
            game.ensure_env(true, &mut started).await.unwrap(),
            Connection {
                client_type: client,
                controller: Controller::PlayTools(play)
            }
        );
        assert!(!started);
        assert!(matches!(
            game.close_game().await,
            Err(EnvError::NotRunning(_))
        ));
        game.stop_env().await.unwrap();
    }

    #[tokio::test]
    async fn avd_without_launch() {
        let adb = testing::adb("emulator-5554").adb;
        let client_type = ClientType::YoStarEN;
        let resolve = async |controller| {
            let device = DeviceKind::Avd {
                adb: adb.clone(),
                launch: None,
                controller,
            };
            let device = backend(device, client_type, process::system()).unwrap();
            let connection = device.connection().await.unwrap();
            assert_eq!(connection.client_type, client_type);
            connection.controller
        };
        let root = Some("avd".into());
        assert_eq!(
            resolve(AvdController::ModAvd { root }).await,
            Controller::ModAvd {
                adb: adb.clone(),
                root: "avd".into()
            }
        );
        assert_eq!(
            resolve(AvdController::ModAvd { root: None }).await,
            super::adb(adb.clone(), "ModAVD", AdbTouchMode::MaaTouch)
        );
        let touch_mode = AdbTouchMode::MiniTouch;
        assert_eq!(
            resolve(AvdController::Adb { touch_mode }).await,
            super::adb(adb.clone(), "ModAVD", touch_mode)
        );
    }

    #[test]
    fn waydroid_needs_linux() {
        let waydroid = system(&waydroid_spec().device);
        assert_eq!(waydroid.is_ok(), cfg!(target_os = "linux"));
    }
}
