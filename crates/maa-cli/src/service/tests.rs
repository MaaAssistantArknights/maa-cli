use super::*;

#[test]
fn definitions() -> Result<()> {
    let vars = [("PATH".into(), "a \"b\"\\c%u&<d>\n$HOME".into())];
    let unit = unit("/my %u/bin/maa", Some(0), &vars, true);
    assert!(unit.contains("ExecStart=\":/my %%u/bin/maa\" serve --idle-timeout 0\n"));
    assert!(unit.contains(r#"Environment="PATH=a \"b\"\\c%%u&<d>\n$HOME""#));
    assert!(unit.contains("KillMode=mixed\nTimeoutStopSec=120"));
    assert!(unit.contains("PartOf=graphical-session.target"));
    assert!(unit.contains("WantedBy=graphical-session.target"));

    assert!(plist("/bad\x01name/maa", None, &[], "/log").is_err());
    let agent = plist("/a&b/maa", Some(90), &vars, "/a b/log")?;
    assert!(agent.contains("<string>/a&amp;b/maa</string><string>serve</string>"));
    assert!(agent.contains("<string>--idle-timeout</string><string>90</string>"));
    assert!(agent.contains("<string>--log-file=/a b/log</string>"));
    assert!(agent.contains("&amp;&lt;d&gt;"));
    assert!(agent.contains("<key>RunAtLoad</key><true/>"));
    assert!(agent.contains("<key>ExitTimeOut</key><integer>120</integer>"));

    let task = task(r"C:\A & B\maa.exe", None, "S-1-5-21", r"C:\A & B\log");
    assert_eq!(task.matches("<UserId>S-1-5-21</UserId>").count(), 2);
    assert!(task.contains("<LogonType>InteractiveToken</LogonType>"));
    assert!(task.contains("<RunLevel>LeastPrivilege</RunLevel>"));
    assert_eq!(
        task.matches("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>")
            .count(),
        2
    );
    assert!(task.contains("<DisallowStartIfOnBatteries>false"));
    assert!(task.contains("<StopIfGoingOnBatteries>false"));
    assert!(task.contains(r"<Command>C:\A &amp; B\maa.exe</Command>"));
    assert!(task.contains(r#"<Arguments>serve "--log-file=C:\A &amp; B\log"</Arguments>"#));
    assert!(Service::current("android").is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn managers() -> Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};

    // Run in a child so the fake tools and HOME cannot affect other tests.
    if env::var_os("MAA_TEST_MANAGERS").is_some() {
        return exercise_managers();
    }
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    for tool in ["id", "whoami", "systemctl", "launchctl", "schtasks"] {
        let path = home.join(tool);
        fs::write(
            &path,
            r#"#!/bin/sh
case "$1" in
    -u) echo 501; exit ;;
    /user) echo '"host\user","S-1-5-21"'; exit ;;
    /Query) if test -f task; then echo '"\maa-S-1-5-21","N/A","Ready"'; fi; exit ;;
    /Create) /bin/cp "$5" task || exit 1; echo "/Create $3 $6" >> calls; exit ;;
    /Delete) /bin/rm task || exit 1 ;;
    print)
        if test -f stopping; then /bin/rm stopping loaded; exit 0; fi
        test -f loaded || exit 113
        exit 0 ;;
    bootstrap) test ! -f loaded || exit 1; > loaded ;;
    bootout) > stopping ;;
    --user)
        if test "$2" = is-active; then
            test ! -f offline || exit 1
            test -f graphical || exit 3
        fi ;;
    *) test "$1" = /End || test "$1" = /Run || exit 2 ;;
esac
echo "$*" >> calls
"#,
        )?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    let exe = env::current_exe()?;
    symlink(&exe, home.join("maa"))?;
    let child = Command::new(exe)
        .args(["--exact", "service::tests::managers", "--nocapture"])
        .env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("MAA_TEST_MANAGERS", "1")
        .env("MAA_DATA_DIR", "/a&b")
        .env("https_proxy", "http://proxy/%20")
        .env("UNRELATED", "omit")
        .current_dir(home)
        .output()?;
    assert!(child.status.success(), "{child:?}");
    let stdout = String::from_utf8(child.stdout)?;
    assert!(
        stdout.contains("Service installed: true\nDaemon running: false"),
        "{stdout}"
    );
    Ok(())
}

#[cfg(unix)]
fn exercise_managers() -> Result<()> {
    use ServiceCommand::*;

    let home = PathBuf::from(env::var_os("HOME").context("HOME")?);
    assert_eq!(env::var_os("PATH").as_deref(), Some(home.as_os_str()));
    assert_eq!(program()?, home.join("maa").to_utf8_string()?);
    let cx = AppContext::for_test_at(&home);
    let install = || {
        let args = ["maa", "service", "install", "--idle-timeout", "42"];
        let crate::Command::Service(command) = crate::command::parse_from(args).command else {
            panic!("Expected a service command");
        };
        command
    };
    let calls = || fs::read_to_string("calls");

    let mac = Service::current("macos")?;
    let path = home.join(format!("Library/LaunchAgents/{LABEL}.plist"));
    assert!(matches!(&mac, Service::Launchd(p) if *p == path));
    assert!(!mac.installed()?);
    mac.manage(&cx, install())?;
    let agent = fs::read_to_string(&path)?;
    assert!(agent.contains("<key>MAA_DATA_DIR</key><string>/a&amp;b</string>"));
    assert!(!agent.contains("UNRELATED"));
    #[cfg(all(feature = "cli_installer", target_os = "macos"))]
    check_hints(&cx, &path)?;
    #[cfg(target_os = "macos")]
    assert!(
        Command::new("/usr/bin/plutil")
            .arg("-lint")
            .arg(&path)
            .status()?
            .success()
    );
    mac.manage(&cx, Status)?;
    mac.manage(&cx, Install { idle_timeout: None })?;
    assert!(!fs::read_to_string(&path)?.contains("--idle-timeout"));
    mac.manage(&cx, Restart)?;
    mac.manage(&cx, Uninstall)?;
    assert!(!mac.installed()?);
    let path = path.display();
    assert_eq!(
        calls()?,
        format!("bootstrap gui/501 {path}\nbootout gui/501/{LABEL}\n").repeat(3)
    );

    fs::write("calls", "")?;
    let linux = Service::current("linux")?;
    let path = home.join("xdg/systemd/user/maa.service");
    fs::write("offline", "")?;
    assert!(linux.manage(&cx, install()).is_err());
    assert!(!path.exists());
    fs::remove_file("offline")?;
    linux.manage(&cx, install())?;
    let unit = fs::read_to_string(&path)?;
    #[cfg(all(feature = "cli_installer", target_os = "linux"))]
    check_hints(&cx, &path)?;
    assert!(unit.contains("WantedBy=default.target"));
    assert!(unit.contains("https_proxy=http://proxy/%%20"));
    fs::write("graphical", "")?;
    linux.manage(&cx, install())?;
    assert!(fs::read_to_string(path)?.contains("WantedBy=graphical-session.target"));
    linux.manage(&cx, Restart)?;
    linux.manage(&cx, Uninstall)?;
    assert!(!linux.installed()?);
    assert_eq!(
        calls()?,
        "--user reenable maa.service
--user restart maa.service
--user is-active graphical-session.target
--user reenable maa.service
--user restart maa.service
--user restart maa.service
--user stop maa.service
--user disable maa.service
--user daemon-reload
"
    );

    fs::write("calls", "")?;
    let windows = Service::current("windows")?;
    windows.manage(&cx, install())?;
    assert!(fs::read_to_string("task")?.contains("serve --idle-timeout 42"));
    windows.manage(&cx, install())?;
    windows.manage(&cx, Restart)?;
    windows.manage(&cx, Uninstall)?;
    assert!(!windows.installed()?);
    assert_eq!(
        calls()?,
        "/Create maa-S-1-5-21 /F
/Run /TN maa-S-1-5-21
/End /TN maa-S-1-5-21
/Create maa-S-1-5-21 /F
/Run /TN maa-S-1-5-21
/End /TN maa-S-1-5-21
/Run /TN maa-S-1-5-21
/End /TN maa-S-1-5-21
/Delete /TN maa-S-1-5-21 /F
"
    );
    fs::remove_file(home.join("maa"))?;
    fs::write(home.join("maa"), "another installation")?;
    assert_eq!(program()?, env::current_exe()?.to_utf8_string()?);
    Ok(())
}

#[cfg(all(
    feature = "cli_installer",
    any(target_os = "macos", target_os = "linux")
))]
fn check_hints(cx: &AppContext, path: &Path) -> Result<()> {
    use std::{
        io::{BufRead, BufReader},
        os::unix::net::UnixListener,
    };

    assert_eq!(restart_hint(cx), None);
    let state = cx.dirs().state();
    fs::create_dir_all(state)?;
    let listener = UnixListener::bind(state.join("daemon.sock"))?;
    let server = std::thread::spawn(move || -> Result<()> {
        for protocol in [maa_daemon::PROTOCOL, 0] {
            let (mut stream, _) = listener.accept()?;
            let mut request = String::new();
            BufReader::new(&stream).read_line(&mut request)?;
            let request: serde_json::Value = serde_json::from_str(&request)?;
            assert_eq!(request["method"], "hello");
            let response = serde_json::json!({
                "jsonrpc": "2.0", "id": request["id"],
                "result": {"protocol": protocol, "server": "maa-cli/0.0.0"}
            });
            writeln!(stream, "{response}")?;
        }
        Ok(())
    });
    assert!(restart_hint(cx).is_some_and(|s| s.contains("maa service restart")));
    fs::rename(path, "saved")?;
    assert!(restart_hint(cx).is_some_and(|s| s.contains("maa serve`")));
    fs::rename("saved", path)?;
    server
        .join()
        .map_err(|_| anyhow::anyhow!("mock daemon failed"))?
}
