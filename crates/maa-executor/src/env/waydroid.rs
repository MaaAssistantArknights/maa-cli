use std::{net::Ipv4Addr, path::Path, time::Duration};

use log::info;
use tokio::{
    process::Command,
    time::{Instant, sleep, timeout},
};

use super::{
    EnvError, Result,
    process::{Process, Programs, run},
};

const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// The time after which a query is repeated while waiting for the session.
const QUERY_LIMIT: Duration = Duration::from_secs(3);
/// The time by which the status can lag behind after `waydroid session start` has exited with
/// success.
const STATUS_DELAY: Duration = Duration::from_secs(3);

#[derive(Clone)]
pub(crate) struct Waydroid {
    pub(super) programs: Programs,
    /// The path of the adb executable.
    pub(super) adb: String,
    /// The socket selected explicitly for this session, if any.
    pub(super) display: Option<String>,
}

impl Waydroid {
    pub async fn ensure_running(
        &self,
        start: bool,
        started: &mut bool,
        limit: Duration,
    ) -> Result<(String, Option<String>)> {
        let mut waiting_for = "`waydroid status`";
        let ready = self.wait_until_ready(start, started, &mut waiting_for);
        let (ip, display) = timeout(limit, ready)
            .await
            .map_err(|_| EnvError::TimedOut {
                what: waiting_for.to_owned(),
                limit,
            })??;
        Ok((format!("{ip}:5555"), display))
    }

    /// Resolve the socket reported by the session, including sessions started outside maa.
    pub fn display_socket(
        &self,
        reported: Option<&str>,
        runtime_dir: Option<&Path>,
    ) -> Result<String> {
        let display = reported
            .filter(|name| !matches!(*name, "" | "UNKNOWN"))
            .ok_or_else(|| {
                EnvError::Unsupported("Waydroid did not report a Wayland display".to_owned())
            })?;
        let path = Path::new(display);
        let socket = if path.is_absolute() {
            path.to_owned()
        } else {
            runtime_dir
                .ok_or_else(|| {
                    EnvError::Unsupported(
                        "XDG_RUNTIME_DIR is needed to locate the Waydroid display".to_owned(),
                    )
                })?
                .join(path)
        };
        if let Some(expected) = &self.display
            && socket != Path::new(expected)
        {
            return Err(EnvError::Unsupported(format!(
                "Waydroid is using {}, expected {expected}",
                socket.display()
            )));
        }
        socket
            .into_os_string()
            .into_string()
            .map_err(|_| EnvError::Unsupported("the Waydroid display path is not UTF-8".to_owned()))
    }

    /// Change the foreground game without using the Linux capture and input unit.
    pub async fn game(&self, address: &str, package: &str, start: bool) -> Result<()> {
        let (action, limit) = if start {
            ("start", super::START_LIMIT)
        } else {
            ("stop", super::STOP_LIMIT)
        };
        super::limited(limit, &format!("the game to {action}"), async {
            run(self.adb(&["connect", address])).await?;
            let shell = |args: &[&str]| {
                let mut command = self.adb(&["-s", address, "shell", "am"]);
                command.args(args);
                run(command)
            };
            if start {
                // Wait for Android to bring the launcher activity to the foreground. Android's
                // shell can report an activity resolution error with a successful exit status.
                let output = shell(&[
                    "start",
                    "-W",
                    "-a",
                    "android.intent.action.MAIN",
                    "-c",
                    "android.intent.category.LAUNCHER",
                    "-p",
                    package,
                ])
                .await?;
                if !output.lines().any(|line| line.trim() == "Status: ok") {
                    return Err(EnvError::Adb {
                        address: address.to_owned(),
                        reason: "Android did not start the game",
                    });
                }
            } else {
                shell(&["force-stop", package]).await?;
            }
            Ok(())
        })
        .await
    }

    /// Prepares adb once the caller holds the lock for this address.
    ///
    /// adb remembers a device after its session has ended, and does not connect to it again as long
    /// as it lists it as offline.
    pub async fn prepare_adb(&self, address: &str, limit: Duration) -> Result<()> {
        super::limited(limit, "adb", self.clear_offline(address)).await
    }

    async fn clear_offline(&self, address: &str) -> Result<()> {
        if !self.is_adb_offline(address).await? {
            return Ok(());
        }
        info!("Disconnecting the offline Waydroid device {address}");
        let disconnected = run(self.adb(&["disconnect", address])).await;
        // It may have disappeared or recovered before that.
        if self.is_adb_offline(address).await? {
            disconnected?;
            return Err(EnvError::Adb {
                address: address.to_owned(),
                reason: "it is still offline after `adb disconnect`",
            });
        }
        Ok(())
    }

    async fn is_adb_offline(&self, address: &str) -> Result<bool> {
        let devices = run(self.adb(&["devices"])).await?;
        let state = devices.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            (fields.next()? == address).then_some(fields.next()?)
        });
        if state == Some("unauthorized") {
            return Err(EnvError::Adb {
                address: address.to_owned(),
                reason: "allow USB debugging in Waydroid first",
            });
        }
        Ok(state == Some("offline"))
    }

    /// Waits until the session has finished booting, and returns its IP address.
    ///
    /// If a query takes too long, `waiting_for` keeps the last known reason.
    async fn wait_until_ready(
        &self,
        start: bool,
        started: &mut bool,
        waiting_for: &mut &str,
    ) -> Result<(Ipv4Addr, Option<String>)> {
        // `waydroid session start` runs as long as its session.
        let mut session: Option<Process> = None;
        let mut stopped_since = None;
        loop {
            let status = self.status_soon().await?;
            // Checked afterwards, because the process may exit during the query.
            let exited = match &mut session {
                Some(process) => process.exit_status()?,
                None => None,
            };
            // It also exits with success if the container service is not available or someone else
            // has just started a session.
            if let Some(exit) = exited {
                *started = false;
                if (!exit.success()
                    || status == Some(Status::Stopped)
                        && stopped_since.get_or_insert_with(Instant::now).elapsed() >= STATUS_DELAY)
                    && let Some(process) = session.take()
                {
                    return Err(process.failed(exit));
                }
            }
            match status {
                None => {}
                Some(Status::Stopped) => {
                    if !start {
                        return Err(EnvError::NotRunning("the Waydroid session".to_owned()));
                    }
                    if session.is_none() {
                        info!("Starting Waydroid session");
                        let mut command = self.waydroid(&["session", "start"]);
                        if let Some(display) = &self.display {
                            command.env("WAYLAND_DISPLAY", display);
                        }
                        session = Some(Process::spawn(command)?);
                        *started = true;
                    }
                    *waiting_for = "the Waydroid session to start";
                }
                Some(Status::Frozen(_)) => {
                    let mut unfreeze = (self.programs)("dbus-send");
                    unfreeze.args([
                        "--system",
                        "--print-reply",
                        "--dest=id.waydro.Container",
                        "/ContainerManager",
                        "id.waydro.ContainerManager.Unfreeze",
                    ]);
                    soon(run(unfreeze)).await?;
                    *waiting_for = "the Waydroid container to unfreeze";
                }
                Some(Status::Starting) => {
                    *waiting_for = "the Waydroid container to get an IP address";
                }
                Some(Status::Running(..)) => {
                    let boot = self.waydroid(&["prop", "get", "sys.boot_completed"]);
                    // The container can freeze again, and before the boot completes, the status may
                    // still show the previous DHCP lease.
                    if soon(run(boot))
                        .await?
                        .is_some_and(|boot| boot.trim() == "1")
                        && let Some(Status::Running(ip, display)) = self.status_soon().await?
                    {
                        return Ok((ip, display));
                    }
                    *waiting_for = "Waydroid to finish booting";
                }
            }
            sleep(POLL_INTERVAL).await;
        }
    }

    async fn is_running(&self) -> Result<bool> {
        Ok(self.status().await? != Status::Stopped)
    }

    /// Stops an active session after its address has been locked.
    pub async fn stop(&self) -> Result<()> {
        info!("Stopping Waydroid session");
        run(self.waydroid(&["session", "stop"])).await?;
        // Waydroid reports success even if it could not stop the container.
        while self.is_running().await? {
            sleep(POLL_INTERVAL).await;
        }
        Ok(())
    }

    async fn status(&self) -> Result<Status> {
        parse_status(&run(self.waydroid(&["status"])).await?)
    }

    /// Query the session without unfreezing it or waiting for Android to boot.
    pub async fn query(&self) -> Result<Status> {
        super::limited(super::QUERY_LIMIT, "`waydroid status`", self.status()).await
    }

    async fn status_soon(&self) -> Result<Option<Status>> {
        soon(self.status()).await
    }

    fn adb(&self, args: &[&str]) -> Command {
        let mut command = (self.programs)(&self.adb);
        command.args(args);
        command
    }

    fn waydroid(&self, args: &[&str]) -> Command {
        let mut command = (self.programs)("waydroid");
        command.args(args);
        command
    }
}

/// Waits for a query, or returns `None` if it takes too long.
async fn soon<T>(query: impl Future<Output = Result<T>>) -> Result<Option<T>> {
    timeout(QUERY_LIMIT, query).await.ok().transpose()
}

#[derive(Debug, PartialEq)]
pub(crate) enum Status {
    Stopped,
    Frozen(Option<Ipv4Addr>),
    /// There is a session, but its container does not run or has no address yet.
    Starting,
    Running(Ipv4Addr, Option<String>),
}

fn parse_status(output: &str) -> Result<Status> {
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
    let container = field("Container:");
    if !matches!(container, Some("FROZEN" | "RUNNING")) {
        return Ok(Status::Starting);
    }
    let ip = match field("IP address:") {
        None | Some("" | "UNKNOWN") => None,
        Some(value) => {
            let ip: Ipv4Addr = value.parse().map_err(|_| unexpected())?;
            if ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() || ip.is_loopback() {
                return Err(unexpected());
            }
            Some(ip)
        }
    };
    match (container, ip) {
        (Some("FROZEN"), ip) => Ok(Status::Frozen(ip)),
        (Some("RUNNING"), Some(ip)) => Ok(Status::Running(
            ip,
            field("Wayland display:").map(str::to_owned),
        )),
        _ => Ok(Status::Starting),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub(super) mod tests {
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
            Status::Running(Ipv4Addr::new(192, 168, 240, 112), None)
        );
        let frozen = "Session: RUNNING\nContainer: FROZEN\nIP address: 192.168.240.112";
        assert_eq!(
            parse_status(frozen).unwrap(),
            Status::Frozen(Some(Ipv4Addr::new(192, 168, 240, 112)))
        );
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
    pub mod fake {
        use std::{fs, path::Path};

        use super::*;
        use crate::env::process::tests::script;

        const LONG: Duration = Duration::from_secs(10);

        /// Keeps its state in files: `session`, `container`, `ip` and `booted`, and `adb` with the
        /// lines of `adb devices`, which `disconnect` replaces.
        ///
        /// Every call except queries is appended to `calls`.
        const WAYDROID: &str = r#"
case "$0 $*" in
    "waydroid status" | "waydroid prop"* | "/custom path/adb devices") ;;
    *) echo "$0 $*" >> calls ;;
esac
case "$0 $*" in
    "waydroid status")
        if test -f session; then
            printf 'Session:\tRUNNING\nContainer:\t%s\n' "$(cat container)"
            printf 'IP address:\t%s\n' "$(cat ip)"
            printf 'Wayland display:\twayland-test\n'
        else
            printf 'Session:\tSTOPPED\n'
        fi ;;
    "waydroid prop get sys.boot_completed") if test -f booted; then echo 1; fi ;;
    "waydroid session start")
        . ./start
        while test -f session; do sleep 0.05; done ;;
    "waydroid session stop") . ./stop ;;
    "dbus-send --system "*Unfreeze) echo RUNNING > container ;;
    "/custom path/adb devices")
        echo List of devices attached
        if test -f adb; then cat adb; fi ;;
    "/custom path/adb disconnect "*) . ./disconnect ;;
    "/custom path/adb connect 192.168.240.112:5555") ;;
    "/custom path/adb -s 192.168.240.112:5555 shell am start -W "*) echo "Status: ok" ;;
    "/custom path/adb -s 192.168.240.112:5555 shell am force-stop "*) ;;
    *) exit 2 ;;
esac"#;

        pub const START: &str = "echo RUNNING > container; echo 192.168.240.112 > ip; \
                             touch booted; touch session";

        pub struct Fake {
            dir: tempfile::TempDir,
            pub waydroid: Waydroid,
        }

        impl Fake {
            pub fn stopped(start: &str) -> Self {
                let dir = tempfile::tempdir().unwrap();
                let programs = script(dir.path(), WAYDROID);
                let fake = Self {
                    dir,
                    waydroid: Waydroid {
                        programs,
                        adb: "/custom path/adb".to_owned(),
                        display: None,
                    },
                };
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

            fn path(&self) -> &Path {
                self.dir.path()
            }

            pub(crate) fn write(&self, name: &str, content: &str) {
                fs::write(self.path().join(name), content).unwrap();
            }

            pub fn calls(&self) -> String {
                fs::read_to_string(self.path().join("calls")).unwrap_or_default()
            }

            /// Returns the address and whether this has started the session.
            async fn ensure_running(&self, start: bool, limit: Duration) -> Result<(String, bool)> {
                let mut started = false;
                let result = self.waydroid.ensure_running(start, &mut started, limit);
                Ok((result.await?.0, started))
            }

            async fn is_running(&self) -> bool {
                self.waydroid.is_running().await.unwrap()
            }
        }

        fn ready(started: bool) -> (String, bool) {
            ("192.168.240.112:5555".to_owned(), started)
        }

        #[tokio::test]
        async fn already_running() {
            let fake = Fake::running("RUNNING", "192.168.240.112");
            for start in [true, false] {
                let result = fake.ensure_running(start, LONG).await;
                assert_eq!(result.unwrap(), ready(false));
            }
            assert!(fake.is_running().await);
            assert_eq!(fake.calls(), "");
        }

        #[tokio::test]
        async fn frozen_session_is_running() {
            let fake = Fake::running("FROZEN", "192.168.240.112");
            assert!(fake.is_running().await);
            assert_eq!(fake.calls(), "");

            let result = fake.ensure_running(false, LONG).await;
            assert_eq!(result.unwrap(), ready(false));
            assert!(fake.calls().starts_with("dbus-send "));
        }

        #[tokio::test]
        async fn started() {
            // The status shows the address of the last session until this one has booted.
            let fake = Fake::stopped(
                "echo RUNNING > container; echo 192.168.240.100 > ip; touch session; sleep 0.7; \
                 echo 192.168.240.112 > ip; touch booted",
            );
            let result = fake.ensure_running(true, LONG).await;
            assert_eq!(result.unwrap(), ready(true));
            let result = fake.ensure_running(true, LONG).await;
            assert_eq!(result.unwrap(), ready(false));
            assert_eq!(fake.calls(), "waydroid session start\n");
        }

        #[tokio::test]
        async fn started_by_someone_else_at_the_same_time() {
            let fake = Fake::stopped(&format!("{START}; echo Session is already running; exit 0"));
            let result = fake.ensure_running(true, LONG).await;
            assert_eq!(result.unwrap(), ready(false));

            // The other session is not visible yet when the command exits.
            let fake = Fake::stopped(&format!("(sleep 1; {START}) & exit 0"));
            let result = fake.ensure_running(true, LONG).await;
            assert_eq!(result.unwrap(), ready(false));
            assert_eq!(fake.calls(), "waydroid session start\n");
        }

        #[tokio::test]
        async fn start_exits_during_a_query() {
            let dir = tempfile::tempdir().unwrap();
            let waydroid = Waydroid {
                programs: script(
                    dir.path(),
                    r#"
case "$0 $*" in
    "waydroid status")
        if test -f session; then
            touch querying
            until test -f exiting; do sleep 0.05; done
            sleep 0.2
            printf 'Session: RUNNING\nContainer: RUNNING\nIP address: 192.168.240.112\n'
        else
            echo 'Session: STOPPED'
        fi ;;
    "waydroid prop get sys.boot_completed") echo 1 ;;
    "waydroid session start")
        touch session
        until test -f querying; do sleep 0.05; done
        touch exiting ;;
esac"#,
                ),
                adb: "adb".to_owned(),
                display: None,
            };
            let mut started = false;
            let address = waydroid.ensure_running(true, &mut started, LONG).await;
            assert_eq!((address.unwrap().0, started), ready(false));
        }

        #[tokio::test]
        async fn start_not_allowed() {
            let fake = Fake::stopped(START);
            let result = fake.ensure_running(false, LONG).await;
            assert!(matches!(result, Err(EnvError::NotRunning(_))));
            assert!(!fake.is_running().await);
            assert_eq!(fake.calls(), "");
        }

        #[tokio::test]
        async fn start_refused() {
            // Without the container service, Waydroid reports success.
            for code in [0, 1] {
                let message = "WayDroid container is not listening";
                let fake = Fake::stopped(&format!("echo {message} >&2; exit {code}"));
                let mut started = false;
                let result = fake.waydroid.ensure_running(true, &mut started, LONG).await;
                assert!(
                    matches!(
                        &result,
                        Err(EnvError::Failed { status, output, .. })
                            if status.code() == Some(code) && output == message
                    ),
                    "{result:?}"
                );
                assert!(!started);
            }
        }

        #[tokio::test]
        async fn time_out() {
            for (ip, expected) in [("UNKNOWN", "IP address"), ("192.168.240.112", "booting")] {
                let fake = Fake::running("RUNNING", ip);
                fs::remove_file(fake.path().join("booted")).unwrap();
                let result = fake.ensure_running(true, Duration::from_secs(1)).await;
                assert!(
                    matches!(&result, Err(EnvError::TimedOut { what, .. }) if what.contains(expected)),
                    "{result:?}"
                );
            }
        }

        #[tokio::test]
        async fn hanging_status() {
            let dir = tempfile::tempdir().unwrap();
            let waydroid = Waydroid {
                programs: script(dir.path(), "exec sleep 10"),
                adb: "adb".to_owned(),
                display: None,
            };
            let limit = Duration::from_millis(300);
            let result = waydroid.ensure_running(true, &mut false, limit).await;
            assert!(
                matches!(&result, Err(EnvError::TimedOut { what, .. }) if what == "`waydroid status`"),
                "{result:?}"
            );
        }

        #[tokio::test]
        async fn adb_state() {
            const DISCONNECT: &str = "/custom path/adb disconnect 192.168.240.112:5555\n";
            let still_offline = "still offline after `adb disconnect`";
            for (state, disconnect, calls, error) in [
                ("192.168.240.112:5555\tdevice", "exit 2", "", None),
                ("192.168.240.112:55550\toffline", "exit 2", "", None),
                (
                    "192.168.240.112:5555\tunauthorized",
                    "exit 2",
                    "",
                    Some("allow USB debugging"),
                ),
                (
                    "192.168.240.112:5555\toffline\r",
                    ": > adb",
                    DISCONNECT,
                    None,
                ),
                (
                    "192.168.240.112:5555\toffline",
                    "exit 0",
                    DISCONNECT,
                    Some(still_offline),
                ),
                (
                    "192.168.240.112:5555\toffline",
                    "echo no such device; exit 7",
                    DISCONNECT,
                    Some("(exit status: 7): no such device"),
                ),
                // Someone else was faster.
                (
                    "192.168.240.112:5555\toffline",
                    ": > adb; exit 7",
                    DISCONNECT,
                    None,
                ),
            ] {
                let fake = Fake::running("RUNNING", "192.168.240.112");
                fake.write("adb", state);
                fake.write("disconnect", disconnect);
                let result = fake
                    .waydroid
                    .prepare_adb("192.168.240.112:5555", LONG)
                    .await;
                match (result, error) {
                    (Ok(()), None) => {}
                    (Err(error), Some(expected)) => {
                        let error = error.to_string();
                        assert!(error.contains(expected), "{error}");
                    }
                    (result, _) => panic!("{state:?}, {disconnect:?}: {result:?}"),
                }
                assert_eq!(fake.calls(), calls);
            }
        }

        #[tokio::test]
        async fn hanging_adb() {
            let fake = Fake::running("RUNNING", "192.168.240.112");
            fake.write("adb", "192.168.240.112:5555\toffline");
            fake.write("disconnect", "exec sleep 10");
            let result = fake
                .waydroid
                .prepare_adb("192.168.240.112:5555", Duration::from_secs(2))
                .await;
            assert!(
                matches!(&result, Err(EnvError::TimedOut { what, .. }) if what == "adb"),
                "{result:?}"
            );
        }

        #[tokio::test]
        async fn cancelled_start_leaves_the_session() {
            let fake = Fake::stopped("echo RUNNING > container; echo UNKNOWN > ip; touch session");
            let mut started = false;
            tokio::select! {
                result = fake.waydroid.ensure_running(true, &mut started, LONG) => {
                    panic!("{result:?}");
                }
                () = async {
                    while !fake.is_running().await {
                        sleep(Duration::from_millis(20)).await;
                    }
                } => {}
            }
            assert!(started);
            sleep(Duration::from_millis(200)).await;
            assert!(fake.is_running().await);
            assert_eq!(fake.calls(), "waydroid session start\n");
        }

        #[tokio::test]
        async fn stop() {
            let fake = Fake::running("FROZEN", "192.168.240.112");
            fake.waydroid.stop().await.unwrap();
            assert!(!fake.is_running().await);
            assert_eq!(fake.calls(), "waydroid session stop\n");
        }

        #[tokio::test]
        async fn stop_without_effect() {
            let fake = Fake::running("RUNNING", "192.168.240.112");
            fake.write("stop", "exit 0");
            let result = timeout(Duration::from_millis(700), fake.waydroid.stop()).await;
            assert!(result.is_err(), "{result:?}");
        }
    }
}
