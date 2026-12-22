use std::{fs, io::Write, path::Path, process::Command};

use anyhow::{Context, Result, anyhow, bail, ensure};
use gix::{ObjectId, Repository, bstr::ByteSlice, objs::tree::EntryKind};
use maa_str_ext::ToUtf8String;

use crate::{Git, GitBackend, Revision};

#[cfg(feature = "gix")]
mod builtin;
mod command;

const FETCHED: &str = "refs/maa/resource";

fn validate_branch(branch: &str) -> Result<()> {
    ensure!(!branch.starts_with('-'), "Invalid resource branch");
    gix::validate::reference::branch_name(format!("refs/heads/{branch}").as_bytes().as_bstr())
        .context("Invalid resource branch")?;
    Ok(())
}

pub(super) fn preflight(config: &Git) -> Result<GitBackend> {
    if let Some(branch) = config.branch.as_deref() {
        validate_branch(branch)?;
    }
    let url = gix::url::parse(&config.url).map_err(|_| anyhow!("Invalid resource URL"))?;
    if url.scheme == gix::url::Scheme::Ssh && config.ssh.is_none() {
        bail!("A Certificate is required to clone a repository using SSH");
    }
    let backend = match config.backend {
        GitBackend::Git | GitBackend::Auto => {
            if Command::new("git")
                .arg("--version")
                .output()
                .is_ok_and(|out| out.status.success())
            {
                GitBackend::Git
            } else if matches!(config.backend, GitBackend::Git) {
                bail!("Failed to execute git, please check your `git` installation");
            } else {
                GitBackend::Gix
            }
        }
        GitBackend::Gix => GitBackend::Gix,
    };
    #[cfg(not(feature = "gix"))]
    ensure!(
        backend != GitBackend::Gix,
        "Built-in gix transport unavailable. Install Git and use backend = \"git\" or enable the gix feature"
    );
    ssh_command(config)?;
    Ok(backend)
}

fn ssh_command(config: &Git) -> Result<Option<String>> {
    let Some(ssh) = &config.ssh else {
        return Ok(None);
    };
    if gix::url::parse(&config.url)
        .map_err(|_| anyhow!("Invalid resource URL"))?
        .scheme
        != gix::url::Scheme::Ssh
    {
        return Ok(None);
    }
    fn quote(path: &Path) -> Result<String> {
        let path = path.to_utf8_string()?;
        Ok(format!("'{}'", path.replace('\'', "'\\''")))
    }
    let mut cmd = if let Some(helper) = &ssh.askpass {
        // Only public-key authentication may ask the helper for the key passphrase.
        let helper = quote(helper)?;
        format!(
            "SSH_ASKPASS={helper} SSH_ASKPASS_REQUIRE=force ssh -o PreferredAuthentications=publickey -o StrictHostKeyChecking=yes"
        )
    } else if ssh.batch {
        "ssh -o BatchMode=yes".to_owned()
    } else if ssh.identity.is_some() {
        "ssh".to_owned()
    } else {
        return Ok(None);
    };
    if let Some(key) = &ssh.identity {
        cmd.push_str(" -i ");
        cmd.push_str(&quote(key)?);
    }
    Ok(Some(cmd))
}

fn refspec(branch: Option<&str>) -> String {
    let source = branch.map_or_else(|| "HEAD".to_owned(), |name| format!("refs/heads/{name}"));
    format!("+{source}:{FETCHED}")
}

pub(super) struct Fetched {
    repository: Repository,
    commit: ObjectId,
    tree: ObjectId,
    branch: String,
}

pub(super) fn fetch(
    config: &Git,
    backend: GitBackend,
    cache: &Path,
    current: Option<&Revision>,
) -> Result<Fetched> {
    let (published, branch) = match current {
        Some(Revision::Git { commit, branch, .. }) => {
            ensure!(
                config.branch.as_deref().is_none_or(|name| name == branch),
                "Resource branch mismatch"
            );
            (
                Some(ObjectId::from_hex(commit.as_bytes())?),
                Some(branch.as_str()),
            )
        }
        Some(_) => bail!("Invalid Git resource metadata"),
        None => (None, config.branch.as_deref()),
    };
    if let Some(name) = branch {
        validate_branch(name)?;
    }
    let repository = if cache.join("HEAD").try_exists()? {
        gix::open(cache)?
    } else {
        fs::create_dir_all(cache)?;
        gix::init_bare(cache)?
    };
    ensure!(
        repository.is_bare(),
        "Resource cache is not a bare repository"
    );

    // A cold cache needs enough history to prove ancestry of the published revision.
    let shallow = published.is_none() && repository.try_find_reference(FETCHED)?.is_none();
    let branch = match backend {
        GitBackend::Auto => bail!("Git transport was not resolved"),
        GitBackend::Git => command::fetch(cache, config, branch, shallow)?,
        #[cfg(feature = "gix")]
        GitBackend::Gix => builtin::fetch(repository, config, branch, shallow)
            .map_err(|_| anyhow!("Failed to fetch resource repository with gix"))?,
        #[cfg(not(feature = "gix"))]
        GitBackend::Gix => bail!("Built-in gix transport unavailable"),
    };
    validate_branch(&branch)?;

    // External transports can replace the shallow file and pack files.
    let repository = gix::open(cache)?;
    let commit = repository
        .find_reference(FETCHED)?
        .try_id()
        .context("Missing resource commit")?
        .detach();
    if let Some(old) = published {
        ensure!(
            repository.has_object(old) && repository.is_ancestor(old, commit)?,
            "Cannot fast-forward from published resource commit {old} to {commit}"
        );
    }
    let resource = repository
        .find_commit(commit)?
        .tree()?
        .lookup_entry_by_path("resource")?
        .context("Resource repository has no resource directory")?;
    ensure!(
        resource.mode().is_tree(),
        "Expected resource to be a directory"
    );
    let tree = resource.object_id();
    Ok(Fetched {
        repository,
        commit,
        tree,
        branch,
    })
}

impl Fetched {
    pub(super) fn revision(&self) -> Revision {
        Revision::Git {
            commit: self.commit.to_string(),
            tree: self.tree.to_string(),
            branch: self.branch.clone(),
        }
    }

    pub(super) fn materialize(self, dest: &Path, previous: Option<&Path>) -> Result<()> {
        let mut pending = vec![(self.tree, dest.to_owned(), previous.map(Path::to_owned))];
        while let Some((id, dir, old_dir)) = pending.pop() {
            let old_dir = old_dir.filter(|dir| fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()));
            for entry in self.repository.find_tree(id)?.iter() {
                let entry = entry?;
                let name = super::validate::component(entry.filename())?;
                let path = dir.join(name);
                let old = old_dir.as_ref().map(|dir| dir.join(name));
                match entry.kind() {
                    EntryKind::Tree => {
                        fs::create_dir(&path)?;
                        pending.push((entry.object_id(), path, old));
                    }
                    EntryKind::Blob | EntryKind::BlobExecutable => {
                        let id = entry.object_id();
                        if let Some(old) = old
                            && try_reuse(&old, &path, id).unwrap_or(false)
                        {
                            ensure!(
                                fs::symlink_metadata(&path)?.is_file(),
                                "Invalid reused resource"
                            );
                            continue;
                        }
                        let blob = self.repository.find_blob(id)?;
                        fs::File::create_new(&path)?.write_all(&blob.data)?;
                    }
                    EntryKind::Link | EntryKind::Commit => {
                        bail!("Unsupported Git entry at {}", path.display())
                    }
                }
            }
        }
        Ok(())
    }
}

// Check the actual snapshot bytes without inflating an unchanged Git object.
fn try_reuse(src: &Path, dest: &Path, id: ObjectId) -> Result<bool> {
    let meta = fs::symlink_metadata(src)?;
    if !meta.is_file() || meta.permissions().readonly() {
        return Ok(false);
    }
    let mut file = fs::File::open(src)?;
    let actual = gix::objs::compute_stream_hash(
        id.kind(),
        gix::objs::Kind::Blob,
        &mut file,
        meta.len(),
        &mut gix::progress::Discard,
        &Default::default(),
    )?;
    if actual != id || file.metadata()?.len() != meta.len() {
        return Ok(false);
    }

    #[cfg(target_os = "macos")]
    {
        use rustix::fs::{CWD, CloneFlags, fclonefileat};
        fclonefileat(&file, CWD, dest, CloneFlags::empty())?;
    }
    #[cfg(not(target_os = "macos"))]
    fs::hard_link(src, dest)?;
    Ok(true)
}

#[cfg(test)]
mod tests;
