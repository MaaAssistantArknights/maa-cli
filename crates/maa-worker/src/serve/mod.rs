//! The worker process.

use std::{
    io::{self, Write},
    sync::mpsc::{self, Sender},
    thread,
};

use maa_core::Assistant;

use crate::{
    Rejected, lock,
    protocol::{self, Greeting, Launch, PROTOCOL_VERSION, Response, Value},
};

mod connection;
mod core;
mod server;
mod stdio;

use self::server::{Input, Server};
pub(crate) use self::{connection::ConnectParams, core::Core};

/// Runs the worker process.
///
/// A program that was started by a [`Launcher`](crate::Launcher) must call this from its main
/// thread before anything is written to standard output, which carries the protocol from now on.
/// Everything that is written to it later, for example by MaaCore, goes to standard error.
///
/// Returns once the owner has requested a shutdown, has received only the version of MaaCore, or
/// has been told that MaaCore cannot be loaded.
///
/// The process is killed as soon as standard input is closed, even in the middle of a call, because
/// its owner is gone and nobody else can stop MaaCore.
///
/// # Errors
///
/// Returns an error if the communication with the owner fails.
pub fn serve() -> io::Result<()> {
    run::<Assistant>()
}

pub(crate) fn run<C: Core>() -> io::Result<()> {
    let mut output = stdio::take_stdout()?;
    let mut greeting = serde_json::to_vec(&Greeting::Hello {
        protocol: PROTOCOL_VERSION,
    })?;
    greeting.push(b'\n');
    output.write_all(&greeting)?;

    let (launch_sender, launch) = mpsc::channel();
    let (inputs, input) = mpsc::channel();
    let requests = inputs.clone();
    thread::spawn(move || {
        let _ = read_requests(&launch_sender, &requests);
        kill_this_process();
    });

    // The other thread kills this process if there is none.
    let launch = launch.recv().map_err(io::Error::other)?;
    let (reply, core) = match load::<C>(&launch, inputs) {
        Ok((version, core)) => (Ok(Value::Version(version)), core),
        Err(error) => (Err(error), None),
    };
    output.write_all(&protocol::encode(&Response::Reply(reply), &[])?)?;
    if let Some(core) = core {
        Server::new(core, input, output).run();
    }
    Ok(())
}

/// Loads MaaCore and returns its version, and also the instance unless only the version was
/// requested.
fn load<C: Core>(launch: &Launch, inputs: Sender<Input>) -> Result<(String, Option<C>), Rejected> {
    match launch {
        Launch::Version { library } => Ok((C::load(library)?, None)),
        Launch::Worker { core, user_dir } => {
            lock::hold_shared(core)?;
            let version = C::load(&core.library)?;
            let core = C::init(core, user_dir, move |kind, details| {
                // This only fails while the instance is being destroyed.
                let _ = inputs.send(Input::Message(kind, details.unwrap_or_default().to_owned()));
            })?;
            Ok((version, Some(core)))
        }
    }
}

/// Forwards the launch message and all requests until standard input is closed or broken.
fn read_requests(launch: &Sender<Launch>, requests: &Sender<Input>) -> io::Result<()> {
    let mut stdin = io::stdin().lock();
    // The receivers only disappear when the process is about to end.
    let _ = launch.send(protocol::read(&mut stdin)?.0);
    loop {
        let _ = requests.send(Input::Request(protocol::read(&mut stdin)?.0));
    }
}

/// Ends this process immediately.
///
/// A regular exit would run the destructors of MaaCore while its threads are still working, which
/// can crash or never return.
fn kill_this_process() -> ! {
    #[cfg(unix)]
    let _ = rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::KILL);
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        // SAFETY: The pseudo handle of the current process is always valid.
        unsafe { TerminateProcess(GetCurrentProcess(), 1) };
    }
    std::process::abort()
}
