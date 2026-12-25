//! Smoke tests that run the `maa` binary end to end.
//!
//! Each test points every maa directory at its own temp directory, so they never touch the
//! user's real directories and can run in parallel with each other and with unit tests.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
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

    let output = sandbox.maa(&["run", "daily", "--dry-run"]);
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
fn cleanup() {
    let sandbox = Sandbox::new();
    let cli_cache = sandbox.dir("cache").join("foo.zip");
    let core_cache = sandbox.dir("state").join("cache").join("foo");
    let debug = sandbox.dir("state").join("debug").join("asst.log");
    for path in [&cli_cache, &core_cache, &debug] {
        touch(path);
    }

    sandbox.run(&["cleanup"]);
    for path in [&cli_cache, &core_cache, &debug] {
        assert!(!path.exists(), "{} was not deleted", path.display());
    }

    assert!(
        sandbox
            .run(&["cleanup"])
            .contains("No files or directories to clean up.")
    );
}

#[test]
fn init_preserves_existing_profile_on_eof() -> std::io::Result<()> {
    let sandbox = Sandbox::new();
    let profile = sandbox.dir("config/profiles/default.json");
    fs::create_dir_all(sandbox.dir("config/profiles"))?;
    let original = r#"{"connection":{"preset":"PlayCover"}}"#;
    fs::write(&profile, original)?;

    let answers = sandbox.dir("answers");
    fs::write(&answers, "y\n5\n")?;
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
    let profile = sandbox.dir("config").join("profiles").join("default.json");
    assert!(profile.exists());

    // An existing profile is not overwritten without --force
    assert!(!sandbox.maa(&["init"]).status.success());
    sandbox.run(&["init", "--force"]);

    let toml = sandbox.dir("default.toml");
    sandbox.run(&["convert", profile.to_str().unwrap(), toml.to_str().unwrap()]);
    let converted: toml::Table = fs::read_to_string(&toml).unwrap().parse().unwrap();
    let original: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&profile).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(converted).unwrap(), original);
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
        "Always",
        "Mode",
        "RoomList",
        "DormThreshold",
        "Experimental",
    ] {
        assert!(summary.contains(text), "{stderr}");
    }
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(sandbox.dir("out.json")).unwrap()).unwrap();
    assert_eq!(
        config["tasks"][0]["variants"][0]["condition"]["type"],
        "Always"
    );
    assert_eq!(config["tasks"][1]["params"]["reception_send_clue"], true);
}
