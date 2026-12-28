use std::hash::{DefaultHasher, Hash, Hasher};

use maa_run_types::CoreSpec;
use walkdir::{DirEntry, WalkDir};

/// Returns a value that changes whenever a file that MaaCore loads resources from does.
///
/// Files that cannot be read are ignored, because MaaCore reports them if it needs them.
pub(crate) async fn fingerprint(core: &CoreSpec) -> u64 {
    let dirs: Vec<_> = core
        .resources
        .iter()
        .map(|dir| dir.join("resource"))
        .collect();
    let scan = move || {
        let entries = dirs
            .iter()
            .flat_map(|dir| WalkDir::new(dir).follow_links(true));
        let hashes = entries.filter_map(|entry| hash(&entry.ok()?));
        // The order of the files does not matter.
        hashes.fold(0, u64::wrapping_add)
    };
    // This only fails if the runtime is being shut down.
    tokio::task::spawn_blocking(scan).await.unwrap_or_default()
}

fn hash(entry: &DirEntry) -> Option<u64> {
    let metadata = entry.metadata().ok()?;
    let mut hasher = DefaultHasher::new();
    entry.path().hash(&mut hasher);
    if entry.path_is_symlink() {
        // All files in the Nix store have the same time.
        entry.path().canonicalize().ok()?.hash(&mut hasher);
    }
    if metadata.is_file() {
        metadata.len().hash(&mut hasher);
        metadata.modified().ok()?.hash(&mut hasher);
    }
    Some(hasher.finish())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use super::*;

    #[tokio::test]
    async fn any_change_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let tasks = dir.path().join("resource/tasks");
        fs::create_dir_all(&tasks).unwrap();
        let core = CoreSpec {
            library: "".into(),
            ocr: None,
            resources: vec![dir.path().to_owned(), dir.path().join("missing")],
            locks: vec![],
        };
        let mut last = fingerprint(&core).await;
        assert_eq!(fingerprint(&core).await, last);

        let file = tasks.join("tasks.json");
        let changes: [&dyn Fn(); 5] = [
            &|| fs::write(&file, "{}").unwrap(),
            &|| fs::write(&file, "{ }").unwrap(),
            &|| {
                let file = fs::File::options().write(true).open(&file).unwrap();
                file.set_modified(std::time::UNIX_EPOCH).unwrap();
            },
            &|| fs::rename(&file, tasks.join("other.json")).unwrap(),
            &|| fs::remove_file(tasks.join("other.json")).unwrap(),
        ];
        for change in changes {
            change();
            let now = fingerprint(&core).await;
            assert_ne!(now, last);
            last = now;
        }
        // Nothing else is loaded.
        fs::write(dir.path().join("version"), "1").unwrap();
        assert_eq!(fingerprint(&core).await, last);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn another_target_of_a_link_is_noticed() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        for version in ["v1", "v2"] {
            let version = dir.path().join(version);
            fs::create_dir(&version).unwrap();
            fs::write(version.join("tasks.json"), "{}").unwrap();
            let file = fs::File::options()
                .write(true)
                .open(version.join("tasks.json"));
            let time = std::time::UNIX_EPOCH;
            file.unwrap().set_modified(time).unwrap();
        }
        let link = dir.path().join("resource");
        let core = CoreSpec {
            library: "".into(),
            ocr: None,
            resources: vec![dir.path().to_owned()],
            locks: vec![],
        };
        symlink(dir.path().join("v1"), &link).unwrap();
        let before = fingerprint(&core).await;
        fs::remove_file(&link).unwrap();
        symlink(dir.path().join("v2"), &link).unwrap();
        assert_ne!(fingerprint(&core).await, before);
    }
}
