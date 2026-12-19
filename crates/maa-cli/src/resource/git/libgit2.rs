use std::path::Path;

use git2::{AutotagOption, Error, FetchOptions, RemoteCallbacks, Repository};

use super::{Remote, refspec};

pub(super) fn fetch(
    cache: &Path,
    remote: &Remote,
    branch: Option<&str>,
    shallow: bool,
) -> Result<String, Error> {
    let repository = Repository::open_bare(cache)?;
    let mut origin = repository.remote_anonymous(remote.url())?;
    let mut options = FetchOptions::new();
    options
        .update_fetchhead(false)
        .download_tags(AutotagOption::None);
    // Local libgit2 transports cannot do shallow fetches.
    if shallow
        && !matches!(
            gix::url::parse(remote.url()).map(|url| url.scheme),
            Ok(gix::url::Scheme::File)
        )
    {
        options.depth(1);
    }
    if let Some(cert) = remote.certificate() {
        let mut callbacks = RemoteCallbacks::new();
        callbacks.credentials(|_, username, _| {
            cert.fetch(username.ok_or_else(|| Error::from_str("Missing SSH username"))?)
        });
        options.remote_callbacks(callbacks);
    }
    origin.fetch(&[refspec(branch)], Some(&mut options), None)?;
    let name = match branch {
        Some(name) => format!("refs/heads/{name}"),
        None => origin.default_branch()?.as_str()?.to_owned(),
    };
    let fetched = repository.refname_to_id(super::FETCHED)?;
    if !origin
        .list()?
        .iter()
        .any(|head| head.name() == name && head.oid() == fetched)
    {
        return Err(Error::from_str(
            "Remote branch does not match fetched revision",
        ));
    }
    name.strip_prefix("refs/heads/")
        .map(str::to_owned)
        .ok_or_else(|| Error::from_str("Missing default branch"))
}
