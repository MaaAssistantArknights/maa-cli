use maa_worker::{Connection, CoreSpec};

/// The device to control, and the MaaCore to control it with.
///
/// All values are final. Changing any of them requires opening the device again, unlike the
/// settings in a [`RunPlan`](crate::RunPlan).
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceSpec {
    /// The MaaCore library and resources to load.
    pub core: CoreSpec,
    /// The settings for connecting to the device.
    ///
    /// The address must be empty for [`Env::Waydroid`], which only has one while it is running. It
    /// must not be empty otherwise.
    pub connection: Connection,
    /// The environment to start and stop, or `None` if the user takes care of it.
    pub env: Option<Env>,
}

/// An environment that the game runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Env {
    /// A Waydroid session, which only exists on Linux.
    Waydroid,
    /// The game as an app of PlayCover.
    ///
    /// It can be started, but not stopped like an environment. Close the game instead.
    PlayCover,
}
