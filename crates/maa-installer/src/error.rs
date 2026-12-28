//! Error types for the MAA installer library.

use std::{error::Error as StdError, fmt};

/// Categorization of different error types that can occur during installation operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// I/O operations failed (file system errors, permission issues, etc.)
    Io,

    /// Failed to build or parse a verifier (invalid hash format, incorrect hash length, etc.)
    Verifier,

    /// Failed to verify the downloaded files (hash mismatch, etc.)
    Verify,

    /// Failed to extract or decompress archive files
    Extract,

    /// Network-related failures (connection issues, timeouts, HTTP errors)
    Network,

    /// Any other error not covered by the specific categories above
    Other,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io => f.write_str("I/O error"),
            Self::Verifier => f.write_str("Build verifier failed"),
            Self::Verify => f.write_str("Verification failed"),
            Self::Extract => f.write_str("Extraction error"),
            Self::Network => f.write_str("Network error"),
            Self::Other => f.write_str("Other error"),
        }
    }
}

/// The primary error type for the MAA installer library.
///
/// This error type provides:
/// - Categorization via [`ErrorKind`]
/// - Optional descriptive message for user-facing error details
/// - Source error chaining for debugging and root cause analysis
/// - Send + Sync bounds for thread safety
#[derive(Debug, thiserror::Error)]
pub struct Error {
    /// The category of error that occurred
    kind: ErrorKind,
    /// The underlying source error, if any
    #[source]
    source: Option<Box<dyn StdError + Send + Sync>>,
    /// Human-readable description of what went wrong
    description: Option<std::borrow::Cow<'static, str>>,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.kind)?;

        if let Some(description) = &self.description {
            write!(f, ": {}", description)?;
        }

        Ok(())
    }
}

impl Error {
    /// Creates a new error with the specified kind.
    pub const fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            source: None,
            description: None,
        }
    }

    /// Attaches a source error to this error.
    ///
    /// This is useful for preserving the original error while adding context.
    /// The source error will be available through the [`std::error::Error::source`] method.
    pub fn with_source(mut self, source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        self.source = Some(source.into());
        self
    }

    /// Attaches a description to this error.
    ///
    /// The description provides additional context about what went wrong
    /// and is displayed to users when the error is formatted.
    pub fn with_desc(mut self, desc: impl Into<std::borrow::Cow<'static, str>>) -> Self {
        self.description = Some(desc.into());
        self
    }

    /// Returns the kind of error that occurred.
    ///
    /// This allows callers to categorize and handle errors without
    /// needing to inspect the underlying source error.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Returns the human-readable description of this error, if any.
    ///
    /// The description provides additional context about what went wrong
    /// and is suitable for displaying to end users.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }
}

// Convenience From implementations for common error types

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::new(ErrorKind::Io).with_source(error)
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        let network = Self::new(ErrorKind::Network);
        match error.status() {
            // A custom HTTP reason phrase can echo the signed URL.
            Some(status) => network.with_source(format!("HTTP {status}")),
            None => network.with_source(error.without_url()),
        }
    }
}

/// A convenience trait for appending descriptions to errors in result chains.
///
/// This trait provides methods to add descriptive context to errors
/// while preserving the original error information.
pub trait WithDesc<T> {
    /// Appends a static string description to an error if the result is `Err`.
    ///
    /// # Examples
    fn with_desc(self, desc: &'static str) -> Result<T>;

    /// Lazily appends a description to an error if the result is `Err`.
    ///
    /// The description is computed only when needed (when the result is `Err`).
    fn then_with_desc(self, f: impl FnOnce() -> String) -> Result<T>;
}

impl<T, E: Into<Error>> WithDesc<T> for std::result::Result<T, E> {
    fn with_desc(self, desc: &'static str) -> Result<T> {
        self.map_err(|err| err.into().with_desc(desc))
    }

    fn then_with_desc(self, f: impl FnOnce() -> String) -> Result<T> {
        self.map_err(|err| err.into().with_desc(f()))
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn network_errors_do_not_echo_signed_urls() {
        let error: Error = reqwest::Client::new()
            .get("ftp://example.org/file?token=SECRET")
            .send()
            .await
            .unwrap_err()
            .into();
        assert_eq!(error.kind(), ErrorKind::Network);
        assert!(error.source().is_some());
        assert!(!format!("{error:?}").contains("SECRET"));
    }

    #[test]
    fn with_desc_attaches_context_only_to_errors() {
        let ok: Result<i32> = Ok(42);
        assert_eq!(ok.with_desc("unused").unwrap(), 42);

        let mut called = false;
        let ok: Result<i32> = Ok(7);
        assert_eq!(
            ok.then_with_desc(|| {
                called = true;
                "unused".to_string()
            })
            .unwrap(),
            7
        );
        assert!(!called);

        let error = Err::<i32, Error>(Error::new(ErrorKind::Verify))
            .with_desc("first")
            .then_with_desc(|| "Verify failed at line 42".to_string())
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Verify);
        assert_eq!(error.description(), Some("Verify failed at line 42"));

        let error = Err::<i32, Error>(Error::new(ErrorKind::Extract))
            .with_desc("First description")
            .map_err(|e| e.with_desc("Second description"))
            .unwrap_err();
        assert_eq!(error.description(), Some("Second description"));
    }

    #[test]
    fn io_errors_convert_to_io_kind_and_keep_source() {
        let error: Error =
            std::io::Error::new(std::io::ErrorKind::NotFound, "file not found").into();
        assert_eq!(error.kind(), ErrorKind::Io);
        assert!(error.source().is_some());

        let result = std::fs::read_to_string("/nonexistent/path/for/maa-test")
            .with_desc("Failed to read config file");
        let error = result.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Io);
        assert_eq!(error.description(), Some("Failed to read config file"));
        assert!(error.source().is_some());
    }
}
