use std::{net::Ipv4Addr, time::Duration};

use log::info;
use maa_run_types::{AdbConnection, AdbTouchMode, Connection, Controller};
use maa_types::ClientType;
use tokio::{
    process::Command,
    time::{sleep, timeout},
};

use super::{
    CloseAction, DeviceBackend, EnvError, Result, Step,
    process::{Process, Programs, run},
};

const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// The time after which a query is repeated while waiting for the session.
const QUERY_LIMIT: Duration = Duration::from_secs(3);

pub(super) struct Waydroid {
    pub(super) programs: Programs,
    pub(super) client_type: ClientType,
    pub(super) adb: String,
    pub(super) adb_lite: bool,
    pub(super) config: String,
    pub(super) touch_mode: AdbTouchMode,
}

impl DeviceBackend for Waydroid {
    fn connection(&self) -> Step<'_, Connection> {
        Box::pin(async { Ok(self.at(self.address().await?)) })
    }

    fn ensure_env<'a>(&'a self, allow_start: bool, started: &'a mut bool) -> Step<'a, Connection> {
        Box::pin(async move {
            let address = self
                .ensure_running(allow_start, started, super::START_LIMIT)
                .await?;
            Ok(self.at(address))
        })
    }

    fn start_game(&self) -> Step<'_, bool> {
        Box::pin(async move {
            let launch = self.waydroid(&["app", "launch", self.client_type.to_package()]);
            super::limited(super::START_LIMIT, "the game to start", run(launch)).await?;
            Ok(false)
        })
    }

    fn prepare_connection<'a>(&'a self, controller: &'a Controller) -> Step<'a> {
        Box::pin(async move {
            if let Controller::Adb(controller) = controller {
                self.prepare_adb(&controller.adb.address).await?;
            }
            Ok(())
        })
    }

    fn close_game(&self) -> Step<'_, (Connection, CloseAction)> {
        Box::pin(async move {
            let address = self.address().await?;
            self.force_stop(&address).await?;
            Ok((self.at(address), CloseAction::Closed))
        })
    }

    fn stop_env(&self) -> Step<'_> {
        Box::pin(super::limited(
            super::STOP_LIMIT,
            "the Waydroid session to stop",
            self.stop(),
        ))
    }
}

impl Waydroid {
    fn at(&self, address: String) -> Connection {
        let adb = AdbConnection {
            adb_path: self.adb.clone(),
            address,
            adb_lite: self.adb_lite,
        };
        Connection {
            client_type: self.client_type,
            controller: super::adb(adb, &self.config, self.touch_mode),
        }
    }

    async fn ensure_running(
        &self,
        start: bool,
        started: &mut bool,
        limit: Duration,
    ) -> Result<String> {
        let mut waiting_for = "`waydroid status`";
        let ready = self.wait_until_ready(start, started, &mut waiting_for);
        let ip = timeout(limit, ready)
            .await
            .map_err(|_| EnvError::TimedOut {
                what: waiting_for.to_owned(),
                limit,
            })??;
        Ok(format!("{ip}:5555"))
    }

    /// Reads the current address without waiting for boot or waking up the container.
    async fn address(&self) -> Result<String> {
        match super::limited(QUERY_LIMIT, "`waydroid status`", self.status()).await? {
            Status::Running(ip) | Status::Frozen(Some(ip)) => Ok(format!("{ip}:5555")),
            Status::Stopped => Err(EnvError::NotRunning("the Waydroid session".to_owned())),
            Status::Starting | Status::Frozen(None) => Err(EnvError::UnexpectedStatus(
                "Waydroid did not report an IP address".to_owned(),
            )),
        }
    }

    async fn force_stop(&self, address: &str) -> Result<()> {
        super::limited(super::STOP_LIMIT, "the game to close", async {
            self.prepare_adb(address).await?;
            run(self.adb(&["connect", address])).await?;
            let package = self.client_type.to_package();
            let close = self.adb(&["-s", address, "shell", "am", "force-stop", package]);
            run(close).await?;
            Ok(())
        })
        .await
    }

    /// Waydroid can reuse an IP while adb still lists the previous session as offline.
    /// Then `adb connect` may report "already connected" but MaaCore fails to read the UUID (#670).
    async fn prepare_adb(&self, address: &str) -> Result<()> {
        super::limited(super::QUERY_LIMIT, "adb", self.disconnect_offline(address)).await
    }

    async fn disconnect_offline(&self, address: &str) -> Result<()> {
        if !self.is_adb_offline(address).await? {
            return Ok(());
        }
        info!("Disconnecting the offline Waydroid device {address}");
        let disconnected = run(self.adb(&["disconnect", address])).await;
        // The entry may disappear before disconnect runs, or remain offline even if it succeeds.
        // Check the device list again before deciding whether the command failed.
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
    ) -> Result<Ipv4Addr> {
        // `waydroid session start` runs as long as its session.
        let mut session: Option<Process> = None;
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
                if (!exit.success() || status == Some(Status::Stopped))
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
                        session = Some(Process::spawn(self.waydroid(&["session", "start"]))?);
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
                Some(Status::Running(_)) => {
                    let boot = self.waydroid(&["prop", "get", "sys.boot_completed"]);
                    // The container can freeze again, and before the boot completes, the status may
                    // still show the previous DHCP lease.
                    if soon(run(boot))
                        .await?
                        .is_some_and(|boot| boot.trim() == "1")
                        && let Some(Status::Running(ip)) = self.status_soon().await?
                    {
                        return Ok(ip);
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

    async fn stop(&self) -> Result<()> {
        if !self.is_running().await? {
            return Ok(());
        }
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
enum Status {
    Stopped,
    Frozen(Option<Ipv4Addr>),
    /// There is a session, but its container does not run or has no address yet.
    Starting,
    Running(Ipv4Addr),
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
    match field("Container:") {
        Some("FROZEN") => {
            return Ok(Status::Frozen(
                field("IP address:").and_then(|ip| ip.parse().ok()),
            ));
        }
        Some("RUNNING") => {}
        _ => return Ok(Status::Starting),
    }
    let ip: Ipv4Addr = match field("IP address:") {
        None | Some("" | "UNKNOWN") => return Ok(Status::Starting),
        Some(ip) => ip.parse().map_err(|_| unexpected())?,
    };
    Ok(Status::Running(ip))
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
            Status::Running(Ipv4Addr::new(192, 168, 240, 112))
        );
        let frozen = "Session: RUNNING\nContainer: FROZEN\nIP address: 192.168.240.112";
        assert_eq!(
            parse_status(frozen).unwrap(),
            Status::Frozen(Some(Ipv4Addr::new(192, 168, 240, 112)))
        );
        let container_stopped = "Session: RUNNING\nContainer: STOPPED\nIP address: UNKNOWN";
        assert_eq!(parse_status(container_stopped).unwrap(), Status::Starting);

        for ip in ["invalid", "192.168.240.112:5555"] {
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
        use crate::{
            env::process::tests::script,
            testing::{Program, waydroid_spec},
        };

        const LONG: Duration = Duration::from_secs(10);

        /// Keeps its state in files: `session`, `container`, `ip` and `booted`, and `adb` with the
        /// lines of `adb devices`, which `disconnect` replaces.
        ///
        /// Every call except queries is appended to `calls`.
        const WAYDROID: &str = r#"
case "$0 $*" in
    "waydroid status" | "waydroid prop"* | "/custom path/adb devices") echo "$0 $*" >> queries ;;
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
    "waydroid app launch "*) test -f session && test ! -f launch_failed ;;
    "dbus-send --system "*Unfreeze) echo RUNNING > container ;;
    "/custom path/adb devices")
        echo List of devices attached
        if test -f adb; then cat adb; fi ;;
    "/custom path/adb disconnect "*) . ./disconnect ;;
    "/custom path/adb connect "*) echo "$2" > address ;;
    "/custom path/adb -s "*)
        test "$2" = "$(cat address)"
        test "$2" = "$(cat ip):5555"
        test "$5" = force-stop
        test ! -f sticky ;;
    *) exit 2 ;;
esac"#;

        pub const START: &str = "echo RUNNING > container; echo 192.168.240.112 > ip; \
                             touch booted; touch session";

        pub struct Fake {
            dir: tempfile::TempDir,
            waydroid: Waydroid,
        }

        fn waydroid(programs: Programs) -> Waydroid {
            Waydroid {
                programs,
                client_type: ClientType::YoStarEN,
                adb: "/custom path/adb".to_owned(),
                adb_lite: false,
                config: "Waydroid".to_owned(),
                touch_mode: Default::default(),
            }
        }

        impl Fake {
            pub fn stopped(start: &str) -> Self {
                let dir = tempfile::tempdir().unwrap();
                let programs = script(dir.path(), WAYDROID);
                let fake = Self {
                    dir,
                    waydroid: waydroid(programs),
                };
                fake.write("start", start);
                fake.write("stop", "rm session");
                fake
            }

            pub fn running(container: &str, ip: &str) -> Self {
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

            pub fn write(&self, name: &str, content: &str) {
                fs::write(self.path().join(name), content).unwrap();
            }

            pub fn open(&self, program: &Program) -> crate::Device {
                let programs = self.waydroid.programs.clone();
                program
                    .executor
                    .open_with(waydroid_spec(), programs)
                    .unwrap()
            }

            pub fn queries(&self) -> String {
                fs::read_to_string(self.path().join("queries")).unwrap_or_default()
            }

            pub fn calls(&self) -> String {
                fs::read_to_string(self.path().join("calls")).unwrap_or_default()
            }

            /// Returns the address and whether this has started the session.
            async fn ensure_running(&self, start: bool, limit: Duration) -> Result<(String, bool)> {
                let mut started = false;
                let result = self.waydroid.ensure_running(start, &mut started, limit);
                Ok((result.await?, started))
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
        }

        #[tokio::test]
        async fn start_exits_during_a_query() {
            let dir = tempfile::tempdir().unwrap();
            let waydroid = waydroid(script(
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
            ));
            let mut started = false;
            let address = waydroid.ensure_running(true, &mut started, LONG).await;
            assert_eq!((address.unwrap(), started), ready(false));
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
            let waydroid = waydroid(script(dir.path(), "exec sleep 10"));
            let limit = Duration::from_millis(300);
            let result = waydroid.ensure_running(true, &mut false, limit).await;
            assert!(
                matches!(&result, Err(EnvError::TimedOut { what, .. }) if what == "`waydroid status`"),
                "{result:?}"
            );
        }

        #[tokio::test]
        async fn resolved_connection() {
            let fake = Fake::running("RUNNING", "192.168.240.112");
            let settings = maa_run_types::DeviceKind::Waydroid {
                adb_path: "/custom path/adb".into(),
                adb_lite: true,
                config: "Custom".into(),
                touch_mode: AdbTouchMode::MiniTouch,
            };
            let client = ClientType::Bilibili;
            let device =
                crate::env::backend(settings, client, fake.waydroid.programs.clone()).unwrap();
            let connection = device.connection().await.unwrap();
            assert_eq!(connection.client_type, client);
            let Controller::Adb(controller) = connection.controller else {
                unreachable!()
            };
            assert_eq!(controller.adb.address, "192.168.240.112:5555");
            assert_eq!(controller.adb.adb_path, "/custom path/adb");
            assert!(controller.adb.adb_lite);
            assert_eq!(controller.config, "Custom");
            assert_eq!(controller.touch_mode, AdbTouchMode::MiniTouch);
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
                let result = fake.waydroid.prepare_adb("192.168.240.112:5555").await;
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
            fake.write("disconnect", "exec sleep 30");
            let result = fake.waydroid.prepare_adb("192.168.240.112:5555").await;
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
            // Nothing to do the second time.
            fake.waydroid.stop().await.unwrap();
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
