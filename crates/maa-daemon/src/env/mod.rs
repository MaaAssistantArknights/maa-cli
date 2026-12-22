//! The environment a device runs in: a Waydroid session, or the game itself in PlayCover.

mod playcover;
mod process;
mod waydroid;

use std::{
    io,
    process::ExitStatus,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use maa_types::ClientType;
use maa_worker::Connection;

use self::waydroid::Waydroid;
use crate::{ConnectionPlan, DeviceSpec};

const START_LIMIT: Duration = Duration::from_secs(60);
const STOP_LIMIT: Duration = Duration::from_secs(30);
const QUERY_LIMIT: Duration = Duration::from_secs(10);

/// Starts, inspects and stops the environment of a device.
///
/// It keeps no state. Every call asks the system, so it also sees what other programs and the user
/// have done.
///
/// | | runs if | started by | stopped by |
/// | --- | --- | --- | --- |
/// | ADB | always assumed | the user | the user |
/// | Waydroid | there is a session, even if its container is frozen or still boots | `waydroid session start` | `waydroid session stop` |
/// | PlayCover | the port of PlayTools accepts connections | macOS `open` | MaaCore, with a `CloseDown` task |
#[derive(Clone, Debug)]
pub struct Environment {
    connection: ConnectionPlan,
    client_type: ClientType,
}

#[derive(Debug, thiserror::Error)]
pub enum EnvError {
    /// It would have to be started, which the caller did not allow.
    #[error("{0} is not running")]
    NotRunning(String),
    /// It runs, but MaaCore cannot connect to it yet.
    #[error("Waydroid is running, but {0}")]
    NotReady(&'static str),
    #[error("Cancelled")]
    Cancelled,
    #[error("Timed out after {limit:?} waiting for {what}")]
    TimedOut { what: String, limit: Duration },
    /// The operation does not exist for this environment, platform or client.
    #[error("{0}")]
    Unsupported(String),
    /// A program ran, but did not do its job. Some programs still report success in this case.
    #[error(
        "`{command}` failed ({status}): {}",
        if .output.is_empty() { "no output" } else { .output }
    )]
    Failed {
        command: String,
        status: ExitStatus,
        output: String,
    },
    /// A program could not be run, for example because it is not installed.
    #[error("Failed to run `{command}`")]
    Run {
        command: String,
        #[source]
        source: io::Error,
    },
    #[error("Unexpected output of `waydroid status`: {0}")]
    UnexpectedStatus(String),
}

impl Environment {
    pub fn new(spec: &DeviceSpec) -> Self {
        Self {
            connection: spec.connection.clone(),
            client_type: spec.instance.client_type.unwrap_or_default(),
        }
    }

    /// Make sure that the environment runs and wait until MaaCore can connect to it.
    ///
    /// Returns whether this call started it. A Waydroid session that already existed was started by
    /// someone else, even if this call had to unfreeze its container or wait for it to boot. An ADB
    /// device is not checked.
    ///
    /// If it is not running and `start` is false, this is an error. An error does not undo
    /// anything: an environment that was started but did not become ready in time, or whose start
    /// was cancelled, keeps running, and the next call returns `false` for it.
    pub fn ensure_running(&self, start: bool, cancelled: &AtomicBool) -> Result<bool, EnvError> {
        let wait = Wait::new(START_LIMIT, Some(cancelled));
        match &self.connection {
            ConnectionPlan::Adb { .. } => Ok(false),
            ConnectionPlan::Waydroid { .. } => Waydroid::system()?.ensure_running(start, &wait),
            ConnectionPlan::PlayCover { address, .. } => {
                if playcover::is_running(address, &wait)? {
                    return Ok(false);
                }
                if !start {
                    return Err(EnvError::NotRunning(format!(
                        "The PlayCover game at {address}"
                    )));
                }
                let bundle_id = playcover::bundle_id(self.client_type)?;
                if !cfg!(target_os = "macos") {
                    return Err(EnvError::Unsupported(
                        "PlayCover games can only be started on macOS".to_owned(),
                    ));
                }
                playcover::start(&process::system, bundle_id, address, &wait)?;
                Ok(true)
            }
        }
    }

    /// Whether it is running now, without changing anything.
    ///
    /// This does not mean that MaaCore can connect to it, see [`Environment`].
    pub fn is_running(&self) -> Result<bool, EnvError> {
        let wait = Wait::new(QUERY_LIMIT, None);
        match &self.connection {
            ConnectionPlan::Adb { .. } => Ok(true),
            ConnectionPlan::Waydroid { .. } => Waydroid::system()?.is_running(&wait),
            ConnectionPlan::PlayCover { address, .. } => playcover::is_running(address, &wait),
        }
    }

    /// The parameters for MaaCore, with the address the environment has now.
    ///
    /// Call [`ensure_running`](Self::ensure_running) first, because Waydroid can change its address
    /// until it has booted.
    pub fn connection(&self) -> Result<Connection, EnvError> {
        Ok(match self.connection.clone() {
            ConnectionPlan::Adb {
                adb_path,
                address,
                config,
            } => Connection {
                adb_path,
                address,
                config,
            },
            ConnectionPlan::Waydroid { adb_path, config } => Connection {
                adb_path,
                address: Waydroid::system()?.address(&Wait::new(QUERY_LIMIT, None))?,
                config,
            },
            ConnectionPlan::PlayCover { address, config } => Connection {
                // MaaCore connects to PlayTools directly.
                adb_path: String::new(),
                address,
                config,
            },
        })
    }

    /// Stop it. Succeeds if it is not running.
    ///
    /// Only Waydroid can be stopped, anything else is [`EnvError::Unsupported`].
    pub fn stop(&self) -> Result<(), EnvError> {
        match &self.connection {
            ConnectionPlan::Adb { .. } => Err(EnvError::Unsupported(
                "The user manages the ADB device, so there is nothing to stop".to_owned(),
            )),
            ConnectionPlan::Waydroid { .. } => {
                Waydroid::system()?.stop(&Wait::new(STOP_LIMIT, None))
            }
            ConnectionPlan::PlayCover { .. } => Err(EnvError::Unsupported(
                "MaaCore closes the PlayCover game, so there is nothing else to stop".to_owned(),
            )),
        }
    }
}

/// Bounds everything one operation waits for.
struct Wait<'a> {
    limit: Duration,
    deadline: Instant,
    cancelled: Option<&'a AtomicBool>,
}

impl<'a> Wait<'a> {
    /// The longest time that passes before a cancellation is noticed.
    const STEP: Duration = Duration::from_millis(50);

    fn new(limit: Duration, cancelled: Option<&'a AtomicBool>) -> Self {
        Self {
            limit,
            deadline: Instant::now() + limit,
            cancelled,
        }
    }

    /// The same wait, but ending after `limit` if that is earlier.
    fn at_most(&self, limit: Duration) -> Self {
        Self {
            limit,
            deadline: self.deadline.min(Instant::now() + limit),
            cancelled: self.cancelled,
        }
    }

    fn check(&self, what: &str) -> Result<(), EnvError> {
        if self
            .cancelled
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(EnvError::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(EnvError::TimedOut {
                what: what.to_owned(),
                limit: self.limit,
            });
        }
        Ok(())
    }

    fn sleep(&self, duration: Duration, what: &str) -> Result<(), EnvError> {
        let end = Instant::now() + duration;
        loop {
            self.check(what)?;
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(());
            }
            thread::sleep(remaining.min(Self::STEP));
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::net::TcpListener;

    use serde_json::{Value, json};

    use super::*;

    fn environment(connection: Value, client_type: Option<&str>) -> Environment {
        let spec = serde_json::from_value(json!({
            "core": { "library": "", "user_dir": "", "ocr": null, "resources": [] },
            "instance": {
                "touch_mode": null,
                "deployment_with_pause": null,
                "adb_lite_enabled": null,
                "kill_adb_on_exit": null,
                "client_type": client_type,
            },
            "connection": connection,
        }))
        .unwrap();
        Environment::new(&spec)
    }

    fn playcover(address: &str) -> Environment {
        // This client cannot be started, so a mistake does not open the real game.
        environment(
            json!({ "PlayCover": { "address": address, "config": "CompatMac" } }),
            Some("Bilibili"),
        )
    }

    #[test]
    fn adb_is_managed_by_the_user() {
        let adb = environment(
            json!({ "Adb": { "adb_path": "adb", "address": "127.0.0.1:1", "config": "General" } }),
            None,
        );
        let cancelled = AtomicBool::new(false);
        assert!(!adb.ensure_running(true, &cancelled).unwrap());
        assert!(!adb.ensure_running(false, &cancelled).unwrap());
        assert!(adb.is_running().unwrap());
        assert_eq!(adb.connection().unwrap(), Connection {
            adb_path: "adb".to_owned(),
            address: "127.0.0.1:1".to_owned(),
            config: "General".to_owned(),
        });
        let error = adb.stop().unwrap_err();
        assert!(matches!(error, EnvError::Unsupported(_)));
        assert!(error.to_string().contains("nothing to stop"), "{error}");
    }

    #[test]
    fn playcover_game_already_runs() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let game = playcover(&address);

        let cancelled = AtomicBool::new(false);
        assert!(!game.ensure_running(true, &cancelled).unwrap());
        assert!(!game.ensure_running(false, &cancelled).unwrap());
        assert!(game.is_running().unwrap());
        assert_eq!(game.connection().unwrap(), Connection {
            adb_path: String::new(),
            address,
            config: "CompatMac".to_owned(),
        });
        assert!(matches!(game.stop(), Err(EnvError::Unsupported(_))));
    }

    #[test]
    fn playcover_game_does_not_run() {
        let address = playcover::tests::unused_address();
        let game = playcover(&address);

        let cancelled = AtomicBool::new(false);
        assert!(!game.is_running().unwrap());
        assert!(matches!(
            game.ensure_running(false, &cancelled),
            Err(EnvError::NotRunning(what)) if what.contains(&address)
        ));
        assert!(matches!(
            game.ensure_running(true, &cancelled),
            Err(EnvError::Unsupported(_))
        ));
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn waydroid_needs_linux() {
        let waydroid = environment(
            json!({ "Waydroid": { "adb_path": "adb", "config": "Waydroid" } }),
            None,
        );
        let cancelled = AtomicBool::new(false);
        for error in [
            waydroid.ensure_running(true, &cancelled).unwrap_err(),
            waydroid.is_running().unwrap_err(),
            waydroid.connection().unwrap_err(),
            waydroid.stop().unwrap_err(),
        ] {
            assert!(matches!(error, EnvError::Unsupported(_)), "{error}");
        }
    }

    #[test]
    fn wait_ends_early_when_cancelled() {
        let cancelled = AtomicBool::new(false);
        let wait = Wait::new(Duration::from_secs(10), Some(&cancelled));
        let started = Instant::now();
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(100));
                cancelled.store(true, Ordering::Relaxed);
            });
            assert!(matches!(
                wait.sleep(Duration::from_secs(5), "nothing"),
                Err(EnvError::Cancelled)
            ));
        });
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn shorter_wait_never_outlasts_the_whole() {
        let wait = Wait::new(Duration::from_millis(50), None);
        assert!(wait.at_most(Duration::from_secs(10)).deadline <= wait.deadline);
        let error = wait.sleep(Duration::from_secs(5), "a sign").unwrap_err();
        assert_eq!(error.to_string(), "Timed out after 50ms waiting for a sign");
    }
}
