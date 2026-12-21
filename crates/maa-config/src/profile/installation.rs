use std::path::PathBuf;

use log::warn;

use super::{Error, error::Result};

/// The files a device needs, as found by the caller.
///
/// Paths should be absolute, because MaaCore may run in another directory. The library can also be
/// a bare name that is looked up by the system.
#[derive(Clone, Debug)]
pub struct Installation {
    /// The name of the profile, recorded to select the device by profile.
    pub profile: String,
    /// The MaaCore shared library.
    pub library: PathBuf,
    /// The directory where MaaCore writes its logs and caches.
    pub user_dir: PathBuf,
    /// Directories named `resource`, in loading order. Missing ones are skipped with a warning.
    pub resources: Vec<PathBuf>,
    /// The `resource` directory of the user, only loaded if the profile or the command line asks
    /// for it.
    pub user_resource: PathBuf,
    /// Files to lock for reading while the library and the resources are in use.
    pub locks: Vec<PathBuf>,
}

impl Installation {
    /// The directories to load, each of which contains a `resource` directory.
    ///
    /// Client resources are loaded after all base directories, including that of the user, and
    /// platform resources come last. Each base directory can provide both.
    pub(super) fn resource_parents(
        &self,
        user_resource: bool,
        client: Option<&str>,
        platform: Option<&str>,
    ) -> Result<Vec<PathBuf>> {
        let mut bases = Vec::new();
        let mut parents = Vec::new();
        for dir in self
            .resources
            .iter()
            .chain(user_resource.then_some(&self.user_resource))
        {
            match dir.parent() {
                Some(parent) if dir.is_dir() => {
                    bases.push(dir);
                    parents.push(parent.to_owned());
                }
                _ => warn!("Resource directory {} not found, ignoring", dir.display()),
            }
        }
        if bases.is_empty() {
            return Err(Error::NoResource);
        }

        let client = client.map(|name| ("global", name));
        let platform = platform.map(|name| ("platform_diff", name));
        for (kind, name) in client.into_iter().chain(platform) {
            let loaded = parents.len();
            parents.extend(
                bases
                    .iter()
                    .map(|base| base.join(kind).join(name))
                    .filter(|dir| dir.join("resource").is_dir()),
            );
            if parents.len() == loaded {
                warn!("Resource {kind}/{name} not found");
            }
        }
        Ok(parents)
    }
}
