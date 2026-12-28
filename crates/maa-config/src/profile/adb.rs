use std::{path::PathBuf, process::Command};

use log::info;

use super::Error;

pub(super) fn program(name: &str, setting: &'static str) -> Result<String, Error> {
    find_program(name).ok_or_else(|| Error::ProgramNotFound {
        name: name.to_owned(),
        setting,
    })
}

/// Returns the absolute path of a program, which is searched for in `PATH` if it is only a name.
fn find_program(program: &str) -> Option<String> {
    let mut path = PathBuf::from(program);
    if cfg!(windows) && path.extension().is_none() {
        path.set_extension("exe");
    }
    if path.components().count() == 1 {
        let dirs = std::env::var_os("PATH")?;
        path = std::env::split_paths(&dirs)
            .map(|dir| dir.join(&path))
            .find(|path| path.is_file())?;
    }
    std::path::absolute(path)
        .ok()?
        .into_os_string()
        .into_string()
        .ok()
}

/// Returns the address of the only online device.
pub(super) fn online_device(adb_path: &str) -> Result<String, Error> {
    let output = Command::new(adb_path)
        .arg("devices")
        .output()
        .map_err(|source| Error::RunAdb {
            adb_path: adb_path.to_owned(),
            source,
        })?;
    if !output.status.success() {
        return Err(Error::ListDevices {
            adb_path: adb_path.to_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }

    let address = select_device(&String::from_utf8_lossy(&output.stdout))?;
    info!("Detected online device: {address}");
    Ok(address)
}

fn select_device(output: &str) -> Result<String, Error> {
    // Only devices are listed with a tab. The header and the messages of the ADB server are not.
    let (online, others): (Vec<_>, Vec<_>) = output
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .partition(|(_, state)| *state == "device");

    match online[..] {
        [(address, _)] => Ok(address.to_owned()),
        [] => Err(Error::NoDevice(
            others
                .iter()
                .map(|(address, state)| format!("{address}: {state}"))
                .collect(),
        )),
        _ => Err(Error::SeveralDevices(
            online
                .iter()
                .map(|(address, _)| (*address).to_owned())
                .collect(),
        )),
    }
}

/// Returns the adb shipped with Androws, or the one in `PATH` if Androws is not installed.
pub(super) fn androws_adb_path() -> String {
    #[cfg(windows)]
    if let Some(path) = androws::installed_adb() {
        return path;
    }
    "adb".to_owned()
}

#[cfg(windows)]
mod androws {
    use std::path::Path;

    use log::warn;

    /// Androws runs as an elevated process, so its path cannot be found by inspecting processes.
    ///
    /// The registry contains:
    /// - `HKLM\SOFTWARE\Tencent\Androws`: `InstallPath`, e.g. `C:\Program Files\Androws`
    /// - `HKLM\SOFTWARE\Tencent\Androws\Androws`: `Version`, e.g. `1.2.3.4`
    pub(super) fn installed_adb() -> Option<String> {
        let hklm = winreg::HKLM;
        let install_path: String = hklm
            .open_subkey(r"SOFTWARE\Tencent\Androws")
            .ok()?
            .get_value("InstallPath")
            .ok()?;
        let version: String = hklm
            .open_subkey(r"SOFTWARE\Tencent\Androws\Androws")
            .ok()?
            .get_value("Version")
            .ok()?;
        find_adb(Path::new(&install_path), &version)
    }

    fn find_adb(install_path: &Path, version: &str) -> Option<String> {
        let adb_path = install_path
            .join("Application")
            .join(version)
            .join("adb.exe");
        if adb_path.exists() {
            adb_path.to_str().map(str::to_owned)
        } else {
            warn!("Androws adb not found at {}", adb_path.display());
            None
        }
    }

    #[cfg(test)]
    #[cfg_attr(coverage_nightly, coverage(off))]
    mod tests {
        use super::*;

        #[test]
        fn adb_of_the_installed_version() {
            let root = tempfile::tempdir().unwrap();
            let adb_path = root
                .path()
                .join("Application")
                .join("1.2.3.4")
                .join("adb.exe");
            std::fs::create_dir_all(adb_path.parent().unwrap()).unwrap();
            std::fs::write(&adb_path, b"").unwrap();

            assert_eq!(
                find_adb(root.path(), "1.2.3.4").as_deref(),
                adb_path.to_str()
            );
            assert_eq!(find_adb(root.path(), "0.0.0.0"), None);
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::path::Path;

    use super::*;

    fn select(devices: &str) -> Result<String, String> {
        select_device(&format!("List of devices attached\n{devices}\n"))
            .map_err(|error| error.to_string())
    }

    #[test]
    fn select_the_only_online_device() {
        assert_eq!(select("emulator-5554\tdevice").unwrap(), "emulator-5554");
        assert_eq!(
            select("127.0.0.1:5555\tdevice\r").unwrap(),
            "127.0.0.1:5555"
        );
        assert_eq!(
            select("emulator-5554\toffline\nXYZ\tunauthorized\n127.0.0.1:5555\tdevice").unwrap(),
            "127.0.0.1:5555"
        );
        // Names from mDNS can contain spaces.
        assert_eq!(
            select("adb-XYZ (2)._adb-tls-connect._tcp\tdevice").unwrap(),
            "adb-XYZ (2)._adb-tls-connect._tcp"
        );
    }

    #[test]
    fn ignore_messages_of_the_server() {
        let output = "* daemon not running; starting now at tcp:5037\n\
                      * daemon started successfully\n\
                      List of devices attached\n\
                      emulator-5554\tdevice\n\n";
        assert_eq!(select_device(output).unwrap(), "emulator-5554");
    }

    #[test]
    fn list_devices_if_none_or_several_are_online() {
        assert_eq!(
            select("").unwrap_err(),
            "no ADB device is online, connect one or set `device.address`"
        );
        assert_eq!(
            select("emulator-5554\toffline\nXYZ\tunauthorized").unwrap_err(),
            "no ADB device is online (emulator-5554: offline, XYZ: unauthorized), \
             connect one or set `device.address`"
        );
        assert_eq!(
            select("emulator-5554\tdevice\nXYZ\toffline\n127.0.0.1:5555\tdevice").unwrap_err(),
            "several ADB devices are online (emulator-5554, 127.0.0.1:5555), \
             choose one with `device.address`"
        );
    }

    #[test]
    fn report_a_broken_adb() {
        assert!(matches!(
            online_device("/missing/adb"),
            Err(Error::RunAdb { adb_path, .. }) if adb_path == "/missing/adb"
        ));
        #[cfg(unix)]
        assert!(matches!(
            online_device("false"),
            Err(Error::ListDevices { adb_path, .. }) if adb_path == "false"
        ));
    }

    #[test]
    fn programs_have_absolute_paths() {
        // Cargo is always there during a test.
        let cargo = find_program("cargo").unwrap();
        assert!(Path::new(&cargo).is_absolute());
        assert_eq!(find_program(&cargo).unwrap(), cargo);
        assert_eq!(find_program("no-such-program"), None);
        let relative = Path::new("tools").join("adb");
        let path = find_program(relative.to_str().unwrap()).unwrap();
        assert!(Path::new(&path).is_absolute());
    }
}
