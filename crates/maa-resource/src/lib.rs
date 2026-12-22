//! Publish MaaResource independently from MaaCore's base files and API patches.
//!
//! A [Manager] owns one source's history. Hold each [Snapshot] until the last consumer
//! finishes using its files. Reading a snapshot does not fetch or require credentials.
//!
//! ```no_run
//! use maa_resource::{Git, Manager, Source, UpdateMode};
//!
//! # fn example(data: &std::path::Path, cache: &std::path::Path) -> Result<(), maa_resource::Error> {
//! let manager = Manager::new(data, cache, Source::Git(Git::default()))?;
//! manager.update(UpdateMode::Force)?;
//! if let Some(snapshot) = manager.acquire()? {
//!     println!("{}", snapshot.resource_dir().display());
//! }
//! # Ok(())
//! # }
//! ```
//!
//! System Git works without features. Enable `gix` for built-in fetch. Both use system SSH.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, anyhow, ensure};
pub use error::Error;
use log::warn;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub use source::{
    Credential, CredentialError, DEFAULT_URL, Git, GitBackend, MirrorChyan, Source, Ssh,
};
pub use store::Snapshot;
use store::{Published, Staging, Store, Writer};

mod error;
mod git;
mod mirrorchyan;
mod source;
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

/// Whether an update may reuse a recent check or yield to another writer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UpdateMode {
    Automatic,
    Force,
}

/// Manages one source's published snapshots and disposable download cache.
pub struct Manager<'a> {
    source: Source<'a>,
    interval: Duration,
    store: Store,
    legacy: PathBuf,
    cache: PathBuf,
}

fn repository_url(raw: &str) -> anyhow::Result<gix::Url> {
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

fn git_id(remote: &Git) -> anyhow::Result<String> {
    let url = repository_url(&remote.url)?;
    let mut key = Sha256::new();
    key.update(url.to_bstring().as_slice());
    key.update([0]);
    key.update(remote.branch.as_deref().unwrap_or_default().as_bytes());
    Ok(base16ct::lower::encode_string(&key.finalize()))
}

impl<'a> Manager<'a> {
    /// Resolve storage under the application's data and cache roots, without fetching.
    pub fn new(data: &Path, cache: &Path, source: Source<'a>) -> Result<Self, Error> {
        let (key, legacy) = match &source {
            Source::Git(git) => (
                PathBuf::from("git").join(git_id(git).map_err(|e| Error::Source(e.into()))?),
                data.join("MaaResource"),
            ),
            Source::MirrorChyan(_) => (
                PathBuf::from("mirrorchyan"),
                data.join("MirrorChyan/MaaResource"),
            ),
        };
        Ok(Self {
            source,
            interval: Duration::ZERO,
            store: Store::new(data.join("resources").join(&key)),
            legacy,
            cache: cache.join("resources").join(key),
        })
    }

    /// Skip recent automatic checks when the published snapshot is usable. Defaults to zero.
    pub fn with_check_interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    /// Storage root for this source, even before its first installation.
    pub fn root(&self) -> &Path {
        self.store.root()
    }

    fn legacy(&self) -> anyhow::Result<Option<(PathBuf, Option<String>)>> {
        match &self.source {
            Source::MirrorChyan(_) => mirrorchyan::legacy(&self.legacy),
            Source::Git(git) => {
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
                    if repository_url(&git.url)?
                        != repository_url(std::str::from_utf8(url.to_bstring().as_slice())?)?
                    {
                        return Ok(None);
                    }
                    if let Some(branch) = git.branch.as_deref()
                        && !repo
                            .head_name()?
                            .is_some_and(|name| name.shorten() == branch)
                    {
                        return Ok(None);
                    }
                } else if git.url != DEFAULT_URL || git.branch.is_some() {
                    return Ok(None);
                }
                Ok(Some((resource, None)))
            }
        }
    }

    /// Pin the selected snapshot without checking for updates or resolving credentials.
    /// Returns None when neither a published snapshot nor compatible legacy resources exist.
    pub fn acquire(&self) -> Result<Option<Snapshot>, Error> {
        self.read_snapshot().map_err(|e| Error::Store(e.into()))
    }

    fn read_snapshot(&self) -> anyhow::Result<Option<Snapshot>> {
        if let Some(snapshot) = self.store.acquire()? {
            return Ok(Some(Snapshot::new(snapshot)?));
        }
        Ok(self.legacy()?.map(|(path, _)| Snapshot::legacy(path)))
    }

    fn full(&self) -> bool {
        match &self.source {
            Source::MirrorChyan(_) => true,
            Source::Git(git) => git.url == DEFAULT_URL,
        }
    }

    fn usable(&self) -> anyhow::Result<bool> {
        if let Some((current, snapshot)) = self.store.read()? {
            let version = store::validate_resource(
                Snapshot::new(snapshot)?.resource_dir(),
                &current.info.revision,
                self.full(),
            )?;
            ensure!(
                version == current.info.resource_version,
                "Resource snapshot version mismatch"
            );
            return Ok(true);
        }
        match self.legacy()? {
            Some((_, Some(_))) => Ok(true),
            Some((path, None)) if matches!(&self.source, Source::Git(_)) => {
                validate::git(&path, self.full())?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Fetch, validate and atomically publish resources. Failed updates preserve the previous
    /// publication. Only [Error::UpdateWithFallback] permits using a verified installation.
    pub fn update(&self, mode: UpdateMode) -> Result<(), Error> {
        let is_auto = mode == UpdateMode::Automatic;
        let Some(writer) = self.store.writer().map_err(|e| Error::Store(e.into()))? else {
            if is_auto && self.usable().map_err(|e| Error::Store(e.into()))? {
                return Ok(());
            }
            return Err(Error::Busy);
        };
        let current = self.store.current().map_err(|e| Error::Store(e.into()))?;
        let usable = self.usable().unwrap_or_else(|e| {
            warn!("Existing resource is unusable: {e:#}");
            false
        });
        let result = if is_auto && usable && self.store.fresh(self.interval) {
            Ok(())
        } else {
            match &self.source {
                Source::Git(config) => {
                    let backend = git::preflight(config).map_err(|e| Error::Source(e.into()))?;
                    self.update_git(&writer, config, backend, current, usable)
                }
                Source::MirrorChyan(mirror) => self.update_mirror(&writer, mirror, current, usable),
            }
        };
        if let Err(err) = writer.collect() {
            warn!("Resource cleanup failed: {err:#}");
        }
        result.map_err(|err| {
            if usable {
                Error::UpdateWithFallback(err.into())
            } else {
                Error::Update(err.into())
            }
        })
    }

    fn update_git(
        &self,
        writer: &Writer<'_>,
        config: &Git,
        backend: GitBackend,
        current: Option<Published>,
        usable: bool,
    ) -> anyhow::Result<()> {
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
            current.as_ref().map(|i| &i.info.revision),
        )?;
        let revision = fetched.revision();
        let previous = if usable
            && let Some(mut installed) = current
            && let (Revision::Git { tree: old, .. }, Revision::Git { tree, .. }) =
                (&installed.info.revision, &revision)
        {
            if old == tree {
                if installed.info.revision == revision && self.interval.is_zero() {
                    return Ok(());
                }
                installed.info.revision = revision;
                return Ok(writer.record(&installed)?);
            }
            self.store.acquire()?.map(Snapshot::new).transpose()?
        } else {
            None
        };
        let staging = Staging::new(writer)?;
        fetched.materialize(
            &staging.resource,
            previous.as_ref().map(Snapshot::resource_dir),
        )?;
        staging.publish(writer, revision, self.full())
    }

    fn update_mirror(
        &self,
        writer: &Writer<'_>,
        mirror: &MirrorChyan<'_>,
        current: Option<Published>,
        usable: bool,
    ) -> anyhow::Result<()> {
        let legacy = if current.is_none() && usable {
            self.legacy()?
        } else {
            None
        };
        let version = match (&current, &legacy) {
            (Some(installed), _) if usable => installed.info.resource_version.as_deref(),
            (_, Some((_, version))) => version.as_deref(),
            _ => None,
        };
        match mirrorchyan::fetch(mirror, version)? {
            Some(fetched) => {
                let revision = Revision::MirrorChyan {
                    version: fetched.version().to_owned(),
                };
                let staging = Staging::new(writer)?;
                fetched.materialize(&staging.resource)?;
                staging.publish(writer, revision, true)
            }
            None => {
                if let Some((path, Some(version))) = legacy {
                    let staging = Staging::new(writer)?;
                    mirrorchyan::copy_legacy(&path, &staging.resource)?;
                    return staging.publish(writer, Revision::MirrorChyan { version }, true);
                }
                let installed = current.context("Missing installed MirrorChyan snapshot")?;
                if !self.interval.is_zero() {
                    writer.record(&installed)?;
                }
                Ok(())
            }
        }
    }
}
