//! Translate CLI settings and update policy into MaaResource operations.
use std::{borrow::Cow, path::PathBuf, time::Duration};

use anyhow::{Context, Result};
use maa_resource::{
    Credential, CredentialError, Git, Manager, MirrorChyan, Snapshot, Source, Ssh, UpdateMode,
};

use crate::{
    App,
    config::cli::{
        resource::{Certificate, ResourceSource},
        secret::Secret,
    },
};

struct Cdk<'a> {
    secret: &'a Secret,
    batch: bool,
}

impl Credential for Cdk<'_> {
    fn resolve(&self, description: &'static str) -> Result<Option<Cow<'_, str>>, CredentialError> {
        self.secret
            .get_with_desc(description, self.batch)
            .map_err(|_| CredentialError)
    }
}

/// OpenSSH invokes this executable with a single prompt. Never answer host verification,
/// account passwords, or requests for another identity.
pub(crate) fn askpass(app: &App) -> Result<()> {
    use std::io::Write;

    let mut args = std::env::args_os().skip(1);
    let Some(prompt) = args.next() else {
        anyhow::bail!("Missing SSH prompt")
    };
    anyhow::ensure!(
        args.next().is_none()
            && std::env::var("SSH_ASKPASS_REQUIRE").as_deref() == Ok("force")
            && std::env::var_os("SSH_ASKPASS_PROMPT").is_none(),
        "Unexpected SSH prompt"
    );
    let config = app.config().map_err(|_| CredentialError)?;
    let ResourceSource::Git(git) = config.resource_config().source() else {
        anyhow::bail!("No Git resource configured");
    };
    let Some(Certificate::SshKey { path, passphrase }) = git.remote.certificate() else {
        anyhow::bail!("No SSH key configured");
    };
    let path = maa_dirs::expand_tilde(path);
    let path = path.to_str().context("Invalid SSH key path")?;
    anyhow::ensure!(
        prompt.to_str() == Some(&format!("Enter passphrase for key '{path}': ")),
        "Unexpected SSH prompt"
    );
    anyhow::ensure!(
        !matches!(passphrase, Secret::None | Secret::Prompt),
        "No automated passphrase configured"
    );
    let value = passphrase
        .get_with_desc("passphrase", true)
        .map_err(|_| CredentialError)?
        .context("Missing SSH passphrase")?;
    anyhow::ensure!(
        !value.contains(['\r', '\n', '\0']),
        "Invalid SSH passphrase"
    );
    writeln!(std::io::stdout().lock(), "{value}")?;
    Ok(())
}

impl App {
    fn resource_manager(&self) -> Result<Manager<'_>> {
        let config = self.config()?.resource_config();
        let source = match config.source() {
            ResourceSource::MirrorChyan(mirror) => Source::MirrorChyan(MirrorChyan {
                agent: self.http()?,
                client: "maa-cli",
                cdk: Box::new(Cdk {
                    secret: &mirror.cdk,
                    batch: self.batch,
                }),
            }),
            ResourceSource::Git(git) => {
                let remote = &git.remote;
                let ssh = match remote.certificate() {
                    None => None,
                    Some(Certificate::SshAgent) => Some(Ssh {
                        batch: self.batch,
                        ..Ssh::default()
                    }),
                    Some(Certificate::SshKey { path, passphrase }) => Some(Ssh {
                        identity: Some(maa_dirs::expand_tilde(path).into_owned()),
                        askpass: match passphrase {
                            Secret::None | Secret::Prompt => None,
                            _ => Some(dunce::simplified(&std::env::current_exe()?).to_owned()),
                        },
                        batch: self.batch,
                    }),
                };
                Source::Git(Git {
                    url: remote.url().to_owned(),
                    branch: remote.branch().map(str::to_owned),
                    backend: git.backend.into(),
                    ssh,
                })
            }
        };
        Ok(
            Manager::new(self.dirs().data(), self.dirs().cache(), source)?
                .with_check_interval(Duration::from_secs(config.check_interval())),
        )
    }

    pub(crate) fn update_resources(&self, mode: UpdateMode) -> Result<()> {
        let config = self.config()?.resource_config();
        if mode == UpdateMode::Automatic && !config.auto_update() {
            return Ok(());
        }
        let result = self.resource_manager()?.update(mode);
        handle_update(result, config.warn_on_update_failure())
    }

    /// The MaaResource used by this process. It stays on disk until the process ends, so update it
    /// first.
    pub(crate) fn resource_snapshot(&self) -> Result<Option<&Snapshot>> {
        let snapshot = self
            .resource_snapshot
            .get_or_try_init(|| anyhow::Ok(self.resource_manager()?.acquire()?))?;
        Ok(snapshot.as_ref())
    }

    /// What `maa dir hot-update` prints.
    pub(crate) fn resource_root(&self) -> Result<PathBuf> {
        let manager = self.resource_manager()?;
        match manager.acquire()? {
            Some(snapshot) => Ok(snapshot
                .resource_dir()
                .parent()
                .context("Invalid resource path")?
                .to_owned()),
            None => Ok(manager.root().to_owned()),
        }
    }
}

fn handle_update(result: Result<(), maa_resource::Error>, warn: bool) -> Result<()> {
    match result {
        Err(maa_resource::Error::UpdateWithFallback(err)) if warn => {
            log::warn!("Resource update failed, using installed resources: {err:#}");
            Ok(())
        }
        result => result.map_err(Into::into),
    }
}

#[cfg(test)]
mod tests {
    use maa_resource::Error;

    use super::handle_update;

    #[test]
    fn warning_mode_only_accepts_a_verified_fallback() {
        let failure = || Error::UpdateWithFallback("offline".into());
        assert!(handle_update(Err(failure()), true).is_ok());
        assert!(handle_update(Err(failure()), false).is_err());
        assert!(handle_update(Err(Error::Update("offline".into())), true).is_err());
        assert!(handle_update(Err(Error::Busy), true).is_err());
        assert!(handle_update(Err(Error::Source("bad branch".into())), true).is_err());
    }
}
