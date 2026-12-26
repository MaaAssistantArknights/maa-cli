//! Smoke tests that run the `maa` binary end to end.
//!
//! Each test points every maa directory at its own temp directory, so they never touch the
//! user's real directories and can run in parallel with each other and with unit tests.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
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

#[test]
fn broken_cli_config_only_blocks_commands_that_require_it() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.dir("config"))?;
    fs::write(sandbox.dir("config/cli.toml"), "[invalid")?;

    sandbox.run(&["dir", "config"]);
    sandbox.run(&["version", "cli"]);
    sandbox.run(&["init"]);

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

#[test]
fn hot_update() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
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
    fs::create_dir_all(sandbox.dir("config"))?;
    fs::write(
        sandbox.dir("config/cli.toml"),
        format!(
            "[resource.source]\ntype = 'git'\nurl = '{}'",
            repo.display()
        ),
    )?;

    sandbox.run(&["hot-update"]);
    let installed = sandbox.run(&["dir", "hot-update"]);
    assert!(
        Path::new(installed.trim_end())
            .join("resource/version.json")
            .is_file()
    );
    Ok(())
}

#[test]
fn failed_updates_do_not_prevent_runs() {
    let sandbox = Sandbox::new();
    sandbox.write("cli.toml", "hot_update.api_url = 'http://127.0.0.1:1'");
    let stderr = sandbox.fail(&["hot-update"]);
    assert!(!stderr.contains("the existing ones are used"), "{stderr}");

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
fn cleanup() {
    let sandbox = Sandbox::new();
    let cli_cache = sandbox.dir("cache").join("foo.zip");
    let core_cache = sandbox.dir("state").join("cache").join("foo");
    let debug = sandbox.dir("state").join("debug").join("asst.log");
    let device = sandbox.dir("state").join("devices").join("127.0.0.1_5555");
    let device_cache = device.join("cache").join("foo");
    let device_debug = device.join("debug").join("asst.log");
    let lock = device.join("device.lock");
    let paths = [
        &cli_cache,
        &core_cache,
        &debug,
        &device_cache,
        &device_debug,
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
    let global = "version = 2\nclient_type = 'YoStarEN'\ndevice.type = 'ADB'";
    sandbox.write("profiles/global.toml", global);
    assert!(is_current(&[], "4"));
    assert!(is_current(&["-p", "global"], "-11"));

    let stderr = sandbox.fail(&["remainder", "3", "-p", "missing"]);
    assert!(stderr.contains("There is no profile `missing`"), "{stderr}");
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
    fs::create_dir_all(sandbox.dir("data/resource")).unwrap();
    assert_eq!(sandbox.run(&["closedown"]), "");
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
    fs::create_dir_all(sandbox.dir("data/resource")).unwrap();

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

#[cfg(unix)]
#[test]
fn serve() {
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
    };

    let sandbox = Sandbox::new();
    let mut daemon = sandbox
        .command(&["serve", "--idle-timeout", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut output = BufReader::new(daemon.stdout.take().unwrap());
    output.read_line(&mut line).unwrap();
    assert_eq!(line, "The daemon is ready\n");

    let another = sandbox.maa(&["serve"]);
    assert!(!another.status.success());
    let error = String::from_utf8(another.stderr).unwrap();
    assert!(error.contains("another daemon is running"), "{error}");

    let mut stream = UnixStream::connect(sandbox.dir("state/daemon.sock")).unwrap();
    let hello = r#"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"protocol":1,"client":"x"}}"#;
    writeln!(stream, "{hello}").unwrap();
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).unwrap();
    assert!(answer.contains("maa-cli/"), "{answer}");

    let id = daemon.id().to_string();
    let stop = Command::new("kill").args(["-TERM", &id]).status().unwrap();
    assert!(stop.success());
    assert!(daemon.wait().unwrap().success());
    assert!(!sandbox.dir("state/daemon.sock").exists());
}

#[test]
fn init_preserves_existing_profile_on_eof() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
    let profile = sandbox.dir("config/profiles/default.json");
    fs::create_dir_all(sandbox.dir("config/profiles"))?;
    let original = r#"{"connection":{"preset":"PlayCover"}}"#;
    fs::write(&profile, original)?;

    let answers = sandbox.dir("answers");
    fs::write(&answers, "1\n5\n")?;
    let output = sandbox
        .command(&["init", "--force"])
        .stdin(fs::File::open(answers)?)
        .output()?;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("input ended"), "{stderr}");
    assert_eq!(fs::read_to_string(profile)?, original);
    Ok(())
}

#[test]
fn init_and_convert() {
    let sandbox = Sandbox::new();

    sandbox.run(&["init"]);
    let profile = sandbox.dir("config").join("profiles").join("default.toml");
    assert!(profile.exists());
    // The preset commands need a profile of config v2.
    sandbox.run(&["fight", "--dry-run"]);

    // An existing profile is not overwritten without --force
    assert!(!sandbox.maa(&["init"]).status.success());
    sandbox.run(&["init", "--force"]);

    let json = sandbox.dir("default.json");
    sandbox.run(&["convert", profile.to_str().unwrap(), json.to_str().unwrap()]);
    let converted: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
    let original: toml::Table = fs::read_to_string(&profile).unwrap().parse().unwrap();
    assert_eq!(converted, serde_json::to_value(original).unwrap());
}

#[test]
fn migrate_v1() {
    let sandbox = Sandbox::new();
    let migrate = |kind: &str, input: &str, output: &str| {
        let (input, output) = (format!("config/{input}"), format!("config/{output}"));
        let output = sandbox.maa(&["migrate", "v1", kind, &input, &output]);
        let stderr = String::from_utf8(output.stderr).unwrap();
        (output.status.success(), stderr)
    };
    let profile = "[connection]\ndevice = \"127.0.0.1:5555\"\n";
    sandbox.write("profiles/default.toml", profile);
    sandbox.write(
        "tasks/daily.yaml",
        "{ closedown: true, tasks: [{ type: Fight, params: { stage: CE-6 } }] }",
    );

    let (success, notes) = migrate("profile", "profiles/default.toml", "profiles/new.toml");
    assert!(success, "{notes}");
    assert!(notes.contains("- `client_type`: "), "{notes}");
    let (success, notes) = migrate("task", "tasks/daily.yaml", "tasks/new.yaml");
    assert!(success, "{notes}");
    assert!(notes.contains("must be `Official`"), "{notes}");
    assert_eq!(
        sandbox.run(&["run", "new", "-p", "new", "--dry-run"]),
        r#"Account (current)
- Fight: {"stage":"CE-6","client_type":"Official","server":"CN"}
Close the game
"#
    );
    let original = fs::read_to_string(sandbox.dir("config/profiles/default.toml"));
    assert_eq!(original.unwrap(), profile);

    for (input, output, expected) in [
        ("tasks/daily.yaml", "tasks/new.yaml", "new.yaml exists"),
        // Only one of them would be used.
        ("tasks/daily.yaml", "tasks/daily.json", "daily.yaml exists"),
        (
            "tasks/new.yaml",
            "tasks/again.yaml",
            "does not use config v1",
        ),
        (
            "tasks/daily.yaml",
            "tasks/again.txt",
            "Unsupported output format",
        ),
        ("tasks/missing.yaml", "tasks/again.yaml", "File not found"),
    ] {
        let (success, stderr) = migrate("task", input, output);
        assert!(!success && stderr.contains(expected), "{stderr}");
    }
    assert!(!sandbox.dir("config/tasks/again.yaml").exists());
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
    sandbox.run(&["init"]);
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
        r#"Account m**n
- StartUp
- Fight: {"series":0,"stage":"CE-6","client_type":"Official","server":"CN"}
"#
    );
}

const PROFILE_V2: &str = r#"
version = 2
account = "1234"

[device]
type = "ADB"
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
stage = { id = "stage", options = ["1-7", "CE-6"], default_index = 1 }
medicine = { id = "medicine", default = 0 }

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

    let report = r#""client_type":"Official","server":"CN","report_to_penguin":true,"penguin_id":"1******8""#;
    let skipped = r#"skipped, condition not met: date_until: "2020-01-01T00:00:00""#;
    assert_eq!(
        sandbox.run(&["run", "daily", "--dry-run", "-S", "medicine=1"]),
        format!(
            r#"Account 1**4
- StartUp
- Fight: {{"series":1,"times":2,"stage":"1-7","medicine":1,{report}}}
  overrides[0] applies
  stage comes from its input
  medicine comes from `--set`
- Mall (shop): {skipped}
Account 5**8
- StartUp
- Fight: {{"series":1,"times":2,"stage":"CE-6","medicine":1,{report}}}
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
            { type: Award, inputs: { mail: { id: mail, type: bool }, enable: { id: award, default: true } } },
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
    assert!(stdout.contains(r#""penguin_id":"1******8""#), "{stdout}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("current account of the game"), "{stderr}");

    assert_eq!(
        sandbox.run(&["startup", "--dry-run"]),
        "Account 1**4\n- StartUp\n"
    );
    assert_eq!(sandbox.run(&["closedown", "--dry-run"]), "Close the game\n");
    // Only an environment can be started and stopped apart from the game.
    for command in ["start", "stop"] {
        let stderr = sandbox.fail(&["device", command]);
        assert!(stderr.contains("only Waydroid is supported"), "{stderr}");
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
    use std::{
        os::unix::fs::PermissionsExt,
        thread,
        time::{Duration, Instant},
    };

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

    let connection = format!("adb_path = {adb:?}\ntouch_mode = 'Adb'\nconfig = 'General'\n[report");
    let profile = PROFILE_V2.replace("[report", &connection);
    sandbox.write("profiles/default.toml", &profile);
    sandbox.write("tasks/daily.toml", TASKS_V2);
    sandbox.write("cli.toml", "resource.auto_update = false");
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
    assert!(stderr.contains("Some error occurred"), "{stderr}");
    assert!(summary.contains("[Fight] "), "{summary}");
    assert!(summary.contains(" Error\n"), "{summary}");
    assert!(!sandbox.dir("closed").exists());

    let output = command(&["closedown"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let closed = fs::read_to_string(sandbox.dir("closed")).unwrap();
    assert!(closed.contains("com.hypergryph.arknights"), "{closed}");

    let log = sandbox.dir("log");
    let mut child = command(&["run", "daily", "-v"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !fs::read_to_string(&log).unwrap().contains("StartUp Start") {
        assert!(Instant::now() < deadline && child.try_wait().unwrap().is_none());
        thread::sleep(Duration::from_millis(50));
    }
    let mut kill = Command::new("kill");
    let kill = kill.args(["-INT", &child.id().to_string()]).status();
    assert!(kill.unwrap().success());

    let output = child.wait_with_output().unwrap();
    let stderr = fs::read_to_string(&log).unwrap();
    assert!(!output.status.success());
    assert!(stderr.contains("Interrupted by user!"), "{stderr}");
    assert!(stderr.contains("Account 1**4"), "{stderr}");
    assert!(!stderr.contains("1234"), "{stderr}");
    let summary = String::from_utf8_lossy(&output.stdout);
    assert!(summary.contains(" Stopped\n"), "{summary}");
    assert!(summary.contains("Account 5**8\n"), "{summary}");
    assert!(summary.contains("[Fight] Unstarted\n"), "{summary}");
}
