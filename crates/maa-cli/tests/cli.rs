//! Smoke tests that run the `maa` binary end to end.
//!
//! Each test points every maa directory at its own temp directory, so they never touch the
//! user's real directories and can run in parallel with each other and with unit tests.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};
#[cfg(unix)]
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Child,
    thread,
    time::{Duration, Instant},
};

use tempfile::TempDir;

struct Sandbox {
    root: TempDir,
}

impl Sandbox {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().unwrap(),
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    /// Provides the resource directory for commands that stop before loading MaaCore.
    fn install_core(&self) {
        let store = maa_snapshot::Store::new(self.dir("data/core"));
        let staging = store.create().unwrap();
        touch(&staging.path().join("resource/config.json"));
        touch(&staging.path().join("lib").join(maa_dirs::MAA_CORE_LIB));
        staging.publish("1.0.0").unwrap();
    }

    /// The environment is inherited rather than cleared, so `LLVM_PROFILE_FILE` reaches the child
    /// and coverage of the binary is still collected.
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_maa"));
        cmd.args(args)
            .env("MAA_CONFIG_DIR", self.dir("config"))
            .env("MAA_DATA_DIR", self.dir("data"))
            .env("MAA_STATE_DIR", self.dir("state"))
            .env("MAA_CACHE_DIR", self.dir("cache"))
            .current_dir(self.root.path());
        cmd
    }

    /// Run `maa` with the given arguments in batch mode.
    fn maa(&self, args: &[&str]) -> Output {
        self.command(args).arg("--batch").output().unwrap()
    }

    /// Run `maa`, assert it succeeds and return its stdout
    fn run(&self, args: &[&str]) -> String {
        let output = self.maa(args);
        assert!(
            output.status.success(),
            "`maa {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }
}

fn touch(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "").unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn notice_is_shown_once_in_a_terminal() {
    let sandbox = Sandbox::new();
    let maa = sandbox.command(&["dir", "config"]);
    // Runs the program in a pseudo-terminal.
    let in_terminal = || {
        let mut script = Command::new("script");
        script.args(["-q", "/dev/null"]).arg(maa.get_program());
        script.args(maa.get_args()).stdin(Stdio::null());
        for (name, value) in maa.get_envs() {
            script.env(name, value.unwrap());
        }
        let output = script.output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };

    touch(&sandbox.dir("data/lib/old"));
    let output = sandbox.command(&["dir", "config"]).output().unwrap();
    assert!(output.stderr.is_empty());
    let welcome = in_terminal();
    assert!(welcome.contains("Welcome to maa-cli!"));
    assert!(welcome.contains("maa cleanup"));
    let repeat = in_terminal();
    assert!(!repeat.contains("Welcome"));
    assert!(!repeat.contains("maa cleanup"));

    fs::write(sandbox.dir("state/last-version"), "0.8.0-0").unwrap();
    assert!(in_terminal().contains("maa cleanup"));
    sandbox.run(&["cleanup", "old-install"]);
    assert!(!sandbox.dir("data/lib").exists());
    fs::write(sandbox.dir("state/last-version"), "0.1.0").unwrap();
    let update = in_terminal();
    assert!(update.contains("maa-cli has been updated from 0.1 to"));
    assert!(!update.contains("maa cleanup"));
}

#[test]
fn dir() {
    let sandbox = Sandbox::new();

    for (dir, expected) in [
        ("config", sandbox.dir("config")),
        ("data", sandbox.dir("data")),
        ("cache", sandbox.dir("cache")),
        ("log", sandbox.dir("state").join("debug")),
    ] {
        assert_eq!(
            sandbox.run(&["dir", dir]).trim_end(),
            expected.to_str().unwrap()
        );
    }
}

#[cfg(feature = "core_installer")]
#[test]
fn install_fails_if_the_release_has_no_matching_package() {
    let sandbox = Sandbox::new();
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.server_addr());
    let response = std::thread::spawn(move || {
        let request = server
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap()
            .unwrap();
        request
            .respond(tiny_http::Response::from_string(
                r#"{"version":"1.0.0","details":{"assets":[]}}"#,
            ))
            .unwrap();
    });
    let stderr = sandbox.fail(&["install", "--api-url", &url]);
    response.join().unwrap();
    assert!(
        stderr.contains("No package for the current platform"),
        "{stderr}"
    );
}

#[test]
fn broken_cli_config_only_blocks_commands_that_require_it() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.dir("config"))?;
    fs::write(sandbox.dir("config/cli.toml"), "[invalid")?;

    sandbox.run(&["dir", "config"]);
    sandbox.run(&["version", "cli"]);

    let output = sandbox.maa(&["hot-update"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("Failed to load CLI config"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");

    fs::write(sandbox.dir("cli.toml"), "github_proxy = ''")?;
    sandbox.run(&["import", "cli.toml", "-t", "cli", "--force"]);
    assert_eq!(
        fs::read_to_string(sandbox.dir("config/cli.toml"))?,
        "github_proxy = ''"
    );
    Ok(())
}

fn resource_repo(sandbox: &Sandbox) -> std::io::Result<PathBuf> {
    let repo = sandbox.dir("repo");
    touch(&repo.join("resource/version.json"));
    for args in [&["init"][..], &["add", "."], &[
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-m",
        "resource",
    ]] {
        let mut git = Command::new("git");
        git.arg("-C").arg(&repo);
        git.args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ]);
        assert!(git.args(args).output()?.status.success());
    }
    Ok(repo)
}

#[test]
fn hot_update() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
    let repo = resource_repo(&sandbox)?;
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.server_addr());
    sandbox.write(
        "cli.toml",
        &format!(
            "hot_update.api_url = '{url}'\n[resource.source]\ntype = 'git'\nurl = '{}'",
            repo.display()
        ),
    );
    let downloads = std::thread::spawn(move || {
        let config = maa_config::cli::hot_update::Config::default();
        for _ in std::iter::once(config.activity_url()).chain(config.resource_urls()) {
            server
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap()
                .unwrap()
                .respond(tiny_http::Response::from_string("{}"))
                .unwrap();
        }
    });

    sandbox.run(&["hot-update"]);
    downloads.join().unwrap();
    assert_eq!(fs::read(sandbox.dir("cache/StageActivityV2.json"))?, b"{}");
    let installed = sandbox.run(&["dir", "hot-update"]);
    assert!(
        Path::new(installed.trim_end())
            .join("resource/version.json")
            .is_file()
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn interrupting_git_drops_the_shallow_lock() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
    let repo = resource_repo(&sandbox)?;
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/repo.git", server.server_addr());
    sandbox.write("cli.toml", &format!(
        "hot_update.api_url = 'http://127.0.0.1:1'\nresource.warn_on_update_failure = true\n[resource.source]\ntype = 'git'\nurl = '{url}'"
    ));
    let log = sandbox.dir("log");
    let mut child = sandbox
        .command(&["hot-update", "--batch"])
        .env("NO_PROXY", "127.0.0.1")
        .env("no_proxy", "127.0.0.1")
        .stderr(fs::File::create(&log)?)
        .spawn()?;
    let receive = || {
        server
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap()
    };
    let refs = Command::new("git")
        .args(["upload-pack", "--stateless-rpc", "--advertise-refs"])
        .arg(&repo)
        .output()?;
    assert!(refs.status.success());
    let mut body = b"001e# service=git-upload-pack\n0000".to_vec();
    body.extend(refs.stdout);
    let header = tiny_http::Header::from_bytes(
        "Content-Type",
        "application/x-git-upload-pack-advertisement",
    )
    .unwrap();
    receive().respond(tiny_http::Response::from_data(body).with_header(header))?;

    // Hold the fetch response until the CLI has received Ctrl-C.
    let request = receive();
    let lock = sandbox.dir("cache/MaaResource.git/shallow.lock");
    assert!(lock.exists());
    kill("-INT", &child);
    wait_for_log(&log, "Stopping", &mut child);
    let _ = request.respond(tiny_http::Response::empty(500));
    assert!(!child.wait()?.success());
    assert!(fs::read_to_string(log)?.contains("Interrupted by user!"));
    assert!(!lock.exists());
    assert!(!sandbox.dir("data/resources/current").exists());
    Ok(())
}

#[test]
fn hot_update_and_git_fetch_overlap() {
    let sandbox = Sandbox::new();
    let hot = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let git = tiny_http::Server::http("127.0.0.1:0").unwrap();
    sandbox.write(
        "cli.toml",
        &format!(
            "hot_update.api_url = 'http://{}'
             resource.warn_on_update_failure = true
             [resource.source]
             type = 'git'
             url = 'http://{}/repo.git'",
            hot.server_addr(),
            git.server_addr(),
        ),
    );
    let requests = std::thread::spawn(move || {
        // Neither request can finish until both have reached the server.
        let timeout = std::time::Duration::from_secs(10);
        let fetch = git.recv_timeout(timeout).unwrap().unwrap();
        let download = hot.recv_timeout(timeout).unwrap().unwrap();
        download.respond(tiny_http::Response::empty(500)).unwrap();
        fetch.respond(tiny_http::Response::empty(404)).unwrap();
    });
    let output = sandbox
        .command(&["hot-update", "--batch"])
        .env("PATH", sandbox.dir("empty"))
        .env("NO_PROXY", "127.0.0.1")
        .env("no_proxy", "127.0.0.1")
        .output()
        .unwrap();
    requests.join().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!output.status.success(), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert!(stderr.contains("Failed to update resources"), "{stderr}");
    assert!(!stderr.contains("the existing ones are used"), "{stderr}");
}

#[test]
fn explicit_system_git_requires_the_executable() {
    let sandbox = Sandbox::new();
    sandbox.write(
        "cli.toml",
        "[resource.source]\ntype = 'git'\nbackend = 'git'\nurl = 'http://127.0.0.1:1/repo.git'",
    );
    let config = maa_config::cli::hot_update::Config::default();
    let activity = std::iter::once(sandbox.dir("cache/StageActivityV2.json"));
    for path in activity.chain(config.resource_files(&sandbox.dir("cache/resource"))) {
        touch(&path);
        touch(&path.with_added_extension("etag"));
    }
    let output = sandbox
        .command(&["hot-update", "--batch"])
        .env("PATH", sandbox.dir("empty"))
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("Failed to execute system Git"), "{stderr}");
}

#[test]
fn failed_updates_do_not_prevent_runs() {
    let sandbox = Sandbox::new();
    sandbox.write("cli.toml", "hot_update.api_url = 'http://127.0.0.1:1'");

    let device = "device = { type = 'PlayCover' }";
    sandbox.write("profiles/default.toml", &format!("version = 2\n{device}"));
    sandbox.write(
        "tasks/daily.toml",
        "version = 2\ntasks = [{ type = 'Mall' }]",
    );
    let stderr = sandbox.fail(&["run", "daily"]);
    assert!(stderr.contains("the existing ones are used"), "{stderr}");
    // It goes on until it needs MaaCore, which is not installed.
    assert!(
        stderr.contains("resources of MaaCore are missing"),
        "{stderr}"
    );
}

#[test]
fn cleanup_keeps_the_git_cache() {
    let sandbox = Sandbox::new();
    let cache = sandbox.dir("cache/MaaResource.git");
    gix::init_bare(&cache).unwrap();
    let trace = sandbox.dir("git.trace");
    let run = |args: &[&str]| {
        let status = sandbox
            .command(args)
            .env("GIT_TRACE", &trace)
            .arg("--batch")
            .output()
            .unwrap();
        assert!(status.status.success(), "{status:?}");
    };
    run(&["cleanup", "log"]);
    assert!(!trace.exists());
    run(&["cleanup"]);
    assert!(fs::read_to_string(&trace).unwrap().contains("gc --auto"));
    assert!(gix::open(&cache).is_ok());
    assert!(!cache.with_added_extension("lock").exists());

    let other = sandbox.dir("cache/other.zip");
    touch(&other);
    let output = sandbox
        .command(&["cleanup", "cli-cache", "--batch"])
        .env("PATH", sandbox.dir("empty"))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(!other.exists());
    assert!(gix::open(cache).is_ok());
}

#[test]
fn cleanup_skips_active_downloads_and_removes_idle_files() {
    let sandbox = Sandbox::new();
    let package = sandbox.dir("cache/package.zip");
    let hot = sandbox.dir("cache/resource/tasks/tasks.json");
    let partial = package.with_added_extension("partial");
    let files = [
        package.clone(),
        partial.clone(),
        partial.with_added_extension("etag"),
        package.with_added_extension("download.lock"),
        hot.clone(),
        hot.with_added_extension("etag"),
        hot.with_added_extension("download.lock"),
        hot.with_file_name(".tmpABCDEF"),
    ];
    for path in &files {
        touch(path);
    }
    let other = sandbox.dir("cache/resource/tasks/idle.json");
    touch(&other);
    let locks = [package, hot].map(|path| {
        let lock = fs::File::options()
            .write(true)
            .open(path.with_added_extension("download.lock"))
            .unwrap();
        lock.lock().unwrap();
        lock
    });
    sandbox.run(&["cleanup", "cli-cache"]);
    assert!(!other.exists());
    for path in &files {
        assert!(path.exists(), "{} was removed while locked", path.display());
    }
    drop(locks);
    sandbox.run(&["cleanup", "cli-cache"]);
    assert!(sandbox.dir("cache").read_dir().unwrap().next().is_none());
}

#[test]
fn cleanup() {
    let sandbox = Sandbox::new();
    let cli_cache = sandbox.dir("cache").join("foo.zip");
    let core_cache = sandbox.dir("state").join("cache").join("foo");
    let debug = sandbox.dir("state").join("debug").join("asst.log");
    let device = sandbox.dir("state").join("devices").join("127.0.0.1_5555");
    let device_cache = device.join("cache").join("foo");
    let device_debug = device.join("debug").join("asst.log");
    let old_resource = sandbox.dir("data/resource/config.json");
    let old_git = sandbox.dir("data/MaaResource/resource/tasks.json");
    let old_mirror = sandbox.dir("data/MirrorChyan/resource/tasks.json");
    let lock = device.join("device.lock");
    let paths = [
        &cli_cache,
        &core_cache,
        &debug,
        &device_cache,
        &device_debug,
        &old_resource,
        &old_git,
        &old_mirror,
    ];
    for path in paths {
        touch(path);
    }
    touch(&lock);

    sandbox.run(&["cleanup"]);
    for path in paths {
        assert!(!path.exists(), "{} was not deleted", path.display());
    }
    assert!(lock.exists());

    assert!(
        sandbox
            .run(&["cleanup"])
            .contains("No files or directories to clean up.")
    );

    // The files of a device in use are kept.
    let other_debug = device.with_file_name("waydroid").join("debug/asst.log");
    touch(&device_debug);
    touch(&other_debug);
    let locked = fs::File::open(&lock).unwrap();
    locked.lock().unwrap();
    let output = sandbox.maa(&["cleanup", "log"]);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("used by another program"), "{stderr}");
    assert!(device_debug.exists());
    assert!(!other_debug.exists());
}

#[test]
fn remainder() {
    let sandbox = Sandbox::new();
    let remainder = |args: &[&str]| sandbox.run(&[&["remainder", "1000000"], args].concat());
    // These time zones are never on the same day.
    assert_ne!(
        remainder(&["--timezone=-12"]),
        remainder(&["--timezone=14"])
    );
    let is_current = |args: &[&str], timezone: &str| {
        // The day may change between two commands.
        (0..2).any(|_| remainder(args) == remainder(&["--timezone", timezone]))
    };
    assert!(is_current(&[], "Local"));

    sandbox.write("profiles/default.toml", PROFILE_V2);
    assert!(is_current(&[], "Local"));
    assert!(is_current(&["--timezone", "Official"], "4"));
    assert!(is_current(&["--timezone", "YoStarEN"], "-11"));

    let stderr = sandbox.fail(&["remainder", "3", "--timezone", "Game"]);
    assert!(stderr.contains("such as `Official`"), "{stderr}");
    let stderr = sandbox.fail(&["remainder", "0"]);
    assert!(stderr.contains("invalid value '0'"), "{stderr}");
    let stderr = sandbox.fail(&["remainder", "3", "--timezone=100"]);
    assert!(stderr.contains("a UTC offset from -12 to 14"), "{stderr}");
}

#[test]
fn closedown_succeeds_if_the_game_is_not_running() {
    let sandbox = Sandbox::new();
    // Nothing listens on this port.
    let device = "device = { type = 'PlayCover', address = '127.0.0.1:1' }";
    sandbox.write("profiles/default.toml", &format!("version = 2\n{device}"));
    sandbox.install_core();
    assert_eq!(sandbox.run(&["closedown"]), "");

    let device = "device = { type = 'Generic', adb_path = 'missing-adb', address = '127.0.0.1:1' }";
    sandbox.write("profiles/adb.toml", &format!("version = 2\n{device}"));
    let stderr = sandbox.fail(&["closedown", "-p", "adb"]);
    assert!(stderr.contains("`missing-adb` was not found"), "{stderr}");
}

#[test]
fn automatic_avd_library() -> std::io::Result<()> {
    use std::env::consts::{ARCH, DLL_PREFIX, DLL_SUFFIX, EXE_SUFFIX, OS};

    let sandbox = Sandbox::new();
    let profile =
        "version = 2\n[device]\ntype = 'AVD'\naddress = 'emulator-5554'\nsdk_path = 'modavd/sdk'";
    touch(&sandbox.dir(&format!("modavd/sdk/platform-tools/adb{EXE_SUFFIX}")));
    sandbox.install_core();
    sandbox.write("cli.toml", "github_proxy = 'http://127.0.0.1:1'");
    let run = || {
        // Stop after resolving the device, before executing anything.
        let stderr = sandbox.fail(&["closedown", "--detach"]);
        assert!(stderr.contains("requires a running daemon"), "{stderr}");
        stderr
    };

    sandbox.write(
        "profiles/default.toml",
        &format!("{profile}\ncontroller = {{ type = 'ADB' }}"),
    );
    assert!(!run().contains("ModAVDExtras"));
    sandbox.write("profiles/default.toml", profile);
    sandbox.run(&["closedown", "--dry-run"]);
    assert!(!sandbox.dir("data/modavd").exists());

    let supported = matches!(
        (OS, ARCH),
        ("macos", "aarch64") | ("windows" | "linux", "x86_64")
    );
    let stderr = run();
    assert_eq!(
        stderr.contains("Taking screenshots with ADB"),
        supported,
        "{stderr}"
    );
    touch(&sandbox.dir(&format!(
        "modavd/extras/{DLL_PREFIX}modavd_extras{DLL_SUFFIX}"
    )));
    assert!(!run().contains("ModAVDExtras"));
    Ok(())
}

#[cfg(unix)]
#[test]
fn start_named_avd() -> std::io::Result<()> {
    use std::{net::TcpListener, os::unix::fs::PermissionsExt};

    let sandbox = Sandbox::new();
    let sdk = sandbox.dir("sdk");
    touch(&sdk.join("platform-tools/adb"));
    let emulator = sdk.join("emulator/emulator");
    touch(&emulator);
    fs::write(
        &emulator,
        "#!/bin/sh\necho \"failed to start $*\" >&2\nexit 1\n",
    )?;
    fs::set_permissions(&emulator, fs::Permissions::from_mode(0o755))?;
    sandbox.install_core();
    let port = (5554..=5682)
        .step_by(2)
        .find(|&port| TcpListener::bind(("127.0.0.1", port)).is_ok())
        .ok_or(std::io::ErrorKind::AddrInUse)?;
    let profile = format!(
        "version = 2\n[device]\ntype = 'AVD'\navd_name = 'demo'\naddress = 'emulator-{port}'\nlifecycle = 'manual'\ncontroller = {{ type = 'ADB' }}"
    );
    sandbox.write("profiles/default.toml", &profile);
    let run = |action| {
        sandbox
            .command(&["device", action])
            .env("ANDROID_HOME", &sdk)
            .output()
    };
    let output = run("start")?;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("failed to start -avd demo -port {port}")),
        "{stderr}"
    );
    assert!(run("stop")?.status.success());
    Ok(())
}

/// Uses a program that pretends to be both waydroid and adb.
#[cfg(unix)]
#[test]
fn device_start_and_stop() {
    use std::os::unix::fs::PermissionsExt;

    let sandbox = Sandbox::new();
    let bin = sandbox.dir("bin");
    let script = r#"case "$*" in
status)
    if test -f session; then
        printf 'Session:\tRUNNING\nContainer:\tRUNNING\nIP address:\t192.168.240.112\n'
    else
        printf 'Session:\tSTOPPED\n'
    fi ;;
'prop get sys.boot_completed') echo 1 ;;
'session start') touch session ;;
'session stop') rm session ;;
devices) echo List of devices attached ;;
*) exit 2 ;;
esac
"#;
    let dir = sandbox.root.path().display();
    let program = bin.join("waydroid");
    touch(&program);
    fs::write(&program, format!("#!/bin/sh\ncd '{dir}'\n{script}")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let device = format!("device = {{ type = 'Waydroid', adb_path = {program:?} }}");
    sandbox.write("profiles/default.toml", &format!("version = 2\n{device}"));
    sandbox.install_core();

    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let run = |command| {
        let mut command = sandbox.command(&["device", command]);
        command.env("PATH", &path).output().unwrap()
    };
    let session = sandbox.dir("session");
    if cfg!(target_os = "linux") {
        // The second one has nothing to do.
        for (command, running) in [("start", true), ("stop", false)] {
            for _ in 0..2 {
                let output = run(command);
                assert!(output.status.success(), "{output:?}");
                assert_eq!(session.exists(), running);
            }
        }
    } else {
        let stderr = String::from_utf8(run("start").stderr).unwrap();
        assert!(stderr.contains("only available on Linux"), "{stderr}");
    }
}

/// Starts the daemon and waits until it accepts clients.
#[cfg(unix)]
fn start_daemon(mut command: Command) -> Child {
    let mut daemon = command.stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    let mut output = BufReader::new(daemon.stdout.take().unwrap());
    output.read_line(&mut line).unwrap();
    assert_eq!(line, "The daemon is ready\n");
    daemon
}

/// Sends a signal such as `-INT` to a process.
#[cfg(unix)]
fn kill(signal: &str, process: &Child) {
    let id = process.id().to_string();
    let status = Command::new("kill").args([signal, &id]).status();
    assert!(status.unwrap().success());
}

#[cfg(target_os = "macos")]
#[test]
fn old_config_has_to_be_copied() {
    let sandbox = Sandbox::new();
    touch(&sandbox.dir("home/Library/Application Support/com.loong.maa/config/tasks/it's.json"));
    let run = |command| {
        sandbox
            .command(&[command])
            .env("HOME", sandbox.dir("home"))
            .env_remove("MAA_CONFIG_DIR")
            .env_remove("XDG_CONFIG_HOME")
            // A backtrace would follow the commands to run.
            .env("RUST_LIB_BACKTRACE", "0")
            .output()
            .unwrap()
    };
    assert!(run("version").stdout.starts_with(b"maa-cli"));
    let output = run("list");
    assert!(!output.status.success());

    let stderr = String::from_utf8(output.stderr).unwrap();
    let (_, script) = stderr.split_once('\n').unwrap();
    let copied = Command::new("sh").args(["-c", script]).status().unwrap();
    assert!(copied.success());
    let output = run("list");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("it's"));
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn daemon_without_service() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
    // launchd and systemd look for definitions outside the maa directories.
    let run = |command| {
        sandbox
            .command(&["daemon", command])
            .env("HOME", sandbox.dir("home"))
            .env("XDG_CONFIG_HOME", sandbox.dir("xdg"))
            .output()
    };
    let status = run("status")?;
    assert!(status.status.success());
    assert_eq!(status.stdout, b"Installed: no\nRunning: no\n");
    for command in ["start", "stop", "restart", "uninstall"] {
        let output = run(command)?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{command}");
        assert!(stderr.contains("maa daemon install"), "{stderr}");
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn daemon_serve() {
    let sandbox = Sandbox::new();
    // Nothing listens on this port, so there is nothing to close.
    let device = "device = { type = 'PlayCover', address = '127.0.0.1:1' }";
    sandbox.write("profiles/default.toml", &format!("version = 2\n{device}"));
    sandbox.install_core();
    for args in ["ps", "watch", "cancel"] {
        let stderr = sandbox.fail(&[args]);
        assert!(
            stderr.contains("start it with `maa daemon serve`"),
            "{stderr}"
        );
    }

    let mut daemon = start_daemon(sandbox.command(&["daemon", "serve", "--idle-timeout", "0"]));
    let stderr = sandbox.fail(&["daemon", "serve"]);
    assert!(stderr.contains("another daemon is running"), "{stderr}");
    assert!(!sandbox.run(&["ps"]).contains("closedown"));

    assert_eq!(sandbox.run(&["closedown"]), "");
    let list = sandbox.run(&["ps"]);
    let run = list.lines().find(|line| line.contains("closedown"));
    assert!(run.unwrap().contains("Succeeded"), "{list}");
    let run = "Run 1 (closedown) on 127.0.0.1_1: Succeeded\n";
    assert_eq!(sandbox.run(&["watch", "1"]), run);
    let stderr = sandbox.fail(&["watch"]);
    assert!(stderr.contains("There is no active run"), "{stderr}");
    for args in [&["cancel"][..], &["cancel", "1"]] {
        assert_eq!(sandbox.run(args), "There is no active run\n");
    }
    for command in ["watch", "cancel"] {
        let stderr = sandbox.fail(&[command, "2"]);
        assert!(stderr.contains("here is no run 2"), "{stderr}");
    }

    kill("-TERM", &daemon);
    assert!(daemon.wait().unwrap().success());
    assert!(!sandbox.dir("state/daemon.sock").exists());
    assert_eq!(sandbox.run(&["closedown"]), "");
}

#[test]
fn operations_without_a_device() {
    let sandbox = Sandbox::new();
    let device = "device = { type = 'PlayCover', address = '127.0.0.1:1' }";
    sandbox.write("profiles/game.toml", &format!("version = 2\n{device}"));
    sandbox.install_core();
    let file = sandbox.dir("screen.png");
    fs::write(&file, "previous").unwrap();
    for args in [
        &["screencap", "screen.png", "-p", "game"][..],
        &["screencap", "-", "-p", "game"],
        &["click", "640", "360", "-p", "game"],
    ] {
        let output = sandbox.maa(args);
        assert!(!output.status.success() && output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("127.0.0.1:1 is not running"), "{stderr}");
    }
    assert_eq!(fs::read(file).unwrap(), b"previous");
}

#[cfg(unix)]
#[test]
fn device_of_another_program() {
    let sandbox = Sandbox::new();
    let device = "device = { type = 'PlayCover', address = '127.0.0.1:1' }";
    sandbox.write("profiles/default.toml", &format!("version = 2\n{device}"));
    let task = "version = 2\ntasks = [{ type = 'Mall' }]";
    sandbox.write("tasks/daily.toml", task);
    // The updates before a run come from this server. Files with an ETag are not downloaded again.
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let api_url = format!("http://{}", server.local_addr().unwrap());
    thread::spawn(move || {
        for connection in server.incoming() {
            let mut connection = connection.unwrap();
            let request = BufReader::new(&connection).lines().map_while(Result::ok);
            request.take_while(|line| !line.is_empty()).for_each(drop);
            let headers = "ETag: 1\r\nContent-Length: 2\r\nConnection: close";
            let _ = write!(connection, "HTTP/1.1 200 OK\r\n{headers}\r\n\r\n{{}}");
        }
    });
    let config = format!("resource.auto_update = false\nhot_update.api_url = '{api_url}'");
    sandbox.write("cli.toml", &config);
    sandbox.install_core();
    let lock = sandbox.dir("state/devices/127.0.0.1_1/device.lock");
    touch(&lock);
    let lock = fs::File::open(lock).unwrap();
    lock.lock().unwrap();

    let stderr = sandbox.fail(&["closedown"]);
    assert!(
        stderr.contains("used by another run or program"),
        "{stderr}"
    );

    let start = |args: &[&str], log: &Path| {
        let log = fs::File::create(log).unwrap();
        let mut command = sandbox.command(args);
        command
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap());
        command.stderr(log).spawn().unwrap()
    };
    let interrupt = |mut run: Child, log: &Path| {
        kill("-INT", &run);
        assert!(!run.wait().unwrap().success());
        let output = fs::read_to_string(log).unwrap();
        assert!(output.contains("Interrupted by user!"), "{output}");
    };
    let log = sandbox.dir("log");
    let mut run = start(&["run", "daily"], &log);
    wait_for_log(&log, "Waiting for another program", &mut run);
    interrupt(run, &log);
    let detached = ["run", "daily", "-d"];
    let stderr = sandbox.fail(&detached);
    let expected = "requires a running daemon";
    assert!(stderr.contains(expected), "{stderr}");

    let mut daemon = start_daemon(sandbox.command(&["daemon", "serve"]));
    let mut first = start(&["run", "daily"], &log);
    wait_for_log(&log, "Waiting for another program", &mut first);
    let watch_log = sandbox.dir("watch_log");
    let mut watch = start(&["watch"], &watch_log);
    let state = "Run 1 (run daily) on 127.0.0.1_1: Waiting for another program\n";
    wait_for_log(&watch_log, state, &mut watch);
    let second_log = sandbox.dir("second_log");
    let mut second = start(&["run", "daily"], &second_log);
    wait_for_log(&second_log, "Waiting for other runs", &mut second);

    let list = sandbox.run(&["ps"]);
    assert!(list.contains("Waiting for another program"), "{list}");
    let stderr = sandbox.fail(&["cancel"]);
    let expected = "add an ID: 1 (run daily), 2 (run daily)";
    assert!(stderr.contains(expected), "{stderr}");
    interrupt(second, &second_log);
    assert_eq!(sandbox.run(&["cancel"]), "Cancelling run 1 (run daily)\n");
    assert!(!first.wait().unwrap().success());
    assert!(watch.wait().unwrap().success());
    let output = fs::read_to_string(&watch_log).unwrap();
    assert!(output.contains("127.0.0.1_1: Cancelled\n"), "{output}");

    let output = sandbox.run(&detached);
    let expected = "Submitted run 3 (run daily)";
    assert!(output.starts_with(expected), "{output}");
    assert_eq!(sandbox.run(&["cancel"]), "Cancelling run 3 (run daily)\n");
    let output = sandbox.run(&["watch", "3"]);
    assert!(output.contains("127.0.0.1_1: Cancelled\n"), "{output}");
    kill("-TERM", &daemon);
    assert!(daemon.wait().unwrap().success());
}

#[cfg(unix)]
#[test]
fn daemon_of_another_version() {
    use std::os::unix::net::UnixListener;

    use maa_daemon::PROTOCOL;
    use serde_json::json;

    let sandbox = Sandbox::new();
    let device = "device = { type = 'PlayCover', address = '127.0.0.1:1' }";
    sandbox.write("profiles/default.toml", &format!("version = 2\n{device}"));
    sandbox.install_core();
    fs::create_dir_all(sandbox.dir("state")).unwrap();
    let listener = UnixListener::bind(sandbox.dir("state/daemon.sock")).unwrap();
    let server = thread::spawn(move || {
        let current = concat!("maa-cli/", env!("MAA_VERSION"));
        let old = "maa-cli/0.0.0";
        let refused = json!({"error":{"message":"submission reached the old daemon"}});
        for (protocol, server, request) in [
            (PROTOCOL, old, Some(("run.submit", refused))),
            (PROTOCOL, old, Some(("run.list", json!({"result": []})))),
            (1, "maa-cli/0.8.0-beta.2", None),
            (PROTOCOL + 1, current, None),
            (PROTOCOL, old, Some(("device.click", json!({"result": {}})))),
            // Disconnect before answering the last submission.
            (PROTOCOL, current, Some(("run.submit", json!(null)))),
        ] {
            let (mut client, _) = listener.accept().unwrap();
            let mut requests = BufReader::new(client.try_clone().unwrap()).lines();
            let mut receive = || {
                let line = requests.next().unwrap().unwrap();
                serde_json::from_str::<serde_json::Value>(&line).unwrap()
            };
            let hello = receive();
            assert_eq!(hello["method"], "hello");
            let result = json!({"protocol":protocol, "server":server});
            let answer = json!({"jsonrpc":"2.0", "id":hello["id"], "result":result});
            writeln!(client, "{answer}").unwrap();
            let Some((method, mut answer)) = request else {
                assert!(requests.next().is_none());
                continue;
            };
            let request = receive();
            assert_eq!(request["method"], method);
            if answer.is_null() {
                return;
            }
            answer["jsonrpc"] = json!("2.0");
            answer["id"] = request["id"].clone();
            writeln!(client, "{answer}").unwrap();
        }
    });
    let stderr = sandbox.fail(&["closedown"]);
    assert!(stderr.contains("maa daemon restart"), "{stderr}");
    assert!(
        stderr.contains("submission reached the old daemon"),
        "{stderr}"
    );
    let output = sandbox.maa(&["ps"]);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("Using daemon maa-cli/0.0.0"), "{stderr}");
    // A local fallback would succeed because the game is already closed.
    for protocol in [1, PROTOCOL + 1] {
        let stderr = sandbox.fail(&["closedown"]);
        assert!(
            stderr.contains(&format!("daemon protocol {protocol}")),
            "{stderr}"
        );
        assert!(stderr.contains("maa daemon restart"), "{stderr}");
    }
    let output = sandbox.maa(&["click", "640", "360"]);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("Using daemon maa-cli/0.0.0"), "{stderr}");
    let stderr = sandbox.fail(&["closedown"]);
    assert!(!stderr.contains("maa daemon restart"), "{stderr}");
    assert!(
        stderr.contains("the connection to the daemon has failed"),
        "{stderr}"
    );
    server.join().unwrap();
}

/// Waits until the process has logged this text.
#[cfg(unix)]
#[track_caller]
fn wait_for_log(log: &Path, text: &str, process: &mut Child) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let running = Instant::now() < deadline && process.try_wait().unwrap().is_none();
        let content = fs::read_to_string(log).unwrap();
        if content.contains(text) {
            return;
        }
        assert!(running, "{content}");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn task_names_round_trip() {
    let sandbox = Sandbox::new();
    sandbox.run(&["init", "Generic", "--name", "phone.alt"]);
    sandbox.fail(&["init", "Generic", "--name", "phone.alt.toml"]);
    sandbox.write(
        "tasks/daily.json",
        r#"{"version":2,"tasks":[{"type":"Mall"}]}"#,
    );
    sandbox.write("tasks/daily.yaml", "version: 2\ntasks: [{type: Award}]");
    sandbox.write(
        "tasks/daily.alt.yaml",
        "version: 2\ntasks: [{type: Recruit}]",
    );
    sandbox.write("tasks/notes.txt", "ignore");
    assert_eq!(sandbox.run(&["list"]), "daily\ndaily.alt\n");
    for (name, kind) in [
        ("daily", "Mall"),
        ("daily.yaml", "Award"),
        ("daily.alt", "Recruit"),
    ] {
        let preview = sandbox.run(&["run", name, "-p", "phone.alt", "--dry-run"]);
        assert!(preview.contains(kind), "{preview}");
    }
}

#[test]
fn init_and_convert() {
    let sandbox = Sandbox::new();

    sandbox.run(&["init", "Generic"]);
    sandbox.run(&["fight", "--dry-run"]);
    let stderr = sandbox.fail(&["init", "AVD"]);
    assert!(stderr.contains("default.toml already exists"), "{stderr}");
    sandbox.run(&["init", "AVD", "--name", "avd"]);
    sandbox.run(&["fight", "--dry-run", "-p", "avd"]);

    let profile = sandbox.dir("config").join("profiles").join("default.toml");
    let json = sandbox.dir("default.json");
    sandbox.run(&["convert", profile.to_str().unwrap(), json.to_str().unwrap()]);
    let converted: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
    let original: toml::Table = fs::read_to_string(&profile).unwrap().parse().unwrap();
    assert_eq!(converted, serde_json::to_value(original).unwrap());
}

#[test]
fn migrate_wpf_preserves_existing_files() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
    let profile = include_str!("../fixtures/gui.new.json");
    fs::write(sandbox.dir("gui.json"), profile)?;
    fs::write(sandbox.dir("gui.toml"), "edited task")?;

    let output = sandbox.maa(&["migrate", "wpf", "gui.json"]);
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(sandbox.dir("gui.toml"))?, "edited task");

    let output = sandbox.maa(&["migrate", "wpf", "gui.json", "gui.json"]);
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(sandbox.dir("gui.json"))?, profile);
    Ok(())
}

#[test]
fn migrate_wpf_warns_even_for_a_complete_profile() {
    let sandbox = Sandbox::new();
    let help = sandbox.run(&["migrate", "wpf", "--help"]);
    assert!(help.contains("Experimental") && help.contains("inaccurate"));
    fs::write(
        sandbox.dir("gui.json"),
        include_str!("../fixtures/gui.new.json"),
    )
    .unwrap();
    let output = sandbox.maa(&["migrate", "wpf", "gui.json"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("Experimental") && stderr.contains("inaccurate"));
    assert!(!stderr.contains("Migration summary"));
    assert!(
        fs::read_to_string(sandbox.dir("gui.toml"))
            .unwrap()
            .contains("Award")
    );

    let output = sandbox.maa(&["migrate", "wpf", "gui.json", "out.txt"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("Unsupported output format"), "{stderr}");
    assert!(!sandbox.dir("out.txt").exists());
}

#[test]
fn migrate_wpf_without_activity_data() {
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.dir("gui.json"),
        r#"{
        "ConfigVersion": 1,
        "Configurations": {"Default": {"TaskQueue": [
            {"$type":"FightTask","IsEnable":true,"UseOptionalStage":true,"StagePlan":["EX-9"]},
            {"$type":"InfrastTask","IsEnable":true,"SendClue":true}
        ]}}
    }"#,
    )
    .unwrap();
    let output = sandbox.maa(&["migrate", "wpf", "gui.json", "out.json"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let summary = stderr.split_once("Migration summary").unwrap().1;
    for text in [
        "EX-9",
        "always open",
        "Mode",
        "RoomList",
        "DormThreshold",
        "Experimental",
    ] {
        assert!(summary.contains(text), "{stderr}");
    }
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(sandbox.dir("out.json")).unwrap()).unwrap();
    assert_eq!(config["tasks"][0]["params"]["stage"], "EX-9");
    assert_eq!(config["tasks"][1]["params"]["reception_send_clue"], true);
    assert!(
        stderr.contains("the client in the GUI is unknown"),
        "{stderr}"
    );
}

#[test]
fn migrate_wpf_creates_tasks_of_config_v2() {
    let sandbox = Sandbox::new();
    sandbox.write(
        "profiles/default.toml",
        "version = 2\ndevice.type = 'Generic'",
    );
    fs::write(
        sandbox.dir("gui.json"),
        r#"{
        "ConfigVersion": 1,
        "Configurations": {"Default": {
            "TaskQueue": [
                {"$type":"StartUpTask","IsEnable":true,"AccountSwitchEnabled":true,"AccountName":"main"},
                {"$type":"FightTask","IsEnable":true,"StagePlan":["CE-6"]}
            ],
            "Gui": {"RuntimeSettings": {"ClientType":"Official","StartGame":true}}
        }}
    }"#,
    )
    .unwrap();
    sandbox.run(&["migrate", "wpf", "gui.json", "config/tasks/daily.toml"]);
    assert_eq!(
        sandbox.run(&["run", "daily", "--dry-run"]),
        r#"Account main
- StartUp
- Fight: {"stage":"CE-6","series":0,"client_type":"Official","server":"CN"}
"#
    );
}

const PROFILE_V2: &str = r#"
version = 2
account = "1234"

[device]
type = "Generic"
address = "127.0.0.1:5555"

[report.penguin]
enable = true
id = "12345678"
"#;

const TASKS_V2: &str = r#"
version = 2

[[tasks]]
type = "Fight"
params = { series = 1 }

[tasks.inputs]
medicine = { id = "medicine", default = 0 }
stage = { id = "stage", options = ["1-7", "CE-6"], default_index = 1 }

[[tasks.overrides]]
if = { date_from = "2020-01-01T00:00:00" }
params = { times = 2 }

[[tasks]]
type = "Mall"
name = "shop"
if = { date_until = "2020-01-01T00:00:00" }

[[sessions]]
account = "1234"

[[sessions]]
account = "5678"
set = { stage = "CE-6", medicine = 3 }
"#;

impl Sandbox {
    fn write(&self, path: &str, content: &str) {
        let path = self.dir("config").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// Runs `maa`, asserts that it fails and returns its stderr.
    fn fail(&self, args: &[&str]) -> String {
        let output = self.maa(args);
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(!output.status.success(), "{stderr}");
        assert!(!stderr.contains("panicked"), "{stderr}");
        stderr
    }
}

#[test]
fn preview_task_file_of_v2() {
    let sandbox = Sandbox::new();
    sandbox.write("profiles/default.toml", PROFILE_V2);
    sandbox.write("tasks/daily.toml", TASKS_V2);

    let report = r#""client_type":"Official","server":"CN","report_to_penguin":true,"penguin_id":"12345678""#;
    let skipped = r#"skipped, condition not met: date_until: "2020-01-01T00:00:00""#;
    assert_eq!(
        sandbox.run(&["run", "daily", "--dry-run", "-S", "medicine=1"]),
        format!(
            r#"Account 1234
- StartUp
- Fight: {{"stage":"1-7","medicine":1,"times":2,"series":1,{report}}}
  overrides[0] applies
  stage comes from its input
  medicine comes from `--set`
- Mall (shop): {skipped}
Account 5678
- StartUp
- Fight: {{"stage":"CE-6","medicine":1,"times":2,"series":1,{report}}}
  overrides[0] applies
  stage comes from `set` of the session
  medicine comes from `--set`
- Mall (shop): {skipped}
Close the game
"#
        )
    );
    // Nothing was downloaded or started.
    assert!(!sandbox.dir("cache").exists());
    assert!(!sandbox.dir("state").exists());

    // Without a terminal, there is nobody to ask.
    let mut command = sandbox.command(&["run", "daily", "--dry-run"]);
    let output = command.stdin(Stdio::null()).output().unwrap();
    assert!(output.status.success());

    let skipped =
        "version = 2\ntasks = [{ type = 'Mall', if = { date_until = '2020-01-01T00:00:00' } }]";
    sandbox.write("tasks/skipped.toml", skipped);
    sandbox.write("cli.toml", "resource.auto_update = false");
    assert!(
        sandbox
            .run(&["run", "skipped", "--dry-run"])
            .ends_with("Nothing to do\n")
    );
}

#[test]
fn preview_warns_about_the_current_account_and_unused_answers() {
    let sandbox = Sandbox::new();
    sandbox.write("profiles/default.toml", PROFILE_V2);
    sandbox.write(
        "tasks/daily.yaml",
        r"{ version: 2, start_game: false, tasks: [
            { type: Mall },
            { type: Award, inputs: { mail: { id: mail }, enable: { id: award, default: true } } },
        ] }",
    );
    let output = sandbox.maa(&[
        "run",
        "daily",
        "--dry-run",
        "-S",
        "mail=true",
        "-S",
        "award=false",
    ]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Account (current)\n\
         - Mall: {}\n\
         - Award: skipped, disabled\n  \
           enable comes from `--set`\n\
         Close the game\n"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("current account of the game"), "{stderr}");
    assert!(
        stderr.contains("The answer to `mail` is not used"),
        "{stderr}"
    );
    assert!(!stderr.contains("`award`"), "{stderr}");
}

#[test]
fn side_stories_decide_conditions_of_v2() {
    let sandbox = Sandbox::new();
    sandbox.write("profiles/default.toml", PROFILE_V2);
    sandbox.write(
        "tasks/daily.yaml",
        r"{ version: 2, tasks: [
            { type: Mall, if: { on_side_story: true } },
            { type: Award, params: { enable: false } },
        ] }",
    );
    let args = ["run", "daily", "--dry-run"];
    let stderr = sandbox.fail(&args);
    assert!(stderr.contains("run `maa hot-update`"), "{stderr}");

    let preview = |expire: &str| {
        let time = format!(
            r#""Tip": "", "UtcStartTime": "2020/01/01 00:00:00", "UtcExpireTime": "{expire}", "TimeZone": 8"#
        );
        let activities = format!(
            r#"{{ "Official": {{
                "sideStoryStage": {{ "SS": {{ "Activity": {{ {time} }}, "Stages": [] }} }},
                "resourceCollection": {{ {time} }}
            }} }}"#
        );
        fs::create_dir_all(sandbox.dir("cache")).unwrap();
        fs::write(sandbox.dir("cache/StageActivityV2.json"), activities).unwrap();
        sandbox.run(&args)
    };
    let open = preview("2999/01/01 00:00:00");
    assert!(open.contains("- Mall: {}\n"), "{open}");
    assert!(open.contains("- Award: skipped, disabled\n"), "{open}");
    let closed = preview("2020/01/02 00:00:00");
    assert!(
        closed.contains("- Mall: skipped, condition not met: on_side_story: true\n"),
        "{closed}"
    );
}

#[test]
fn preset_commands() {
    let sandbox = Sandbox::new();
    sandbox.write("profiles/default.toml", PROFILE_V2);

    let output = sandbox.maa(&["fight", "1-7", "--dry-run"]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.starts_with("Account (current)\n- Fight: "),
        "{stdout}"
    );
    assert!(stdout.contains(r#""stage":"1-7""#), "{stdout}");
    assert!(stdout.contains(r#""penguin_id":"12345678""#), "{stdout}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("current account of the game"), "{stderr}");

    assert_eq!(
        sandbox.run(&["startup", "--dry-run"]),
        "Account 1234\n- StartUp\n"
    );
    assert_eq!(sandbox.run(&["closedown", "--dry-run"]), "Close the game\n");
    // Only an environment can be started and stopped apart from the game.
    for command in ["start", "stop"] {
        let stderr = sandbox.fail(&["device", command]);
        assert!(
            stderr.contains("only start or stop MuMu, LDPlayer, Waydroid or an AVD"),
            "{stderr}"
        );
    }

    // The profile decides these.
    for args in [
        ["startup", "Official"],
        ["closedown", "Official"],
        ["fight", "--client-type=Official"],
        ["fight", "--report-to-penguin"],
    ] {
        let stderr = sandbox.fail(&args);
        assert!(stderr.contains("unexpected argument"), "{stderr}");
    }

    sandbox.write("overlays/fight.toml", "stone = 0");
    let stderr = sandbox.fail(&["fight", "--dry-run"]);
    assert!(
        stderr.contains("fight.toml has no effect any more"),
        "{stderr}"
    );
}

#[test]
fn commands_check_the_version_of_config() {
    let sandbox = Sandbox::new();
    sandbox.write("tasks/daily.toml", TASKS_V2);
    sandbox.write("tasks/old.toml", "tasks = []");
    let assert_error = |args: &[&str], expected: &str| {
        let stderr = sandbox.fail(args);
        assert!(stderr.contains(expected), "{stderr}");
    };

    assert_error(&["run", "daily"], "There is no profile `default` in ");
    sandbox.write("profiles/old.toml", "version = 1\n[connection]");
    assert_error(&["run", "daily", "-p", "old"], "old.toml uses config v1");
    for command in [&["fight"][..], &["device", "stop"]] {
        let expected = "old.toml uses config v1, but config v2 is required";
        assert_error(&[command, &["-p", "old"]].concat(), expected);
    }
    assert_error(
        &["run", "old", "-S", "stage=1-7"],
        "`--set` requires config v2",
    );
    assert_error(&["run", "old", "-d"], "`--detach` requires config v2");

    // There is no MaaCore, but the hint comes first.
    let hint = "old.toml uses config v1, which 0.9 will not support";
    assert_error(&["run", "old"], hint);
    sandbox.write("tasks/explicit.toml", "version = 1\ntasks = []");
    let stderr = sandbox.fail(&["run", "explicit"]);
    assert!(!stderr.contains("0.9"), "{stderr}");

    sandbox.write("profiles/default.toml", PROFILE_V2);
    assert_error(
        &["run", "old"],
        "The profile uses config v2, but the task file ",
    );
    assert_error(&["run", "missing"], "File not found");
    assert_error(
        &["run", "daily", "-S", "stag=1-7", "--dry-run"],
        "no input has the id `stag`",
    );

    sandbox.write("profiles/new.toml", "version = 3");
    assert_error(&["run", "daily", "-p", "new"], "unsupported version 3");
}

#[test]
fn version_without_core() {
    let sandbox = Sandbox::new();
    let output = sandbox.maa(&["version"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(output.stdout.starts_with(b"maa-cli v"));
    assert!(
        stderr.contains("Failed to get the version of MaaCore"),
        "{stderr}"
    );
}

#[test]
#[cfg(windows)]
fn console_log_keeps_stdout_and_the_final_error() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
    let log = sandbox.dir("logs/console.log");
    // The version command also starts a child process to load MaaCore.
    for _ in 0..2 {
        let output = sandbox
            .command(&["version", "--console-log"])
            .arg(&log)
            .output()?;
        assert!(!output.status.success());
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
    }
    let output = fs::read_to_string(log)?;
    assert_eq!(output.matches("maa-cli v").count(), 2);
    assert_eq!(
        output
            .matches("Error: Failed to get the version of MaaCore")
            .count(),
        2
    );
    Ok(())
}

#[test]
#[ignore = "need installed MaaCore"]
fn version_of_real_core() {
    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    let sandbox = Sandbox::new();
    let mut command = sandbox.command(&["version", "maa-core"]);
    // MaaCore is installed there.
    let output = command.env_remove("MAA_DATA_DIR").output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.starts_with("MaaCore v"),
        "{output:?}"
    );
}

/// Uses the real MaaCore with a program that pretends to be adb and shows a white screen.
#[cfg(unix)]
#[test]
#[ignore = "need installed MaaCore"]
fn run_v2_with_real_core() {
    use std::os::unix::fs::PermissionsExt;

    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    let sandbox = Sandbox::new();
    let adb = sandbox.dir("adb");
    let script = r#"case "$*" in
connect*) echo connected ;;
*android_id) echo 0123456789abcdef ;;
*version.release) echo 11 ;;
*'wm size'*) printf '1920\n1080\n' ;;
*gzip*) gzip -1 < screen ;;
*'input tap'*) echo "$*" > clicked ;;
*force-stop*) echo "$*" > closed ;;
esac
"#;
    let dir = sandbox.root.path().display();
    fs::write(&adb, format!("#!/bin/sh\ncd '{dir}'\n{script}")).unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    // Width, height, format and opaque pixels.
    let mut screen: Vec<u8> = [1920u32, 1080, 1].map(u32::to_le_bytes).concat();
    screen.resize(screen.len() + 1920 * 1080 * 4, 0xff);
    fs::write(sandbox.dir("screen"), screen).unwrap();

    let device = format!(
        "adb_path = {adb:?}\n[device.controller]\ntype = 'ADB'\ntouch_mode = 'ADB'\nconfig = 'General'\n[report"
    );
    let profile = PROFILE_V2.replace("[report", &device);
    sandbox.write("profiles/default.toml", &profile);
    sandbox.write(
        "tasks/daily.toml",
        &format!("close_game = false\n{TASKS_V2}"),
    );
    sandbox.write(
        "cli.toml",
        "resource.auto_update = false\nhot_update.api_url = 'http://127.0.0.1:1'",
    );
    let command = |args: &[&str]| {
        let mut command = sandbox.command(args);
        // MaaCore is installed there.
        command.env_remove("MAA_DATA_DIR");
        command
    };

    // There is nothing to fight on a white screen.
    let output = command(&["fight", "1-7"]).output().unwrap();
    let summary = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Run failed"), "{stderr}");
    assert!(summary.contains("[Fight] "), "{summary}");
    assert!(summary.contains(" Error\n"), "{summary}");
    assert!(!sandbox.dir("closed").exists());

    let mut daemon = start_daemon(command(&["daemon", "serve"]));
    fs::write(sandbox.dir("screen.png"), "previous").unwrap();
    for file in ["-", "screen.png"] {
        let output = command(&["screencap", file]).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let png = if file == "-" {
            output.stdout
        } else {
            assert_eq!(output.stdout, b"");
            fs::read(sandbox.dir(file)).unwrap()
        };
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.ends_with(b"IEND\xae\x42\x60\x82"));
    }
    let output = command(&["click", "640", "360"]).output().unwrap();
    assert!(
        output.status.success() && output.stdout.is_empty(),
        "{output:?}"
    );
    assert!(sandbox.dir("clicked").exists());

    let log = sandbox.dir("log");
    let mut child = command(&["run", "daily"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    wait_for_log(&log, "StartUp Start", &mut child);
    let list = sandbox.run(&["ps"]);
    assert!(list.contains("run daily"), "{list}");
    assert!(list.contains("Running: StartUp (1/"), "{list}");
    let watch_log = sandbox.dir("watch_log");
    let mut watch = command(&["watch", "1"])
        .stdout(fs::File::create(&watch_log).unwrap())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for_log(&watch_log, "[Fight] Pending", &mut watch);
    assert_eq!(sandbox.run(&["cancel"]), "Cancelling run 1 (run daily)\n");

    let output = child.wait_with_output().unwrap();
    let stderr = fs::read_to_string(&log).unwrap();
    assert!(!output.status.success());
    assert!(stderr.contains("Interrupted by user!"), "{stderr}");
    assert!(stderr.contains("Account 1234"), "{stderr}");
    let summary = String::from_utf8_lossy(&output.stdout);
    assert!(summary.contains(" Stopped\n"), "{summary}");
    assert!(summary.contains("Account 5678\n"), "{summary}");
    assert!(summary.contains("[Fight] Skipped\n"), "{summary}");
    assert!(watch.wait().unwrap().success());
    let output = fs::read_to_string(watch_log).unwrap();
    assert_eq!(output.matches("Summary\n").count(), 1, "{output}");
    assert!(output.ends_with(&*summary), "{output}");
    let finished = sandbox.run(&["watch", "1"]);
    assert!(!finished.contains("Progress\n"), "{finished}");
    assert!(finished.ends_with(&*summary));
    assert!(!sandbox.dir("closed").exists());

    let output = command(&["closedown"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let closed = fs::read_to_string(sandbox.dir("closed")).unwrap();
    assert!(closed.contains("com.hypergryph.arknights"), "{closed}");

    kill("-TERM", &daemon);
    assert!(daemon.wait().unwrap().success());
}
