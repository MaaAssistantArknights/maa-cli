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
fn askpass_only_answers_the_configured_key() -> anyhow::Result<()> {
    let sandbox = Sandbox::new();
    fs::create_dir(sandbox.dir("config"))?;
    let configure = |secret: &str| {
        fs::write(
            sandbox.dir("config/cli.toml"),
            format!(
                "[resource.remote]\nurl='git@example.invalid:repo'\nssh_key='my key'\npassphrase={secret}"
            ),
        )
    };
    let prompt = "Enter passphrase for key 'my key': ";
    let ask = |question: &str| {
        let mut cmd = sandbox.command(&[]);
        cmd.env("SSH_ASKPASS", env!("CARGO_BIN_EXE_maa"))
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env_remove("SSH_ASKPASS_PROMPT")
            .env("TEST_MAA_KEY", "fixture-value")
            .arg(question);
        cmd
    };
    for secret in ["'fixture-value'", "{env='TEST_MAA_KEY'}"] {
        configure(secret)?;
        let output = ask(prompt).output()?;
        assert!(output.status.success());
        assert_eq!(output.stdout, b"fixture-value\n");
        assert!(output.stderr.is_empty());
    }
    for output in [
        ask("user@host's password: ").output()?,
        ask("Enter passphrase for key 'other': ").output()?,
        ask("Are you sure you want to continue connecting?").output()?,
        ask(prompt).env("SSH_ASKPASS_PROMPT", "confirm").output()?,
        ask(prompt).arg("unexpected").output()?,
        ask(prompt).env_remove("SSH_ASKPASS_REQUIRE").output()?,
    ] {
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("fixture-value"));
    }
    configure("{cmd=['missing-maa-command','fixture-value']}")?;
    let failure = ask(prompt).output()?;
    assert!(!failure.status.success());
    assert!(failure.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&failure.stderr).contains("fixture-value"));
    for secret in [
        "true",
        "false",
        "{env='MISSING_MAA_KEY'}",
        "\"bad\\nvalue\"",
    ] {
        configure(secret)?;
        let output = ask(prompt).env_remove("MISSING_MAA_KEY").output()?;
        assert!(!output.status.success(), "{secret}");
        assert!(output.stdout.is_empty());
    }
    Ok(())
}

#[test]
fn hot_update_rechecks_fresh_api_files_and_git_resources() -> anyhow::Result<()> {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("repo");
    check_updates(
        &sandbox,
        sandbox.command(&[]),
        &format!("backend='git'\nurl={repo:?}"),
    )
}

#[test]
#[cfg(unix)]
fn git_transports_use_openssh_askpass() -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    const SSH: &str = r#"#!/bin/sh
set -eu
for arg in "$@"; do
    case "$arg" in
        -G) exit 0 ;;
        -i) identity=yes ;;
        "my key") key=yes ;;
    esac
done
test "$identity$key" = yesyes
test "$SSH_ASKPASS_REQUIRE" = force
test "$("$SSH_ASKPASS" "Enter passphrase for key 'my key': ")" = fixture-key
exec git upload-pack "$TEST_REPO"
"#;
    let run = |backend: &str| {
        let sandbox = Sandbox::new();
        let mut cmd = sandbox.command(&[]);
        let exe = sandbox.dir("ssh");
        fs::write(&exe, SSH)?;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700))?;
        let path = std::env::var_os("PATH").unwrap_or_default();
        cmd.env(
            "PATH",
            std::env::join_paths(
                std::iter::once(sandbox.root.path().to_owned()).chain(std::env::split_paths(&path)),
            )?,
        )
        .env_remove("GIT_SSH_COMMAND")
        .env_remove("GIT_SSH")
        .env_remove("SSH_ASKPASS_PROMPT")
        .env("TEST_REPO", sandbox.dir("repo"));
        let source = format!(
            "backend='{backend}'\nurl='git@example.invalid:repo'\nssh_key='my key'\npassphrase={{cmd=['printf','fixture-key']}}"
        );
        check_updates(&sandbox, cmd, &source)
    };
    run("git")?;
    #[cfg(feature = "gix")]
    run("libgit2")?;
    Ok(())
}

fn check_updates(sandbox: &Sandbox, mut cmd: Command, source: &str) -> anyhow::Result<()> {
    use tiny_http::{Header, Response, Server};

    let server = Server::http("127.0.0.1:0").map_err(anyhow::Error::from_boxed)?;
    let repo = sandbox.dir("repo");
    fs::create_dir_all(repo.join("resource"))?;
    let git = |args: &[&str]| -> anyhow::Result<()> {
        let output = Command::new("git")
            .current_dir(&repo)
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .output()?;
        anyhow::ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    };
    git(&["init", "-b", "main"])?;
    fs::create_dir(sandbox.dir("config"))?;
    cmd.args(["hot-update", "--batch"]);
    fs::write(
        sandbox.dir("config/cli.toml"),
        format!(
            "[hot_update]\napi_url='http://{}'\n[resource.source]\ntype='git'\n{source}",
            server.server_addr()
        ),
    )?;

    let etag = Header::from_bytes("ETag", "\"v1\"").map_err(|_| anyhow::anyhow!("invalid ETag"))?;
    let mut update = |version: &str| -> anyhow::Result<Vec<String>> {
        fs::write(repo.join("resource/data"), version)?;
        git(&["add", "."])?;
        git(&["commit", "-m", version])?;
        let mut requests = Vec::new();
        std::thread::scope(|scope| -> anyhow::Result<()> {
            scope.spawn(|| {
                let output = cmd.output();
                server.unblock();
                let output = output.unwrap();
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            });
            for request in server.incoming_requests() {
                let cached = request
                    .headers()
                    .iter()
                    .any(|h| h.field.equiv("If-None-Match") && h.value == etag.value);
                requests.push((request.url().to_owned(), cached));
                if cached {
                    request.respond(Response::empty(304))?;
                } else {
                    request.respond(Response::from_string("{}").with_header(etag.clone()))?;
                }
            }
            Ok(())
        })?;
        let snapshot = sandbox.run(&["dir", "hot-update"]);
        assert_eq!(
            fs::read_to_string(Path::new(snapshot.trim_end()).join("resource/data"))?,
            version
        );
        assert!(
            requests
                .iter()
                .all(|(_, cached)| *cached == (version == "v2"))
        );
        let mut paths: Vec<_> = requests.into_iter().map(|(path, _)| path).collect();
        paths.sort();
        Ok(paths)
    };
    let initial = update("v1")?;
    assert!(initial.iter().any(|p| p.ends_with("/StageActivityV2.json")));
    assert!(initial.iter().any(|p| p.ends_with("/tasks.json")));
    assert_eq!(update("v2")?, initial);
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
