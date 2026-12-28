//! The installed files that a run uses.

use std::path::PathBuf;

use anyhow::Result;
use log::{debug, warn};

use crate::{
    context::AppContext,
    installer::{self, core_files::CoreFiles, resource::MaaResource},
};

/// The installed files, which stay on disk until this is dropped.
pub struct Files {
    pub core: CoreFiles,
    pub maa_resource: Option<MaaResource>,
    /// The `resource` directories, later ones override earlier ones.
    pub resources: Vec<PathBuf>,
}

impl Files {
    /// Finds the installed files.
    ///
    /// Update the resources first, because the update may create the directories.
    pub fn find(app: &AppContext, user_resource: bool) -> Result<Self> {
        let dirs = app.dirs();
        let core = CoreFiles::find(dirs)?;
        let maa_resource = installer::resource::installed(app)?;

        let mut resources = Vec::new();
        if let Some(resource_dir) = core.resource() {
            debug!("Found resource directory: {}", resource_dir.display());
            resources.push(resource_dir.to_owned());
        } else {
            warn!("Resource directory not found!")
        }
        if let Some(maa_resource) = &maa_resource {
            push_resource(&mut resources, maa_resource.root().join("resource"));
        }
        push_resource(&mut resources, dirs.hot_update_resource());
        if user_resource {
            push_resource(&mut resources, dirs.config().join("resource"));
        }

        Ok(Self {
            core,
            maa_resource,
            resources,
        })
    }
}

fn push_resource(resource_dirs: &mut Vec<PathBuf>, dir: impl Into<PathBuf>) -> &mut Vec<PathBuf> {
    let dir = dir.into();
    if dir.exists() {
        resource_dirs.push(dir);
    } else {
        warn!("Resource directory {} not found, ignoring", dir.display(),);
    }

    resource_dirs
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{env::temp_dir, fs};

    use maa_dirs::Ensure;

    use super::*;

    #[test]
    fn selected_source_loads_hot_update_overlay() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        for path in [
            "data/resource",
            "data/MaaResource/resource",
            "data/MirrorChyan/MaaResource/snapshot-a/resource",
            "cache/resource",
            "config/resource",
        ] {
            fs::create_dir_all(root.join(path))?;
        }
        fs::write(
            root.join("data/MirrorChyan/MaaResource/current.json"),
            r#""snapshot-a""#,
        )?;
        for (source, selected) in [
            (
                "type = 'mirrorchyan'\ncdk = false",
                "data/MirrorChyan/MaaResource/snapshot-a/resource",
            ),
            ("type = 'git'", "data/MaaResource/resource"),
        ] {
            fs::write(
                root.join("config/cli.toml"),
                format!("[resource.source]\n{source}"),
            )?;
            let files = Files::find(&AppContext::for_test_at(root), true)?;
            assert_eq!(files.resources, [
                root.join("data/resource"),
                root.join(selected),
                root.join("cache/resource"),
                root.join("config/resource"),
            ]);
        }
        Ok(())
    }

    #[test]
    fn test_push_resource() {
        let test_root = temp_dir().join("push_resource");

        let resource_dir = test_root.join("resource");
        let unexists_resource_dir = test_root.join("unexists_resource");

        resource_dir.ensure().unwrap();

        assert_eq!(
            push_resource(&mut Vec::new(), resource_dir.clone()),
            std::slice::from_ref(&resource_dir)
        );

        assert_eq!(
            push_resource(&mut Vec::new(), unexists_resource_dir.clone()),
            &Vec::<PathBuf>::new()
        );

        fs::remove_dir_all(test_root).unwrap();
    }
}
