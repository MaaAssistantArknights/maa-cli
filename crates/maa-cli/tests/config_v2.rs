//! Run `maa` with config v2. The directories of the user are never touched.

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const PROFILE: &str = r#"
version = 2
account = "1234"

[connection]
type = "ADB"
address = "127.0.0.1:5555"

[report.penguin]
enable = true
id = "12345678"
"#;

const DAILY: &str = r#"
version: 2
close_game: true
tasks:
  - type: Fight
    params:
      stage: { input: { id: stage, options: ["1-7", "CE-6"], default_index: 1 } }
      medicine: { if: { stage: "CE-6" }, input: { id: medicine, default: 0 } }
  - type: Mall
    name: shop
    if: { all: [{ weekdays: [Mon] }, { not: { weekdays: [Mon] } }] }
sessions:
  - account: "1234"
  - account: "5678"
    set: { stage: "CE-6", medicine: 3 }
"#;

fn write(root: &Path, path: &str, content: &str) {
    let path = root.join("config").join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_maa"));
    command.arg("--batch").args(args);
    for (name, dir) in [
        ("MAA_CONFIG_DIR", "config"),
        ("MAA_STATE_DIR", "state"),
        ("MAA_CACHE_DIR", "cache"),
        ("MAA_DATA_DIR", "data"),
    ] {
        command.env(name, root.join(dir));
    }
    command
}

fn maa(root: &Path, args: &[&str]) -> Output {
    command(root, args).output().unwrap()
}

fn stdout(output: &Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    assert!(!output.status.success(), "{output:?}");
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn preview_accounts() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "profiles/default.toml", PROFILE);
    write(dir.path(), "tasks/daily.yaml", DAILY);

    let preview = |args: &[&str]| {
        let args = [&["run", "daily", "--dry-run"], args].concat();
        stdout(&maa(dir.path(), &args))
    };
    let report = r#""client_type":"Official","server":"CN","report_to_penguin":true,"penguin_id":"1******8""#;
    let skipped = "- shop: skipped, condition not met: ";
    let output = preview(&[]);
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines[0], "Account: 1**4");
    assert!(lines[1].starts_with("- StartUp: ") && lines[1].contains("1**4"));
    assert_eq!(lines[2], format!(r#"- Fight: {{"stage":"1-7",{report}}}"#));
    assert_eq!(lines[3], "  stage from the default");
    assert!(lines[4].starts_with(skipped));
    assert_eq!(lines[5], "Account: 5**8");
    assert!(lines[7].starts_with(r#"- Fight: {"stage":"CE-6","medicine":3,"#));
    assert_eq!(lines[8], "  stage from `set` of the session");
    assert_eq!(lines[11], "Finally: close the game");

    let output = preview(&["-S", "stage=1-7"]);
    assert_eq!(output.matches(r#""stage":"1-7""#).count(), 2);
    assert!(!output.contains("medicine"));
    assert_eq!(output.matches("stage from --set").count(), 2);

    // Nothing has been loaded, connected or downloaded.
    assert!(!dir.path().join("state").exists());
    assert!(!dir.path().join("cache").exists());
}

#[test]
fn preview_preset() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "profiles/default.toml", PROFILE);

    let output = maa(dir.path(), &["fight", "1-7", "--dry-run"]);
    assert!(stdout(&output).contains(r#""penguin_id":"1******8""#));
    assert!(String::from_utf8_lossy(&output.stderr).contains("uses the current account"));

    let output = maa(dir.path(), &["startup", "--dry-run"]);
    assert_eq!(
        stdout(&output),
        "- StartUp: {\"start_game_enabled\":true,\"client_type\":\"Official\",\"account_name\":\"1**4\"}\n"
    );
    let output = maa(dir.path(), &["closedown", "--dry-run"]);
    assert_eq!(
        stdout(&output),
        "- CloseDown: {\"client_type\":\"Official\"}\n"
    );

    let output = maa(dir.path(), &[
        "fight",
        "--client-type",
        "Official",
        "--dry-run",
    ]);
    assert!(stderr(&output).contains("`client_type` is set by the profile"));

    write(dir.path(), "overlays/fight.toml", "stone = 0");
    let output = maa(dir.path(), &["fight", "--dry-run"]);
    assert!(stderr(&output).contains("has no effect with a profile of version 2"));
}

#[test]
fn versions_must_match() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "tasks/daily.yaml", DAILY);
    write(dir.path(), "tasks/old.toml", "tasks = []");
    let run = |args: &[&str]| stderr(&maa(dir.path(), args));

    assert!(run(&["run", "daily"]).contains("the profile does not"));
    assert!(run(&["run", "old", "-S", "stage=1-7"]).contains("requires a task file"));
    assert!(run(&["closedown", "--runtime"]).contains("requires a profile of version 2"));

    write(dir.path(), "profiles/default.toml", PROFILE);
    assert!(run(&["run", "old"]).contains("the task file"));
    assert!(run(&["run", "missing"]).contains("File not found"));

    write(dir.path(), "profiles/new.toml", "version = 3");
    assert!(run(&["run", "daily", "-p", "new"]).contains("unsupported profile version 3"));
}

/// Uses the real MaaCore with a program that pretends to be adb and shows a white screen.
#[cfg(unix)]
#[test]
#[ignore = "need installed MaaCore"]
fn run_and_interrupt() {
    use std::{
        os::unix::fs::PermissionsExt,
        process::Stdio,
        thread,
        time::{Duration, Instant},
    };

    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    let script = r#"case "$*" in
devices) printf '127.0.0.1:5555\tdevice\n' ;;
connect*) echo connected ;;
*android_id) echo 0123456789abcdef ;;
*version.release) echo 11 ;;
*'wm size'*) printf '1920\n1080\n' ;;
*gzip*) gzip -1 < screen ;;
esac
"#;
    fs::write(
        &adb,
        format!("#!/bin/sh\ncd '{}'\n{script}", dir.path().display()),
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    // Width, height, format and opaque pixels.
    let mut screen: Vec<u8> = [1920u32, 1080, 1].map(u32::to_le_bytes).concat();
    screen.resize(screen.len() + 1920 * 1080 * 4, 0xff);
    fs::write(dir.path().join("screen"), screen).unwrap();

    let connection = format!(
        "adb_path = {:?}\ntouch_mode = \"Adb\"\nconfig = \"General\"\n",
        adb
    );
    let profile = PROFILE.replace("[report", &format!("{connection}[report"));
    write(dir.path(), "profiles/default.toml", &profile);
    write(dir.path(), "tasks/daily.yaml", DAILY);
    write(dir.path(), "cli.toml", "resource.auto_update = false");
    let command = |args: &[&str]| {
        let mut command = command(dir.path(), args);
        // MaaCore is installed there.
        command.env_remove("MAA_DATA_DIR");
        command
    };

    // There is nothing to fight on a white screen.
    let output = command(&["fight", "1-7"]).output().unwrap();
    let error = stderr(&output);
    assert!(error.contains("Some error occurred"));
    let summary = String::from_utf8_lossy(&output.stdout);
    assert!(
        summary.contains("[Fight] ") && summary.contains(" Error\n"),
        "{summary}{error}"
    );

    let mut child = command(&["-v", "run", "daily", "--log-file=log"])
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !fs::read_to_string(dir.path().join("log")).is_ok_and(|log| log.contains("StartUp Start"))
    {
        assert!(Instant::now() < deadline && child.try_wait().unwrap().is_none());
        thread::sleep(Duration::from_millis(50));
    }
    let kill = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status();
    assert!(kill.unwrap().success());
    let output = child.wait_with_output().unwrap();
    assert!(stderr(&output).contains("Interrupted by user!"));
    let summary = String::from_utf8_lossy(&output.stdout);
    assert!(summary.contains(" Stopped\n"), "{summary}");
    assert!(summary.contains("[CloseDown] Unstarted\n"), "{summary}");
}
