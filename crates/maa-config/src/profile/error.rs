use std::io;

/// An error that prevents a valid profile from being used.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Waydroid has no fixed address, remove `{0}`")]
    WaydroidAddress(String),
    #[error("failed to run `{adb_path} devices` to find a device")]
    RunAdb {
        adb_path: String,
        #[source]
        source: io::Error,
    },
    #[error("`{adb_path} devices` failed: {stderr}")]
    ListDevices { adb_path: String, stderr: String },
    #[error("no ADB device is online{}, connect one or set `connection.address`", list(.0))]
    NoDevice(
        /// The devices that cannot be used, with their state.
        Vec<String>,
    ),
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
