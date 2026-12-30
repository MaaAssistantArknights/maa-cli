use std::{
    fs::File,
    io::{self, Read, Seek},
    process::{ExitStatus, Stdio},
    sync::Arc,
};

use tokio::process::{Child, Command};

use super::{EnvError, Result};

/// A function that creates the command for the program with this name.
pub(crate) type Programs = Arc<dyn Fn(&str) -> Command + Send + Sync>;

pub(super) fn system() -> Programs {
    Arc::new(|program| Command::new(program))
}

/// Runs a program until it exits, and returns what it wrote to standard output.
///
/// The program is killed if the future is dropped.
pub(super) async fn run(mut command: Command) -> Result<String> {
    command.kill_on_drop(true);
    let mut process = Process::spawn(command)?;
    match process.child.wait().await {
        Ok(status) if status.success() => process.read_stdout(),
        Ok(status) => Err(process.failed(status)),
        Err(source) => Err(process.error(source)),
    }
}

/// A running program, which continues on its own if this is dropped.
pub(super) struct Process {
    name: String,
    child: Child,
    // Pipes could fill up, and descendants could keep them open after the program has exited.
    stdout: File,
    stderr: File,
}

impl Process {
    /// Starts a program.
    ///
    /// Neither Ctrl-C in the terminal nor closing it reaches the program. Otherwise, cancelling a
    /// run would also end a Waydroid session or an emulator that was started with it.
    pub fn spawn(mut command: Command) -> Result<Self> {
        let std = command.as_std();
        let name = std::iter::once(std.get_program())
            .chain(std.get_args())
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ");
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(windows)]
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        command.stdin(Stdio::null());
        match spawn_into_files(&mut command) {
            Ok((child, stdout, stderr)) => Ok(Self {
                name,
                child,
                stdout,
                stderr,
            }),
            Err(source) => Err(EnvError::Run {
                command: name,
                source,
            }),
        }
    }

    pub fn exit_status(&mut self) -> Result<Option<ExitStatus>> {
        self.child.try_wait().map_err(|source| self.error(source))
    }

    /// Returns the error for a program that exited without having done its job.
    pub fn failed(mut self, status: ExitStatus) -> EnvError {
        let output =
            read(&mut self.stdout).and_then(|stdout| Ok(stdout + &read(&mut self.stderr)?));
        match output {
            Ok(output) => EnvError::Failed {
                command: self.name,
                status,
                output: output.trim().to_owned(),
            },
            Err(source) => self.error(source),
        }
    }

    fn read_stdout(mut self) -> Result<String> {
        read(&mut self.stdout).map_err(|source| self.error(source))
    }

    fn error(&self, source: io::Error) -> EnvError {
        EnvError::Run {
            command: self.name.clone(),
            source,
        }
    }
}

fn spawn_into_files(command: &mut Command) -> io::Result<(Child, File, File)> {
    let stdout = tempfile::tempfile()?;
    let stderr = tempfile::tempfile()?;
    let child = command
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()?;
    Ok((child, stdout, stderr))
}

fn read(file: &mut File) -> io::Result<String> {
    let mut bytes = Vec::new();
    file.rewind()?;
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub(super) mod tests {
    use super::*;

    #[tokio::test]
    async fn missing_program() {
        let error = run(Command::new("maa-no-such-program")).await.unwrap_err();
        assert!(matches!(
            error,
            EnvError::Run { command, source }
                if command == "maa-no-such-program" && source.kind() == io::ErrorKind::NotFound
        ));
    }

    /// Runs `body` with the name of the program as `$0`.
    #[cfg(unix)]
    pub fn script(dir: &std::path::Path, body: &'static str) -> Programs {
        let dir = dir.to_owned();
        Arc::new(move |program| {
            let mut command = Command::new("sh");
            command.current_dir(&dir).args(["-ec", body, program]);
            command
        })
    }

    #[cfg(unix)]
    mod unix {
        use std::{fs, time::Duration};

        use tokio::time::{Instant, sleep, timeout};

        use super::*;

        #[tokio::test]
        async fn output() {
            let dir = tempfile::tempdir().unwrap();
            let echo = script(dir.path(), "echo result; echo warning >&2");
            assert_eq!(run(echo("p")).await.unwrap(), "result\n");

            let failing = script(dir.path(), "echo result; echo reason >&2; exit 7");
            let error = run(failing("p")).await.unwrap_err();
            assert!(matches!(
                &error,
                EnvError::Failed { status, output, .. }
                    if status.code() == Some(7) && output == "result\nreason"
            ));

            let silent = script(dir.path(), "exit 7");
            let error = run(silent("p")).await.unwrap_err();
            assert!(error.to_string().ends_with("(exit status: 7): no output"));
        }

        #[tokio::test]
        async fn has_its_own_process_group() {
            let dir = tempfile::tempdir().unwrap();
            // Only succeeds if there is a group with the ID of the shell.
            run(script(dir.path(), "kill -0 -$$")("p")).await.unwrap();
        }

        #[tokio::test]
        async fn descendant_does_not_block() {
            let dir = tempfile::tempdir().unwrap();
            let background = script(dir.path(), "sleep 3 & echo done");
            let output = timeout(Duration::from_secs(2), run(background("p"))).await;
            assert_eq!(output.unwrap().unwrap(), "done\n");
        }

        #[tokio::test]
        async fn killed_when_dropped() {
            let dir = tempfile::tempdir().unwrap();
            let hanging = script(dir.path(), "echo $$ > pid; exec sleep 10");
            let start = Instant::now();
            let result = timeout(Duration::from_secs(1), run(hanging("p"))).await;
            assert!(result.is_err());

            let pid = fs::read_to_string(dir.path().join("pid")).unwrap();
            let mut exists = Command::new("kill");
            exists.args(["-0", pid.trim()]).stderr(Stdio::null());
            while exists.status().await.unwrap().success() {
                assert!(start.elapsed() < Duration::from_secs(5));
                sleep(Duration::from_millis(20)).await;
            }
        }
    }
}
