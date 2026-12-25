use serde::Deserialize;

/// The version of a config file, which has to be 2.
#[derive(Deserialize)]
#[serde(try_from = "u32")]
pub(crate) struct Version;

impl TryFrom<u32> for Version {
    type Error = String;

    fn try_from(version: u32) -> Result<Self, String> {
        match version {
            2 => Ok(Self),
            _ => Err(format!("unsupported version {version}, expected 2")),
        }
    }
}
