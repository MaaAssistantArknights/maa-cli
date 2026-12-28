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

use maa_run_types::{DeviceKind, GenericController, MaaFw, WaydroidController};
use tokio::time::timeout;

#[cfg(all(test, unix))]
pub(crate) use self::waydroid::tests::fake::{Fake as FakeWaydroid, START as START_WAYDROID};
use self::{avd::Avd, playcover::PlayCover, waydroid::Waydroid};
pub(crate) use self::{
    waydroid::Status as WaydroidStatus,
    windows::{Status as WindowsStatus, ldplayer_address},
};
use crate::DeviceSpec;

pub(crate) const START_LIMIT: Duration = Duration::from_secs(60);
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

/// Only information discovered at run time can change for an open device.
#[derive(Debug, PartialEq)]
pub(crate) enum Target {
    Fixed,
    Windows(windows::Target),
    Waydroid {
        address: String,
        display: Option<String>,
    },
}

pub(crate) enum Environment {
    /// The user takes care of the device, which is assumed to be running.
    Manual,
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
        Ok(match &spec.device {
            DeviceKind::Generic {
                controller: GenericController::MaaFw(unit),
            } => match unit {
                MaaFw::Linux { .. } if !cfg!(target_os = "linux") => {
                    return Err(EnvError::Unsupported(
                        "the Linux control unit requires Linux".to_owned(),
                    ));
                }
                MaaFw::AndroidNative(_) if !cfg!(target_os = "android") => {
                    return Err(EnvError::Unsupported(
                        "the AndroidNative control unit requires Android".to_owned(),
                    ));
                }
                _ => Self::Manual,
            },
            DeviceKind::Generic { .. } | DeviceKind::Avd { launch: None, .. } => Self::Manual,
            DeviceKind::PlayCover(play) => Self::PlayCover(PlayCover {
                programs: process::system(),
                address: play.address.clone(),
                client_type: spec.client_type,
            }),
            DeviceKind::MuMu { instance, .. } | DeviceKind::LdPlayer { instance, .. } => {
                if !cfg!(windows) {
                    return Err(EnvError::Unsupported(
                        "MuMu and LDPlayer require Windows".to_owned(),
                    ));
                }
                Self::Windows(windows::Emulator {
                    manager: instance.manager.clone(),
                    adb: instance.adb_path.clone(),
                    index: instance.index,
                    mumu: matches!(spec.device, DeviceKind::MuMu { .. }),
                    programs: process::system(),
                })
            }
            DeviceKind::Avd {
                adb,
                launch: Some(launch),
                ..
            } => Self::Avd(Avd::new(adb, &launch.name, &launch.emulator, &launch.args)?),
            DeviceKind::Waydroid { .. } if !cfg!(target_os = "linux") => {
                return Err(EnvError::Unsupported(
                    "Waydroid is only available on Linux".to_owned(),
                ));
            }
            DeviceKind::Waydroid {
                adb_path,
                controller,
            } => Self::Waydroid(Waydroid {
                programs: process::system(),
                adb: adb_path.clone(),
                display: match controller {
                    WaydroidController::MaaFw { control, .. } => control.wayland_display.clone(),
                    WaydroidController::Adb { .. } => None,
                },
            }),
        })
    }

    /// Waits for startup and returns the instance reported by the environment.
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
        match self {
            Self::Windows(device) => {
                let target = limited(
                    EMULATOR_START_LIMIT,
                    "the emulator to boot",
                    device.ensure_running(may_start.env, started),
                )
                .await?;
                return Ok(Target::Windows(target));
            }
            Self::Manual => {}
            Self::Avd(avd) => {
                let running = avd.ensure_running(may_start.env, started);
                limited(EMULATOR_START_LIMIT, "the AVD to boot", running).await?;
            }
            Self::Waydroid(waydroid) => {
                let (address, display) = waydroid
                    .ensure_running(may_start.env, started, START_LIMIT)
                    .await?;
                return Ok(Target::Waydroid { address, display });
            }
            Self::PlayCover(game) => {
                game.ensure_running(may_start.game, started, START_LIMIT)
                    .await?;
            }
        }
        Ok(Target::Fixed)
    }

    /// Returns whether there can be a game to close.
    ///
    /// This does not mean that MaaCore can connect: a Waydroid session also runs while its
    /// container is frozen or still boots.
    pub async fn is_running(&self) -> Result<bool> {
        match self {
            Self::Windows(device) => Ok(device.query().await? != WindowsStatus::Stopped),
            Self::Manual => Ok(true),
            Self::Avd(avd) => limited(QUERY_LIMIT, "the AVD status", avd.is_running()).await,
            Self::Waydroid(waydroid) => Ok(waydroid.query().await? != WaydroidStatus::Stopped),
            Self::PlayCover(game) => Ok(game.is_running().await),
        }
    }

    /// Returns whether there is an environment that can be started and stopped.
    pub fn exists(&self) -> bool {
        matches!(self, Self::Waydroid(_) | Self::Avd(_) | Self::Windows(_))
    }

    /// For Waydroid and Windows emulators the caller checks the current instance first.
    pub async fn stop(&self) -> Result<()> {
        match self {
            Self::Windows(device) => {
                limited(STOP_LIMIT, "the emulator to stop", device.stop()).await
            }
            Self::Avd(avd) => limited(AVD_STOP_LIMIT, "the AVD to stop", avd.stop()).await,
            Self::Waydroid(waydroid) => {
                limited(STOP_LIMIT, "the Waydroid session to stop", waydroid.stop()).await
            }
            Self::Manual | Self::PlayCover(_) => Err(EnvError::Unsupported(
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
    use maa_run_types::PlayTools;

    use super::*;
    use crate::testing::{spec, waydroid_spec};

    #[tokio::test]
    async fn user_manages_other_devices() {
        let device = Environment::new(&spec("127.0.0.1:1")).unwrap();
        let mut started = true;
        let address = device.ensure_running(MayStart::default(), &mut started);
        assert_eq!(address.await.unwrap(), Target::Fixed);
        assert!(!started);
        assert!(device.is_running().await.unwrap());
        assert!(!device.exists());
        assert!(matches!(device.stop().await, Err(EnvError::Unsupported(_))));
    }

    #[tokio::test]
    async fn playcover_has_no_environment() {
        let mut spec = spec("127.0.0.1:1");
        spec.device = DeviceKind::PlayCover(PlayTools {
            address: "127.0.0.1:1".into(),
            screencap_mode: Default::default(),
        });
        let game = Environment::new(&spec).unwrap();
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
        let waydroid = Environment::new(&waydroid_spec());
        assert_eq!(waydroid.is_ok(), cfg!(target_os = "linux"));
    }
}
