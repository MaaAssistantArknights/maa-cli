use std::{env, net::TcpStream, sync::mpsc, thread, time::Duration};

use log::{info, warn};
use maa_types::ClientType;

use super::{
    EnvError, Wait,
    process::{Programs, run},
};

const CONNECT_LIMIT: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

pub(super) fn bundle_id(client_type: ClientType) -> Result<&'static str, EnvError> {
    match client_type {
        ClientType::Official => Ok("com.hypergryph.arknights"),
        ClientType::Bilibili => Err(EnvError::Unsupported(format!(
            "Client {client_type} is not available on the App Store"
        ))),
        ClientType::Txwy => Ok("tw.txwy.ios.arknights"),
        ClientType::YoStarEN => Ok("com.YoStarEN.Arknights"),
        ClientType::YoStarJP => Ok("com.YoStarJP.Arknights"),
        ClientType::YoStarKR => Ok("com.YoStarKR.Arknights"),
    }
}

/// Whether PlayTools accepts connections, which it does once the game has a window.
pub(super) fn is_running(address: &str, wait: &Wait) -> Result<bool, EnvError> {
    let (sender, receiver) = mpsc::channel();
    let target = address.to_owned();
    // Resolving the address cannot be interrupted, so the thread is left behind if it takes long.
    thread::spawn(move || sender.send(TcpStream::connect(target).is_ok()));

    let attempt = wait.at_most(CONNECT_LIMIT);
    loop {
        if let Ok(connected) = receiver.recv_timeout(Wait::STEP) {
            return Ok(connected);
        }
        match attempt.check("a connection") {
            Err(EnvError::TimedOut { .. }) => return Ok(false),
            result => result?,
        }
    }
}

/// Start the game and wait until it accepts connections.
pub(super) fn start(
    programs: Programs,
    bundle_id: &str,
    address: &str,
    wait: &Wait,
) -> Result<(), EnvError> {
    open(programs, bundle_id, wait)?;
    let what = format!("the PlayCover game to accept connections at {address}");
    while !is_running(address, wait)? {
        wait.sleep(POLL_INTERVAL, &what)?;
    }
    Ok(())
}

fn open(programs: Programs, bundle_id: &str, wait: &Wait) -> Result<(), EnvError> {
    if let Some(home) = env::home_dir() {
        let app = home
            .join("Library/Containers/io.playcover.PlayCover/Applications")
            .join(format!("{bundle_id}.app"));
        info!("Starting {}", app.display());
        let mut open = programs("open");
        open.arg("-a").arg(app);
        match run(open, wait) {
            Err(error @ EnvError::Failed { .. }) => warn!("{error}, trying the bundle ID"),
            result => return result.map(drop),
        }
    }
    info!("Starting {bundle_id}");
    let mut open = programs("open");
    open.args(["-b", bundle_id]);
    run(open, wait).map(drop)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub(super) mod tests {
    use std::net::TcpListener;

    use super::*;

    /// An address that refuses connections until someone binds it.
    pub fn unused_address() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().to_string()
    }

    #[test]
    fn bundle_ids() {
        assert_eq!(
            bundle_id(ClientType::Txwy).unwrap(),
            "tw.txwy.ios.arknights"
        );
        assert!(matches!(
            bundle_id(ClientType::Bilibili),
            Err(EnvError::Unsupported(_))
        ));
    }

    #[cfg(unix)]
    mod fake {
        use std::{
            fs,
            process::Command,
            sync::atomic::{AtomicBool, Ordering},
            time::Instant,
        };

        use super::*;
        use crate::env::process::tests::script;

        #[test]
        fn started_by_path() {
            let dir = tempfile::tempdir().unwrap();
            let open = script(dir.path(), r#"echo "$0 $*" >> calls"#);
            let address = unused_address();

            let listener = thread::spawn({
                let address = address.clone();
                move || {
                    thread::sleep(Duration::from_millis(300));
                    TcpListener::bind(address).unwrap()
                }
            });
            let wait = Wait::new(Duration::from_secs(10), None);
            start(&open, "com.example", &address, &wait).unwrap();
            assert!(listener.is_finished());

            let calls = fs::read_to_string(dir.path().join("calls")).unwrap();
            assert_eq!(calls.lines().count(), 1);
            assert!(calls.starts_with("open -a "), "{calls}");
            assert!(calls.ends_with("/com.example.app\n"), "{calls}");
        }

        #[test]
        fn started_by_bundle_id() {
            let dir = tempfile::tempdir().unwrap();
            let open = script(
                dir.path(),
                r#"test "$1" = -b || exit 1; echo "$0 $*" > calls"#,
            );
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap().to_string();
            let wait = Wait::new(Duration::from_secs(10), None);
            start(&open, "com.example", &address, &wait).unwrap();
            let calls = fs::read_to_string(dir.path().join("calls")).unwrap();
            assert_eq!(calls, "open -b com.example\n");
        }

        #[test]
        fn not_installed() {
            let dir = tempfile::tempdir().unwrap();
            let open = script(dir.path(), "echo 'Unable to find application' >&2; exit 1");
            let wait = Wait::new(Duration::from_secs(10), None);
            let error = start(&open, "com.example", &unused_address(), &wait).unwrap_err();
            assert!(matches!(
                error,
                EnvError::Failed { output, .. } if output == "Unable to find application"
            ));
        }

        fn time_out(open: &dyn Fn(&str) -> Command, expected: &str) {
            let started = Instant::now();
            let wait = Wait::new(Duration::from_millis(1_500), None);
            let error = start(open, "com.example", &unused_address(), &wait).unwrap_err();
            assert!(started.elapsed() < Duration::from_secs(5));
            assert!(
                matches!(&error, EnvError::TimedOut { what, .. } if what.contains(expected)),
                "{error}"
            );
        }

        #[test]
        fn never_ready() {
            let dir = tempfile::tempdir().unwrap();
            time_out(&script(dir.path(), "true"), "accept connections at 127.");
        }

        #[test]
        fn open_hangs() {
            let dir = tempfile::tempdir().unwrap();
            time_out(&script(dir.path(), "exec sleep 10"), "open -a");
        }

        #[test]
        fn cancelled() {
            let dir = tempfile::tempdir().unwrap();
            let open = script(dir.path(), "true");
            let cancelled = AtomicBool::new(false);
            let wait = Wait::new(Duration::from_secs(10), Some(&cancelled));
            thread::scope(|scope| {
                scope.spawn(|| {
                    thread::sleep(Duration::from_millis(300));
                    cancelled.store(true, Ordering::Relaxed);
                });
                let started = Instant::now();
                assert!(matches!(
                    start(&open, "com.example", &unused_address(), &wait),
                    Err(EnvError::Cancelled)
                ));
                assert!(started.elapsed() < Duration::from_secs(1));
            });
        }
    }
}
