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
    Adb, AdbConnection, AdbTouchMode, Connection, Controller, DeviceKind, DeviceSpec,
};
use tokio::time::timeout;

#[cfg(all(test, unix))]
pub(crate) use self::waydroid::tests::fake::{Fake as FakeWaydroid, START as START_WAYDROID};
pub(crate) use self::windows::ldplayer_address;
use self::{avd::Avd, playcover::PlayCover, waydroid::Waydroid};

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

pub(crate) fn backend(spec: &DeviceSpec) -> Result<Box<dyn DeviceBackend>> {
    match spec.device {
        DeviceKind::MuMu { .. } | DeviceKind::LdPlayer { .. } if !cfg!(windows) => {
            return Err(EnvError::Unsupported(
                "MuMu and LDPlayer require Windows".to_owned(),
            ));
        }
        DeviceKind::Waydroid { .. } if !cfg!(target_os = "linux") => {
            return Err(EnvError::Unsupported(
                "Waydroid is only available on Linux".to_owned(),
            ));
        }
        _ => {}
    }
    with_programs(spec, process::system())
}

fn with_programs(spec: &DeviceSpec, programs: process::Programs) -> Result<Box<dyn DeviceBackend>> {
    let client_type = spec.client_type;
    Ok(match &spec.device {
        DeviceKind::Generic(settings) => Box::new(Connection {
            client_type,
            controller: Controller::Adb(settings.clone()),
        }),
        DeviceKind::PlayCover(play) => Box::new(PlayCover {
            programs,
            client_type,
            play: play.clone(),
        }),
        DeviceKind::MuMu {
            instance,
            controller,
        } => Box::new(windows::Emulator {
            programs,
            client_type,
            instance: instance.clone(),
            controller: windows::Kind::MuMu(controller.clone()),
        }),
        DeviceKind::LdPlayer {
            instance,
            controller,
        } => Box::new(windows::Emulator {
            programs,
            client_type,
            instance: instance.clone(),
            controller: windows::Kind::LdPlayer(controller.clone()),
        }),
        DeviceKind::Avd {
            adb,
            launch: Some(launch),
            controller,
        } => Box::new(Avd::new(programs, adb, launch, controller, client_type)?),
        DeviceKind::Avd {
            adb,
            launch: None,
            controller,
        } => Box::new(avd::connection(client_type, adb, controller)),
        DeviceKind::Waydroid {
            adb_path,
            adb_lite,
            config,
            touch_mode,
        } => Box::new(Waydroid {
            programs,
            client_type,
            adb: adb_path.clone(),
            adb_lite: *adb_lite,
            config: config.clone(),
            touch_mode: *touch_mode,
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
    use crate::testing::{spec, waydroid_spec};

    #[tokio::test]
    async fn user_manages_other_devices() {
        let device = backend(&spec("127.0.0.1:1")).unwrap();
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
        let mut spec = spec("127.0.0.1:1");
        spec.device = DeviceKind::PlayCover(PlayTools {
            address: "127.0.0.1:1".into(),
            screencap_mode: Default::default(),
        });
        let game = backend(&spec).unwrap();
        let mut started = false;
        assert_eq!(
            game.ensure_env(true, &mut started).await.unwrap(),
            game.connection().await.unwrap()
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
        let mut spec = spec("emulator-5554");
        let DeviceKind::Generic(settings) = spec.device else {
            unreachable!()
        };
        let adb = settings.adb;
        for (controller, expected) in [
            (
                AvdController::ModAvd {
                    root: Some("avd".into()),
                },
                Controller::ModAvd {
                    adb: adb.clone(),
                    root: "avd".into(),
                },
            ),
            (
                AvdController::ModAvd { root: None },
                super::adb(adb.clone(), "ModAVD", AdbTouchMode::MaaTouch),
            ),
            (
                AvdController::Adb {
                    touch_mode: AdbTouchMode::MiniTouch,
                },
                super::adb(adb.clone(), "ModAVD", AdbTouchMode::MiniTouch),
            ),
        ] {
            spec.device = DeviceKind::Avd {
                adb: adb.clone(),
                launch: None,
                controller,
            };
            let device = backend(&spec).unwrap();
            assert_eq!(device.connection().await.unwrap(), Connection {
                client_type: spec.client_type,
                controller: expected,
            });
        }
    }

    #[test]
    fn waydroid_needs_linux() {
        let waydroid = backend(&waydroid_spec());
        assert_eq!(waydroid.is_ok(), cfg!(target_os = "linux"));
    }
}
