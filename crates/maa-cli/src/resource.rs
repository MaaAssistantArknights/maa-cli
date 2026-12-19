//! Publish MaaResource independently from MaaCore's base files and API patches.
use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use log::warn;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub(crate) use store::Snapshot;
use store::{Store, Writer};

use crate::config::cli::{
    CLI_CONFIG,
    resource::{Config, GitBackend, GitConfig, MirrorChyanConfig, Remote, ResourceSource},
};

mod git;
mod mirrorchyan;
mod store;
mod validate;

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Revision {
    Git {
        commit: String,
        tree: String,
        branch: String,
    },
    MirrorChyan {
        version: String,
    },
}

pub(crate) fn update(is_auto: bool) -> Result<()> {
    let config = CLI_CONFIG.resource_config();
    if is_auto && !config.auto_update() {
        return Ok(());
    }
    Manager::new(config)?.update(is_auto)
}

pub(crate) fn acquire() -> Result<Option<Snapshot>> {
    Manager::new(CLI_CONFIG.resource_config())?.acquire()
}

pub(crate) fn directory() -> Result<PathBuf> {
    let manager = Manager::new(CLI_CONFIG.resource_config())?;
    match manager.acquire()? {
        Some(snapshot) => Ok(snapshot
            .resource_dir()
            .parent()
            .context("Invalid resource path")?
            .to_owned()),
        None => Ok(manager.store.root),
    }
}

struct Manager<'a> {
    config: &'a Config,
    store: Store,
    legacy: PathBuf,
    cache: PathBuf,
}

fn repository_url(raw: &str) -> Result<gix::Url> {
    let mut url = gix::url::parse(raw).map_err(|_| anyhow!("Invalid resource repository URL"))?;
    url.set_password(None);
    if matches!(url.scheme, gix::url::Scheme::Http | gix::url::Scheme::Https) {
        url.set_user(None);
    }
    if url.scheme == gix::url::Scheme::File {
        let path = gix::path::from_byte_slice(&url.path)?;
        url.path = gix::path::into_bstr(std::path::absolute(path)?)?.into_owned();
    }
    Ok(url)
}

fn git_id(remote: &Remote) -> Result<String> {
    let url = repository_url(remote.url())?;
    let mut key = Sha256::new();
    key.update(url.to_bstring().as_slice());
    key.update([0]);
    key.update(remote.branch().unwrap_or_default().as_bytes());
    Ok(base16ct::lower::encode_string(&key.finalize()))
}

impl<'a> Manager<'a> {
    fn new(config: &'a Config) -> Result<Self> {
        Self::at(config, maa_dirs::data(), maa_dirs::cache())
    }

    fn at(config: &'a Config, data: &Path, cache: &Path) -> Result<Self> {
        let (source, legacy) = match config.source() {
            ResourceSource::Git(git) => (
                PathBuf::from("git").join(git_id(&git.remote)?),
                data.join("MaaResource"),
            ),
            ResourceSource::MirrorChyan(_) => (
                PathBuf::from("mirrorchyan"),
                data.join("MirrorChyan/MaaResource"),
            ),
        };
        let root = data.join("resources").join(&source);
        Ok(Self {
            config,
            store: Store { root },
            legacy,
            cache: cache.join("resources").join(source),
        })
    }

    fn legacy(&self) -> Result<Option<(PathBuf, Option<String>)>> {
        match self.config.source() {
            ResourceSource::MirrorChyan(_) => mirrorchyan::legacy(&self.legacy),
            ResourceSource::Git(git) => {
                let resource = self.legacy.join("resource");
                if !resource.try_exists()? {
                    return Ok(None);
                }
                if self.legacy.join(".git").try_exists()? {
                    let repo = gix::open(&self.legacy)
                        .context("Cannot read legacy resource repository")?;
                    let origin = repo.find_remote("origin")?;
                    let url = origin
                        .url(gix::remote::Direction::Fetch)
                        .context("Missing legacy origin URL")?;
                    if repository_url(git.remote.url())?
                        != repository_url(std::str::from_utf8(url.to_bstring().as_slice())?)?
                    {
                        return Ok(None);
                    }
                    if let Some(branch) = git.remote.branch()
                        && !repo
                            .head_name()?
                            .is_some_and(|name| name.shorten() == branch)
                    {
                        return Ok(None);
                    }
                } else if git.remote.url() != Remote::default().url()
                    || git.remote.branch().is_some()
                {
                    return Ok(None);
                }
                Ok(Some((resource, None)))
            }
        }
    }

    fn acquire(&self) -> Result<Option<Snapshot>> {
        if let Some(snapshot) = self.store.acquire()? {
            return Ok(Some(snapshot));
        }
        Ok(self.legacy()?.map(|(path, _)| Snapshot::legacy(path)))
    }

    fn full(&self) -> bool {
        match self.config.source() {
            ResourceSource::MirrorChyan(_) => true,
            ResourceSource::Git(git) => git.remote.url() == Remote::default().url(),
        }
    }

    fn usable(&self) -> Result<bool> {
        if let Some((current, snapshot)) = self.store.read()? {
            let version =
                store::validate_resource(snapshot.resource_dir(), &current.revision, self.full())?;
            ensure!(
                version == current.resource_version,
                "Resource snapshot version mismatch"
            );
            return Ok(true);
        }
        match self.legacy()? {
            Some((_, Some(_))) => Ok(true),
            Some((path, None)) if matches!(self.config.source(), ResourceSource::Git(_)) => {
                validate::git(&path, self.full())?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn update(&self, is_auto: bool) -> Result<()> {
        let Some(writer) = self.store.writer()? else {
            if is_auto && self.usable()? {
                return Ok(());
            }
            bail!("Resource update already running");
        };
        let current = self.store.current()?;
        let usable = self.usable().unwrap_or_else(|e| {
            warn!("Existing resource is unusable: {e:#}");
            false
        });
        let result = if is_auto && usable && self.store.fresh(self.config.check_interval()) {
            Ok(())
        } else {
            match self.config.source() {
                ResourceSource::Git(config) => {
                    let backend = git::preflight(config)?;
                    self.update_git(&writer, config, backend, current, usable)
                }
                ResourceSource::MirrorChyan(config) => {
                    self.update_mirror(&writer, config, current, usable)
                }
            }
        };
        if let Err(err) = writer.collect() {
            warn!("Resource cleanup failed: {err:#}");
        }
        if let Err(err) = result {
            if !self.config.warn_on_update_failure() || !usable {
                return Err(err);
            }
            warn!("Resource update failed, using installed resources: {err:#}");
        }
        Ok(())
    }

    fn update_git(
        &self,
        writer: &Writer<'_>,
        config: &GitConfig,
        backend: GitBackend,
        current: Option<store::Installed>,
        usable: bool,
    ) -> Result<()> {
        // Two data directories may share one cache.
        fs::create_dir_all(&self.cache)?;
        let lock = fs::File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.cache.join("fetch.lock"))?;
        lock.try_lock().context("Cannot lock Git object cache")?;
        let fetched = git::fetch(
            config,
            backend,
            &self.cache.join("objects.git"),
            current.as_ref().map(|i| &i.revision),
        )?;
        let revision = fetched.revision();
        let previous = if usable
            && let Some(mut installed) = current
            && let (Revision::Git { tree: old, .. }, Revision::Git { tree, .. }) =
                (&installed.revision, &revision)
        {
            if old == tree {
                if installed.revision == revision && self.config.check_interval() == 0 {
                    return Ok(());
                }
                installed.revision = revision;
                return writer.record(&installed);
            }
            self.store.acquire()?
        } else {
            None
        };
        let staging = writer.stage()?;
        fetched.materialize(
            &staging.resource,
            previous.as_ref().map(Snapshot::resource_dir),
        )?;
        writer.publish(staging.validate(revision, self.full())?)
    }

    fn update_mirror(
        &self,
        writer: &Writer<'_>,
        config: &MirrorChyanConfig,
        current: Option<store::Installed>,
        usable: bool,
    ) -> Result<()> {
        let legacy = if current.is_none() && usable {
            self.legacy()?
        } else {
            None
        };
        let version = match (&current, &legacy) {
            (Some(installed), _) if usable => installed.resource_version.as_deref(),
            (_, Some((_, version))) => version.as_deref(),
            _ => None,
        };
        match mirrorchyan::fetch(config, version)? {
            Some(fetched) => {
                let revision = Revision::MirrorChyan {
                    version: fetched.version().to_owned(),
                };
                let staging = writer.stage()?;
                fetched.materialize(&staging.resource)?;
                writer.publish(staging.validate(revision, true)?)
            }
            None => {
                if let Some((path, Some(version))) = legacy {
                    let staging = writer.stage()?;
                    mirrorchyan::copy_legacy(&path, &staging.resource)?;
                    return writer
                        .publish(staging.validate(Revision::MirrorChyan { version }, true)?);
                }
                let installed = current.context("Missing installed MirrorChyan snapshot")?;
                if self.config.check_interval() > 0 {
                    writer.record(&installed)?;
                }
                Ok(())
            }
        }
    }
}
