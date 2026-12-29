//! Device-specific steps for starting, connecting to and stopping a game.
//!
//! This keeps no state. Every operation asks the system, so it also sees what other programs and
//! the user have done. Dropping the future of an operation cancels it, but undoes nothing.

mod avd;
mod playcover;
mod process;
mod waydroid;
mod windows;

use std::{io, num::NonZeroU32, pin::Pin, process::ExitStatus, time::Duration};

use maa_run_types::{Controller, DeviceKind};
use maa_types::ClientType;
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

/// Only information discovered at run time can change for an open device.
#[derive(Debug, PartialEq)]
pub(crate) enum Target {
    Fixed,
    MuMu { address: String },
    LdPlayer { pid: NonZeroU32 },
    Waydroid { address: String },
}

type Step<'a, T = ()> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

pub(crate) enum CloseAction {
    MaaCore,
    Closed,
}

/// Device-specific steps. The ordinary device has a fixed target and lets MaaCore handle the game.
pub(crate) trait DeviceBackend: Send + Sync {
    /// Resolves an existing instance without waiting for boot.
    fn target(&self) -> Step<'_, Target> {
        Box::pin(async { Ok(Target::Fixed) })
    }

    /// Waits for boot and returns the target found while waiting. Set `started` as soon as
    /// this run starts the environment, even if waiting subsequently fails.
    fn ensure_env<'a>(&'a self, _allow_start: bool, _started: &'a mut bool) -> Step<'a, Target> {
        self.target()
    }

    /// Opens the game before connecting. Returns whether the previous connection is obsolete.
    fn start_game(&self, _client: ClientType) -> Step<'_, bool> {
        Box::pin(async { Ok(false) })
    }

    fn prepare_connection<'a>(&'a self, _controller: &'a Controller) -> Step<'a> {
        Box::pin(async { Ok(()) })
    }

    /// Returns the current target and whether MaaCore still needs to run CloseDown.
    fn close_game(&self, _client: ClientType) -> Step<'_, (Target, CloseAction)> {
        Box::pin(async { Ok((self.target().await?, CloseAction::MaaCore)) })
    }

    fn stop_env(&self) -> Step<'_> {
        Box::pin(async { Ok(()) })
    }
}

struct Generic;

impl DeviceBackend for Generic {}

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

pub(crate) fn backend(kind: &DeviceKind) -> Result<Box<dyn DeviceBackend>> {
    Ok(match kind {
        DeviceKind::Generic(_) | DeviceKind::Avd { launch: None, .. } => Box::new(Generic),
        DeviceKind::PlayCover(play) => Box::new(PlayCover {
            programs: process::system(),
            address: play.address.clone(),
        }),
        DeviceKind::MuMu { instance, .. } | DeviceKind::LdPlayer { instance, .. } => {
            if !cfg!(windows) {
                return Err(EnvError::Unsupported(
                    "MuMu and LDPlayer require Windows".to_owned(),
                ));
            }
            Box::new(windows::Emulator {
                manager: instance.manager.clone(),
                adb: instance.adb_path.clone(),
                index: instance.index,
                mumu: matches!(kind, DeviceKind::MuMu { .. }),
                programs: process::system(),
            })
        }
        DeviceKind::Avd {
            adb,
            launch: Some(launch),
            ..
        } => Box::new(Avd::new(adb, &launch.name, &launch.emulator, &launch.args)?),
        DeviceKind::Waydroid { .. } if !cfg!(target_os = "linux") => {
            return Err(EnvError::Unsupported(
                "Waydroid is only available on Linux".to_owned(),
            ));
        }
        DeviceKind::Waydroid { adb_path, .. } => Box::new(Waydroid {
            programs: process::system(),
            adb: adb_path.clone(),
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
    use maa_run_types::PlayTools;

    use super::*;
    use crate::testing::{spec, waydroid_spec};

    #[tokio::test]
    async fn user_manages_other_devices() {
        let device = backend(&spec("127.0.0.1:1").device).unwrap();
        let mut started = false;
        assert_eq!(
            device.ensure_env(false, &mut started).await.unwrap(),
            Target::Fixed
        );
        assert!(!started);
        assert!(!device.start_game(ClientType::Official).await.unwrap());
        assert!(matches!(
            device.close_game(ClientType::Official).await,
            Ok((Target::Fixed, CloseAction::MaaCore))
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
        let game = backend(&spec.device).unwrap();
        let mut started = false;
        assert_eq!(
            game.ensure_env(true, &mut started).await.unwrap(),
            Target::Fixed
        );
        assert!(!started);
        assert!(matches!(
            game.close_game(spec.client_type).await,
            Err(EnvError::NotRunning(_))
        ));
        game.stop_env().await.unwrap();
    }

    #[test]
    fn waydroid_needs_linux() {
        let waydroid = backend(&waydroid_spec().device);
        assert_eq!(waydroid.is_ok(), cfg!(target_os = "linux"));
    }
}
