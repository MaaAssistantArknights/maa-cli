use std::io;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Why a valid profile cannot be used with the given options, files or devices.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "cannot use the address `{0}`: connection type `Waydroid` gets the address from the \
         running session"
    )]
    WaydroidAddress(String),
    #[error("no MaaCore resource directory found")]
    NoResource,
    #[error("failed to run `{adb_path} devices` to find a device")]
    RunAdb {
        adb_path: String,
        #[source]
        source: io::Error,
    },
    #[error("`{adb_path} devices` failed: {stderr}")]
    ListDevices { adb_path: String, stderr: String },
    #[error("no ADB device is online{}, connect one or set `connection.address`", list(.others))]
    NoDevice {
        /// The devices that cannot be used, with their state.
        others: Vec<String>,
    },
    #[error("several ADB devices are online{}, choose one with `connection.address`", list(.0))]
    SeveralDevices(Vec<String>),
}

fn list(devices: &[String]) -> String {
    if devices.is_empty() {
        String::new()
    } else {
        format!(" ({})", devices.join(", "))
    }
}
