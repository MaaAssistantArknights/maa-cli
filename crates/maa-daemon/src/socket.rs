//! The entry point for clients on this computer.

use std::{
    fs::{self, File, TryLockError},
    io,
    path::Path,
};

pub(crate) use platform::ClientStream;

/// The entry point of a daemon, of which there is only one for each state directory.
///
/// It accepts no requests from other users or computers.
pub struct Listener {
    server: platform::Server,
    /// The proof that no other daemon uses the state directory. It is the last field, so that it
    /// is unlocked after the entry point has disappeared.
    _lock: Lock,
}

struct Lock(File);

impl Drop for Lock {
    fn drop(&mut self) {
        // Closing the file is not enough: a process that is just being started by another thread
        // still has a copy of it.
        let _ = self.0.unlock();
    }
}

impl Listener {
    /// Creates the entry point in a state directory, which is created if necessary.
    ///
    /// It must be called within a Tokio runtime with I/O enabled.
    ///
    /// # Errors
    ///
    /// Returns [`AddrInUse`](io::ErrorKind::AddrInUse) if another daemon uses this directory, and
    /// other errors if the entry point could not be created.
    pub fn bind(state_dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(state_dir)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(state_dir.join("daemon.lock"))?;
        lock.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => {
                io::Error::new(io::ErrorKind::AddrInUse, "another daemon is running")
            }
            TryLockError::Error(error) => error,
        })?;
        let lock = Lock(lock);
        let server = platform::Server::bind(state_dir)?;
        Ok(Self {
            server,
            _lock: lock,
        })
    }

    /// Waits for the next client.
    pub(crate) async fn accept(&mut self) -> io::Result<platform::ServerStream> {
        self.server.accept().await
    }
}

/// Connects to the daemon that uses this state directory.
///
/// Returns `None` if there is none.
///
/// # Errors
///
/// Returns an error if there may be one, but the connection failed.
pub(crate) async fn connect(state_dir: &Path) -> io::Result<Option<ClientStream>> {
    platform::connect(state_dir).await
}

#[cfg(unix)]
mod platform {
    use std::{
        io::{self, ErrorKind},
        path::{Path, PathBuf},
    };

    use tokio::net::{UnixListener, UnixStream};

    pub type ServerStream = UnixStream;
    pub type ClientStream = UnixStream;

    pub struct Server {
        listener: UnixListener,
        path: PathBuf,
    }

    fn path(state_dir: &Path) -> PathBuf {
        state_dir.join("daemon.sock")
    }

    impl Server {
        pub fn bind(state_dir: &Path) -> io::Result<Self> {
            let path = path(state_dir);
            // The previous daemon may have been killed.
            match std::fs::remove_file(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            let listener = UnixListener::bind(&path)?;
            Ok(Self { listener, path })
        }

        pub async fn accept(&mut self) -> io::Result<ServerStream> {
            loop {
                let (stream, _) = self.listener.accept().await?;
                let user = stream.peer_cred()?.uid();
                if user == rustix::process::geteuid().as_raw() {
                    return Ok(stream);
                }
                log::warn!("Refused a connection of the user with the ID {user}");
            }
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    pub async fn connect(state_dir: &Path) -> io::Result<Option<ClientStream>> {
        match UnixStream::connect(path(state_dir)).await {
            Ok(stream) => Ok(Some(stream)),
            Err(error) => match error.kind() {
                // The path is too long for a socket, so there cannot be a daemon either.
                ErrorKind::InvalidInput => Ok(None),
                ErrorKind::NotFound | ErrorKind::ConnectionRefused => Ok(None),
                _ => Err(error),
            },
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::{
        io::{self, ErrorKind},
        path::Path,
        time::Duration,
    };

    use sha2::{Digest, Sha256};
    use tokio::{
        net::windows::named_pipe::{
            ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
        },
        time::sleep,
    };

    pub type ServerStream = NamedPipeServer;
    pub type ClientStream = NamedPipeClient;

    /// All instances of the pipe are waiting for the server.
    const ERROR_PIPE_BUSY: i32 = 231;

    pub struct Server {
        name: String,
        /// The instance for the next client. There is always one, because clients conclude from a
        /// missing pipe that there is no daemon.
        next: NamedPipeServer,
    }

    /// Returns a name that only depends on the directory, as its path can be too long.
    fn name(state_dir: &Path) -> io::Result<String> {
        let path = state_dir.canonicalize()?;
        let hash = Sha256::digest(path.as_os_str().as_encoded_bytes());
        let hash: String = hash.iter().take(16).map(|b| format!("{b:02x}")).collect();
        Ok(format!(r"\\.\pipe\maa-daemon-{hash}"))
    }

    impl Server {
        pub fn bind(state_dir: &Path) -> io::Result<Self> {
            let name = name(state_dir)?;
            // By default, only this user and administrators can write to the pipe, and other
            // computers cannot connect.
            let next = ServerOptions::new()
                .first_pipe_instance(true)
                .create(&name)?;
            Ok(Self { name, next })
        }

        pub async fn accept(&mut self) -> io::Result<ServerStream> {
            self.next.connect().await?;
            let next = ServerOptions::new().create(&self.name)?;
            Ok(std::mem::replace(&mut self.next, next))
        }
    }

    pub async fn connect(state_dir: &Path) -> io::Result<Option<ClientStream>> {
        let name = match name(state_dir) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            name => name?,
        };
        loop {
            match ClientOptions::new().open(&name) {
                Ok(stream) => return Ok(Some(stream)),
                Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
                Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                    sleep(Duration::from_millis(50)).await;
                }
                Err(error) => return Err(error),
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_daemon_for_each_directory() {
        let dir = tempfile::tempdir().unwrap();
        let state_dir = dir.path().join("state");
        assert!(connect(&state_dir).await.unwrap().is_none());
        let mut listener = Listener::bind(&state_dir).unwrap();
        let another = Listener::bind(&state_dir).err().unwrap();
        assert_eq!(another.kind(), io::ErrorKind::AddrInUse);
        for _ in 0..2 {
            let (client, server) = tokio::join!(connect(&state_dir), listener.accept());
            assert!(client.unwrap().is_some());
            server.unwrap();
        }
        let _other = Listener::bind(dir.path()).unwrap();

        drop(listener);
        assert!(connect(&state_dir).await.unwrap().is_none());
        drop(Listener::bind(&state_dir).unwrap());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn killed_daemon_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        // Dropping a listener of the standard library leaves the file behind.
        let path = dir.path().join("daemon.sock");
        drop(std::os::unix::net::UnixListener::bind(path).unwrap());
        // A process that is just being started by another test still has a copy of the listener.
        while connect(dir.path()).await.unwrap().is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let _listener = Listener::bind(dir.path()).unwrap();
        assert!(connect(dir.path()).await.unwrap().is_some());
    }
}
