use std::{borrow::Cow, path::PathBuf};

/// The official repository requires a complete resource tree. Custom repositories may supply
/// overlays.
pub const DEFAULT_URL: &str = "https://github.com/MaaAssistantArknights/MaaResource.git";

/// A credential source is only queried when a transport needs the secret.
pub trait Credential {
    /// Resolve a credential without including its value in diagnostics.
    fn resolve(&self, description: &'static str) -> Result<Option<Cow<'_, str>>, CredentialError>;
}

/// Credential providers may handle sensitive data. Their diagnostics stay with the caller.
#[derive(Debug, thiserror::Error)]
#[error("Could not resolve credential")]
pub struct CredentialError;

/// One resource history. Switching Git transports preserves the cache and published snapshots.
pub enum Source<'a> {
    Git(Git),
    MirrorChyan(MirrorChyan<'a>),
}

/// Inputs for MirrorChyan's full-package API. The CDK is resolved only when checking remotely.
/// Do not enable wire-level HTTP tracing for requests carrying credentials or signed URLs.
pub struct MirrorChyan<'a> {
    /// Only TLS and user-agent settings are inherited. Downloads always require HTTPS.
    pub agent: &'a ureq::Agent,
    /// Application identifier sent in the API's user_agent query parameter.
    pub client: &'a str,
    pub cdk: Box<dyn Credential + 'a>,
}

/// Git fetch transport. Local object operations always use gix.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum GitBackend {
    #[default]
    Auto,
    Git,
    /// Selecting this backend for an update requires the `gix` feature.
    Gix,
}

/// Authentication for system OpenSSH. With no identity file, use the SSH agent.
#[derive(Clone, Default)]
pub struct Ssh {
    /// Expanded path to the private key.
    pub identity: Option<PathBuf>,
    /// OpenSSH askpass executable for non-interactive key passphrases.
    pub askpass: Option<PathBuf>,
    /// Disable terminal prompts, including host key confirmation.
    pub batch: bool,
}

/// A repository and optional branch. Omitting the branch pins the first published default branch.
#[derive(Clone)]
pub struct Git {
    pub url: String,
    pub branch: Option<String>,
    pub backend: GitBackend,
    pub ssh: Option<Ssh>,
}

impl Default for Git {
    fn default() -> Self {
        Self {
            url: DEFAULT_URL.to_owned(),
            branch: None,
            backend: GitBackend::Auto,
            ssh: None,
        }
    }
}
