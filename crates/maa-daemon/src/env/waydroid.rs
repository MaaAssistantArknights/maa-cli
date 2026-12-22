use std::{
    net::Ipv4Addr,
    process::Command,
    time::{Duration, Instant},
};

use log::info;

use super::{
    EnvError, Wait,
    process::{Process, Programs, run, system},
};

const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// While waiting for the session, a query that takes longer is repeated.
const QUERY_LIMIT: Duration = Duration::from_secs(3);
/// How long the status can lag behind after `waydroid session start` has exited with success.
const STATUS_DELAY: Duration = Duration::from_secs(3);

pub(super) struct Waydroid<'a> {
    programs: Programs<'a>,
}

impl Waydroid<'static> {
    pub fn system() -> Result<Self, EnvError> {
        if !cfg!(target_os = "linux") {
            return Err(EnvError::Unsupported(
                "Waydroid is only available on Linux".to_owned(),
            ));
        }
        Ok(Self { programs: &system })
    }
}

impl Waydroid<'_> {
    pub fn ensure_running(&self, start: bool, wait: &Wait) -> Result<bool, EnvError> {
        let mut session = None;
        let result = self.wait_until_ready(start, wait, &mut session);
        if let Some(session) = session {
            session.detach();
        }
        result
    }

    /// `session` is set when this starts one.
    fn wait_until_ready(
        &self,
        start: bool,
        wait: &Wait,
        session: &mut Option<Process>,
    ) -> Result<bool, EnvError> {
        // If a query takes too long, this keeps the last known reason.
        let mut waiting_for = "`waydroid status`";
        let mut stopped_since = None;
        loop {
            let exited = match session {
                Some(process) => process.exit_status()?,
                None => None,
            };
            let status = no_timeout(self.status(&wait.at_most(QUERY_LIMIT)))?;
            // `waydroid session start` runs as long as its session. It also exits with success if
            // the container service is not available or someone else has just started a session.
            if let Some(exit) = exited
                && (!exit.success()
                    || status == Some(Status::Stopped)
                        && stopped_since.get_or_insert_with(Instant::now).elapsed() >= STATUS_DELAY)
                && let Some(process) = session.take()
            {
                return Err(process.failed(exit));
            }
            waiting_for = match status {
                None => waiting_for,
                Some(Status::Stopped) => {
                    if !start {
                        return Err(EnvError::NotRunning("The Waydroid session".to_owned()));
                    }
                    if session.is_none() {
                        info!("Starting Waydroid session");
                        let command = self.waydroid(&["session", "start"]);
                        *session = Some(Process::spawn(command, wait)?);
                    }
                    "the Waydroid session to start"
                }
                Some(Status::Frozen) => {
                    let mut unfreeze = (self.programs)("dbus-send");
                    unfreeze.args([
                        "--system",
                        "--print-reply",
                        "--dest=id.waydro.Container",
                        "/ContainerManager",
                        "id.waydro.ContainerManager.Unfreeze",
                    ]);
                    no_timeout(run(unfreeze, &wait.at_most(QUERY_LIMIT)))?;
                    "the Waydroid container to unfreeze"
                }
                Some(Status::Starting) => "the Waydroid container to get an IP address",
                Some(Status::Running(_)) => {
                    let boot = self.waydroid(&["prop", "get", "sys.boot_completed"]);
                    let boot = no_timeout(run(boot, &wait.at_most(QUERY_LIMIT)))?;
                    // The container can freeze again, and before the boot completes, the status may
                    // still show the previous DHCP lease.
                    if boot.is_some_and(|value| value.trim() == "1")
                        && let Some(Status::Running(_)) =
                            no_timeout(self.status(&wait.at_most(QUERY_LIMIT)))?
                    {
                        return Ok(match session {
                            Some(process) => process.exit_status()?.is_none(),
                            None => false,
                        });
                    }
                    "Waydroid to finish booting"
                }
            };
            wait.sleep(POLL_INTERVAL, waiting_for)?;
        }
    }

    pub fn is_running(&self, wait: &Wait) -> Result<bool, EnvError> {
        Ok(!matches!(self.status(wait)?, Status::Stopped))
    }

    pub fn address(&self, wait: &Wait) -> Result<String, EnvError> {
        match self.status(wait)? {
            Status::Stopped => Err(EnvError::NotRunning("The Waydroid session".to_owned())),
            Status::Frozen => Err(EnvError::NotReady("its container is frozen")),
            Status::Starting => Err(EnvError::NotReady("its container has no IP address yet")),
            Status::Running(ip) => Ok(format!("{ip}:5555")),
        }
    }

    pub fn stop(&self, wait: &Wait) -> Result<(), EnvError> {
        if !self.is_running(wait)? {
            return Ok(());
        }
        info!("Stopping Waydroid session");
        run(self.waydroid(&["session", "stop"]), wait)?;
        // Waydroid reports success even if it could not stop the container.
        while self.is_running(wait)? {
            wait.sleep(POLL_INTERVAL, "the Waydroid session to stop")?;
        }
        Ok(())
    }

    fn status(&self, wait: &Wait) -> Result<Status, EnvError> {
        parse_status(&run(self.waydroid(&["status"]), wait)?)
    }

    fn waydroid(&self, args: &[&str]) -> Command {
        let mut command = (self.programs)("waydroid");
        command.args(args);
        command
    }
}

fn no_timeout<T>(result: Result<T, EnvError>) -> Result<Option<T>, EnvError> {
    match result {
        Err(EnvError::TimedOut { .. }) => Ok(None),
        result => result.map(Some),
    }
}

#[derive(Debug, PartialEq)]
enum Status {
    Stopped,
    Frozen,
    /// There is a session, but its container does not run or has no address yet.
    Starting,
    Running(Ipv4Addr),
}

fn parse_status(output: &str) -> Result<Status, EnvError> {
    let field = |name| {
        output
            .lines()
            .find_map(|line| line.strip_prefix(name).map(str::trim))
    };
    let unexpected = || EnvError::UnexpectedStatus(output.trim().to_owned());

    match field("Session:") {
        Some("STOPPED") => return Ok(Status::Stopped),
        Some("RUNNING") => {}
        _ => return Err(unexpected()),
    }
    match field("Container:") {
        Some("FROZEN") => return Ok(Status::Frozen),
        Some("RUNNING") => {}
        _ => return Ok(Status::Starting),
    }
    let ip: Ipv4Addr = match field("IP address:") {
        None | Some("" | "UNKNOWN") => return Ok(Status::Starting),
        Some(ip) => ip.parse().map_err(|_| unexpected())?,
    };
    if ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() || ip.is_loopback() {
        return Err(unexpected());
    }
    Ok(Status::Running(ip))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn status() {
        assert_eq!(
            parse_status("Session:\tSTOPPED\nVendor type:\tMAINLINE\n").unwrap(),
            Status::Stopped
        );
        let running = "Session: RUNNING\nContainer: RUNNING\nIP address: ";
        for ip in ["", "UNKNOWN"] {
            assert_eq!(
                parse_status(&format!("{running}{ip}")).unwrap(),
                Status::Starting
            );
        }
        assert_eq!(
            parse_status(&format!("{running}192.168.240.112")).unwrap(),
            Status::Running(Ipv4Addr::new(192, 168, 240, 112))
        );
        let frozen = "Session: RUNNING\nContainer: FROZEN\nIP address: 192.168.240.112";
        assert_eq!(parse_status(frozen).unwrap(), Status::Frozen);
        let container_stopped = "Session: RUNNING\nContainer: STOPPED\nIP address: UNKNOWN";
        assert_eq!(parse_status(container_stopped).unwrap(), Status::Starting);

        for ip in ["invalid", "192.168.240.112:5555", "0.0.0.0", "127.0.0.1"] {
            assert!(parse_status(&format!("{running}{ip}")).is_err());
        }
        let message = "Waydroid is not initialized, run \"waydroid init\"";
        assert!(matches!(
            parse_status(message),
            Err(EnvError::UnexpectedStatus(output)) if output == message
        ));
    }

    #[cfg(unix)]
    mod fake {
        use std::{
            fs,
            path::Path,
            sync::atomic::{AtomicBool, Ordering},
            thread,
        };

        use super::*;
        use crate::env::process::tests::script;

        /// Keeps its state in files: `session`, `container`, `ip` and `booted`.
        ///
        /// Every call except queries is appended to `calls`.
        const WAYDROID: &str = r#"
case "$0 $*" in
    "waydroid status" | "waydroid prop"*) ;;
    *) echo "$0 $*" >> calls ;;
esac
case "$0 $*" in
    "waydroid status")
        if test -f session; then
            printf 'Session:\tRUNNING\nContainer:\t%s\n' "$(cat container)"
            printf 'IP address:\t%s\n' "$(cat ip)"
        else
            printf 'Session:\tSTOPPED\n'
        fi ;;
    "waydroid prop get sys.boot_completed") if test -f booted; then echo 1; fi ;;
    "waydroid session start")
        . ./start
        while test -f session; do sleep 0.05; done ;;
    "waydroid session stop") . ./stop ;;
    "dbus-send --system "*Unfreeze) echo RUNNING > container ;;
    *) exit 2 ;;
esac"#;

        struct Fake(tempfile::TempDir);

        impl Fake {
            fn stopped(start: &str) -> Self {
                let fake = Self(tempfile::tempdir().unwrap());
                fake.write("start", start);
                fake.write("stop", "rm session");
                fake
            }

            fn running(container: &str, ip: &str) -> Self {
                let fake = Self::stopped("exit 2");
                fake.write("container", container);
                fake.write("ip", ip);
                fake.write("booted", "");
                fake.write("session", "");
                fake
            }

            fn dir(&self) -> &Path {
                self.0.path()
            }

            fn write(&self, name: &str, content: &str) {
                fs::write(self.dir().join(name), content).unwrap();
            }

            fn calls(&self) -> String {
                fs::read_to_string(self.dir().join("calls")).unwrap_or_default()
            }

            fn with<T>(&self, action: impl FnOnce(&Waydroid) -> T) -> T {
                action(&Waydroid {
                    programs: &script(self.dir(), WAYDROID),
                })
            }

            fn ensure_running(&self, start: bool, limit: u64) -> Result<bool, EnvError> {
                let wait = Wait::new(Duration::from_millis(limit), None);
                self.with(|waydroid| waydroid.ensure_running(start, &wait))
            }

            fn address(&self) -> Result<String, EnvError> {
                self.with(|waydroid| waydroid.address(&wait()))
            }

            fn is_running(&self) -> bool {
                self.with(|waydroid| waydroid.is_running(&wait())).unwrap()
            }

            fn stop(&self, limit: u64) -> Result<(), EnvError> {
                let wait = Wait::new(Duration::from_millis(limit), None);
                self.with(|waydroid| waydroid.stop(&wait))
            }
        }

        fn wait() -> Wait<'static> {
            Wait::new(Duration::from_secs(10), None)
        }

        const START: &str = "echo RUNNING > container; echo 192.168.240.112 > ip; \
                             touch booted; touch session";

        #[test]
        fn already_running() {
            let fake = Fake::running("RUNNING", "192.168.240.112");
            for start in [true, false] {
                assert!(!fake.ensure_running(start, 10_000).unwrap());
            }
            assert!(fake.is_running());
            assert_eq!(fake.address().unwrap(), "192.168.240.112:5555");
            assert_eq!(fake.calls(), "");
        }

        #[test]
        fn frozen_session_is_running() {
            let fake = Fake::running("FROZEN", "192.168.240.112");
            assert!(fake.is_running());
            assert!(matches!(fake.address(), Err(EnvError::NotReady(_))));
            assert_eq!(fake.calls(), "");

            assert!(!fake.ensure_running(false, 10_000).unwrap());
            assert!(fake.calls().starts_with("dbus-send "));
            assert_eq!(fake.address().unwrap(), "192.168.240.112:5555");
        }

        #[test]
        fn started() {
            // The status shows the address of the last session until this one has booted.
            let fake = Fake::stopped(
                "echo RUNNING > container; echo 192.168.240.100 > ip; touch session; sleep 0.7; \
                 echo 192.168.240.112 > ip; touch booted",
            );
            assert!(fake.ensure_running(true, 10_000).unwrap());
            assert_eq!(fake.address().unwrap(), "192.168.240.112:5555");
            assert!(!fake.ensure_running(true, 10_000).unwrap());
            assert_eq!(fake.calls(), "waydroid session start\n");
        }

        #[test]
        fn started_by_someone_else_at_the_same_time() {
            let fake = Fake::stopped(&format!("{START}; echo Session is already running; exit 0"));
            assert!(!fake.ensure_running(true, 10_000).unwrap());

            // The other session is not visible yet when the command exits.
            let fake = Fake::stopped(&format!("(sleep 1; {START}) & exit 0"));
            assert!(!fake.ensure_running(true, 10_000).unwrap());
            assert_eq!(fake.calls(), "waydroid session start\n");
        }

        #[test]
        fn start_not_allowed() {
            let fake = Fake::stopped(START);
            assert!(matches!(
                fake.ensure_running(false, 10_000),
                Err(EnvError::NotRunning(_))
            ));
            assert!(!fake.is_running());
            assert!(matches!(fake.address(), Err(EnvError::NotRunning(_))));
            assert_eq!(fake.calls(), "");
        }

        #[test]
        fn start_refused() {
            // Without the container service, Waydroid reports success.
            for code in [0, 1] {
                let message = "WayDroid container is not listening";
                let fake = Fake::stopped(&format!("echo {message} >&2; exit {code}"));
                let error = fake.ensure_running(true, 10_000).unwrap_err();
                assert!(
                    matches!(
                        &error,
                        EnvError::Failed { status, output, .. }
                            if status.code() == Some(code) && output == message
                    ),
                    "{error}"
                );
            }
        }

        #[test]
        fn time_out() {
            for (ip, expected) in [("UNKNOWN", "IP address"), ("192.168.240.112", "booting")] {
                let fake = Fake::running("RUNNING", ip);
                fs::remove_file(fake.dir().join("booted")).unwrap();
                let started = Instant::now();
                let error = fake.ensure_running(true, 1_500).unwrap_err();
                assert!(started.elapsed() < Duration::from_secs(5));
                assert!(
                    matches!(&error, EnvError::TimedOut { what, .. } if what.contains(expected)),
                    "{error}"
                );
            }
        }

        #[test]
        fn hanging_status() {
            let dir = tempfile::tempdir().unwrap();
            let waydroid = Waydroid {
                programs: &script(dir.path(), "exec sleep 10"),
            };
            let wait = Wait::new(Duration::from_millis(300), None);
            let started = Instant::now();
            let error = waydroid.ensure_running(true, &wait).unwrap_err();
            assert!(started.elapsed() < Duration::from_secs(2));
            assert!(
                matches!(&error, EnvError::TimedOut { what, .. } if what == "`waydroid status`"),
                "{error}"
            );
        }

        #[test]
        fn cancelled_start_leaves_the_session() {
            let fake = Fake::stopped("echo RUNNING > container; echo UNKNOWN > ip; touch session");
            let cancelled = AtomicBool::new(false);
            thread::scope(|scope| {
                let result = scope.spawn(|| {
                    let wait = Wait::new(Duration::from_secs(10), Some(&cancelled));
                    fake.with(|waydroid| waydroid.ensure_running(true, &wait))
                });
                while !fake.is_running() {
                    thread::sleep(Duration::from_millis(20));
                }
                let started = Instant::now();
                cancelled.store(true, Ordering::Relaxed);
                assert!(matches!(result.join().unwrap(), Err(EnvError::Cancelled)));
                assert!(started.elapsed() < Duration::from_secs(1));
            });
            assert!(fake.is_running());
            assert_eq!(fake.calls(), "waydroid session start\n");
        }

        #[test]
        fn address_missing() {
            let fake = Fake::running("RUNNING", "UNKNOWN");
            assert!(fake.is_running());
            assert!(matches!(fake.address(), Err(EnvError::NotReady(_))));
        }

        #[test]
        fn stop() {
            let fake = Fake::running("FROZEN", "192.168.240.112");
            fake.stop(10_000).unwrap();
            assert!(!fake.is_running());
            // Nothing to do the second time.
            fake.stop(10_000).unwrap();
            assert_eq!(fake.calls(), "waydroid session stop\n");
        }

        #[test]
        fn stop_without_effect() {
            let fake = Fake::running("RUNNING", "192.168.240.112");
            fake.write("stop", "exit 0");
            let error = fake.stop(700).unwrap_err();
            assert!(matches!(error, EnvError::TimedOut { .. }), "{error}");
        }
    }
}
