use std::{
    fs::File,
    io::{self, Read, Seek},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::Duration,
};

use super::{EnvError, Wait};

/// Creates the command that runs the program with this name.
pub(super) type Programs<'a> = &'a dyn Fn(&str) -> Command;

pub(super) fn system(program: &str) -> Command {
    Command::new(program)
}

/// Run a program until it exits and return what it wrote to stdout.
///
/// The program is killed if the wait ends first.
pub(super) fn run(command: Command, wait: &Wait) -> Result<String, EnvError> {
    let mut process = Process::spawn(command, wait)?;
    let what = format!("`{}`", process.name);
    loop {
        match process.exit_status()? {
            Some(status) if status.success() => return process.read_stdout(),
            Some(status) => return Err(process.failed(status)),
            None => {}
        }
        if let Err(error) = wait.sleep(Duration::from_millis(20), &what) {
            // It may have exited in the meantime.
            let _ = process.child.kill();
            process.detach();
            return Err(error);
        }
    }
}

pub(super) struct Process {
    name: String,
    child: Child,
    // Pipes could fill up, and descendants could keep them open after the program has exited.
    stdout: File,
    stderr: File,
}

impl Process {
    /// Start a program unless the wait is already over.
    ///
    /// Ctrl-C in the terminal does not reach the program. Otherwise, cancelling a run would also
    /// end a Waydroid session that was started with it.
    pub fn spawn(mut command: Command, wait: &Wait) -> Result<Self, EnvError> {
        let name = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ");
        wait.check(&format!("`{name}`"))?;

        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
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

    pub fn exit_status(&mut self) -> Result<Option<ExitStatus>, EnvError> {
        self.child.try_wait().map_err(|source| self.error(source))
    }

    /// The error for a program that exited without having done its job.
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

    /// Let the program continue on its own.
    pub fn detach(mut self) {
        // Nobody else collects the exit status, and even a killed program can take a while to exit.
        thread::spawn(move || self.child.wait());
    }

    fn read_stdout(mut self) -> Result<String, EnvError> {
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

    #[test]
    fn missing_program() {
        let wait = Wait::new(Duration::from_secs(5), None);
        let error = run(Command::new("maa-no-such-program"), &wait).unwrap_err();
        assert!(matches!(
            error,
            EnvError::Run { command, source }
                if command == "maa-no-such-program" && source.kind() == io::ErrorKind::NotFound
        ));
    }

    /// Runs `body` with the name of the program as `$0`.
    #[cfg(unix)]
    pub fn script(dir: &std::path::Path, body: &str) -> impl Fn(&str) -> Command {
        move |program| {
            let mut command = Command::new("sh");
            command.current_dir(dir).args(["-ec", body, program]);
            command
        }
    }

    #[cfg(unix)]
    #[test]
    fn output() {
        let wait = Wait::new(Duration::from_secs(5), None);
        let dir = tempfile::tempdir().unwrap();

        let echo = script(dir.path(), "echo result; echo warning >&2");
        assert_eq!(run(echo("p"), &wait).unwrap(), "result\n");

        let failing = script(dir.path(), "echo result; echo reason >&2; exit 7");
        let error = run(failing("p"), &wait).unwrap_err();
        assert!(matches!(
            &error,
            EnvError::Failed { status, output, .. }
                if status.code() == Some(7) && output == "result\nreason"
        ));

        let silent = script(dir.path(), "exit 7");
        let error = run(silent("p"), &wait).unwrap_err();
        assert!(error.to_string().ends_with("(exit status: 7): no output"));
    }

    #[cfg(unix)]
    #[test]
    fn has_its_own_process_group() {
        let dir = tempfile::tempdir().unwrap();
        let wait = Wait::new(Duration::from_secs(5), None);
        // Only succeeds if there is a group with the ID of the shell.
        run(script(dir.path(), "kill -0 -$$")("p"), &wait).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn descendant_does_not_block() {
        let dir = tempfile::tempdir().unwrap();
        let background = script(dir.path(), "sleep 3 & echo done");
        let started = std::time::Instant::now();
        let wait = Wait::new(Duration::from_secs(5), None);
        assert_eq!(run(background("p"), &wait).unwrap(), "done\n");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[test]
    fn hanging_program_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let hanging = script(dir.path(), "echo $$ > pid; exec sleep 10");
        let started = std::time::Instant::now();
        let error = run(hanging("p"), &Wait::new(Duration::from_secs(1), None)).unwrap_err();
        assert!(matches!(error, EnvError::TimedOut { .. }), "{error}");

        let pid = std::fs::read_to_string(dir.path().join("pid")).unwrap();
        while Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
        {
            assert!(started.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[cfg(unix)]
    #[test]
    fn nothing_starts_after_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let cancelled = std::sync::atomic::AtomicBool::new(true);
        let wait = Wait::new(Duration::from_secs(5), Some(&cancelled));
        let touch = script(dir.path(), "touch started");
        assert!(matches!(run(touch("p"), &wait), Err(EnvError::Cancelled)));
        assert!(!dir.path().join("started").exists());
    }
}
