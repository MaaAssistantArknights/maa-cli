use std::{env, time::Duration};

use log::{info, warn};
use maa_run_types::{Connection, Controller, PlayTools};
use maa_types::ClientType;
use tokio::{
    net::TcpStream,
    time::{sleep, timeout},
};

use super::{
    CloseAction, DeviceBackend, EnvError, Result, START_LIMIT, Step, limited,
    process::{Programs, run},
};

const CONNECT_LIMIT: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

pub(crate) struct PlayCover {
    pub(super) programs: Programs,
    pub(super) client_type: ClientType,
    pub(super) play: PlayTools,
}

impl DeviceBackend for PlayCover {
    fn connection(&self) -> Step<'_, Connection> {
        Box::pin(async {
            Ok(Connection {
                client_type: self.client_type,
                controller: Controller::PlayTools(self.play.clone()),
            })
        })
    }

    fn start_game(&self) -> Step<'_, bool> {
        Box::pin(async move {
            if self.is_running().await {
                return Ok(false);
            }
            let bundle_id = bundle_id(self.client_type)?;
            if !cfg!(target_os = "macos") {
                return Err(EnvError::Unsupported(
                    "PlayCover games can only be started on macOS".to_owned(),
                ));
            }
            self.start(bundle_id, START_LIMIT).await?;
            Ok(true)
        })
    }

    fn close_game(&self) -> Step<'_, (Connection, CloseAction)> {
        Box::pin(async {
            if !self.is_running().await {
                return Err(EnvError::NotRunning(format!(
                    "the PlayCover game at {}",
                    self.play.address
                )));
            }
            Ok((self.connection().await?, CloseAction::MaaCore))
        })
    }
}

impl PlayCover {
    /// Returns whether PlayTools accepts connections, which it does once the game has a window.
    async fn is_running(&self) -> bool {
        let connect = timeout(CONNECT_LIMIT, TcpStream::connect(&self.play.address));
        matches!(connect.await, Ok(Ok(_)))
    }

    /// Starts the game and waits until it accepts connections.
    async fn start(&self, bundle_id: &str, limit: Duration) -> Result<()> {
        let what = format!("the PlayCover game to start at {}", self.play.address);
        limited(limit, &what, async {
            self.open(bundle_id).await?;
            while !self.is_running().await {
                sleep(POLL_INTERVAL).await;
            }
            Ok(())
        })
        .await
    }

    async fn open(&self, bundle_id: &str) -> Result<()> {
        if let Some(home) = env::home_dir() {
            let app = home
                .join("Library/Containers/io.playcover.PlayCover/Applications")
                .join(format!("{bundle_id}.app"));
            info!("Starting {}", app.display());
            let mut open = (self.programs)("open");
            open.arg("-a").arg(app);
            match run(open).await {
                Err(error @ EnvError::Failed { .. }) => warn!("{error}, trying the bundle ID"),
                result => return result.map(drop),
            }
        }
        info!("Starting {bundle_id}");
        let mut open = (self.programs)("open");
        open.args(["-b", bundle_id]);
        run(open).await.map(drop)
    }
}

fn bundle_id(client_type: ClientType) -> Result<&'static str> {
    match client_type {
        ClientType::Official => Ok("com.hypergryph.arknights"),
        ClientType::Bilibili => Err(EnvError::Unsupported(format!(
            "client {client_type} is not available on the App Store"
        ))),
        ClientType::Txwy => Ok("tw.txwy.ios.arknights"),
        ClientType::YoStarEN => Ok("com.YoStarEN.Arknights"),
        ClientType::YoStarJP => Ok("com.YoStarJP.Arknights"),
        ClientType::YoStarKR => Ok("com.YoStarKR.Arknights"),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::net::TcpListener;

    use super::*;
    use crate::env::process;

    fn game(address: String) -> PlayCover {
        PlayCover {
            programs: process::system(),
            client_type: ClientType::Bilibili,
            play: PlayTools {
                address,
                screencap_mode: Default::default(),
            },
        }
    }

    /// Refuses connections. A port that was just released may still accept them, as long as a
    /// process that another test is starting has a copy of the listener.
    const UNUSED_ADDRESS: &str = "127.0.0.1:1";

    #[tokio::test]
    async fn already_running() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let game = game(listener.local_addr().unwrap().to_string());
        assert!(!game.start_game().await.unwrap());
        assert!(matches!(
            game.close_game().await,
            Ok((_, CloseAction::MaaCore))
        ));
    }

    #[tokio::test]
    async fn not_running() {
        let game = game(UNUSED_ADDRESS.to_owned());
        assert!(
            matches!(game.close_game().await, Err(EnvError::NotRunning(what)) if what.contains(&game.play.address))
        );
        // This client cannot be started, so a mistake does not open the real game.
        assert!(matches!(
            game.start_game().await,
            Err(EnvError::Unsupported(_))
        ));
    }

    #[cfg(unix)]
    mod fake {
        use std::fs;

        use super::*;
        use crate::env::process::tests::script;

        const LONG: Duration = Duration::from_secs(10);

        fn game(open: Programs, address: String) -> PlayCover {
            PlayCover {
                programs: open,
                ..super::game(address)
            }
        }

        #[tokio::test]
        async fn started_by_path() {
            let dir = tempfile::tempdir().unwrap();
            let open = script(dir.path(), r#"echo "$0 $*" >> calls"#);
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let game = game(open, listener.local_addr().unwrap().to_string());
            drop(listener);
            let listen = async {
                sleep(Duration::from_millis(300)).await;
                TcpListener::bind(&game.play.address).unwrap()
            };
            let (result, _listener) = tokio::join!(game.start("com.example", LONG), listen);
            result.unwrap();

            let calls = fs::read_to_string(dir.path().join("calls")).unwrap();
            assert_eq!(calls.lines().count(), 1);
            assert!(calls.starts_with("open -a "), "{calls}");
            assert!(calls.ends_with("/com.example.app\n"), "{calls}");
        }

        #[tokio::test]
        async fn started_by_bundle_id() {
            let dir = tempfile::tempdir().unwrap();
            let open = script(
                dir.path(),
                r#"test "$1" = -b || exit 1; echo "$0 $*" > calls"#,
            );
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let game = game(open, listener.local_addr().unwrap().to_string());
            game.start("com.example", LONG).await.unwrap();
            let calls = fs::read_to_string(dir.path().join("calls")).unwrap();
            assert_eq!(calls, "open -b com.example\n");
        }

        #[tokio::test]
        async fn not_installed() {
            let dir = tempfile::tempdir().unwrap();
            let open = script(dir.path(), "echo 'Unable to find application' >&2; exit 1");
            let game = game(open, UNUSED_ADDRESS.to_owned());
            assert!(matches!(
                game.start("com.example", LONG).await,
                Err(EnvError::Failed { output, .. }) if output == "Unable to find application"
            ));
        }

        #[tokio::test]
        async fn never_ready() {
            let dir = tempfile::tempdir().unwrap();
            for body in ["true", "exec sleep 10"] {
                let game = game(script(dir.path(), body), UNUSED_ADDRESS.to_owned());
                let result = game.start("com.example", Duration::from_secs(1)).await;
                assert!(matches!(result, Err(EnvError::TimedOut { .. })));
            }
        }
    }
}
