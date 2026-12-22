use std::error::Error as StdError;

type Cause = Box<dyn StdError + Send + Sync>;

/// Failures are classified by what the caller can safely do next.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("Invalid resource source")]
    Source(#[source] Cause),
    #[error("Failed to access resource snapshots")]
    Store(#[source] Cause),
    #[error("Resource update already running")]
    Busy,
    /// A validated installation was available before the failed update.
    #[error("Resource update failed with a usable local snapshot")]
    UpdateWithFallback(#[source] Cause),
    #[error("Resource update failed")]
    Update(#[source] Cause),
}
