use std::{sync::mpsc, thread, time::Duration};

use super::*;

fn publish(store: &Store, name: &str) {
    let mut writer = store.create().unwrap();
    writer
        .write(Path::new("name"), name.as_bytes(), &[])
        .unwrap();
    writer.publish(name).unwrap();
}

#[test]
fn legacy_record_is_pinned_until_the_last_reader_leaves() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    let old = tmp.path().join("versions/random");
    let orphan = tmp.path().join("versions/unfinished");
    fs::create_dir_all(&orphan).unwrap();
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join(USAGE_LOCK), []).unwrap();
    fs::write(
        store.legacy_record(),
        r#"{"directory":"random","info":"1.0.0"}"#,
    )
    .unwrap();
    let reader = store.current().unwrap().unwrap();
    assert_eq!(reader.name(), "1.0.0");
    assert_eq!(reader.path(), old);
    assert_eq!(
        store.ensure_unused().unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    let mut writer = store.create().unwrap();
    assert_eq!(writer.current().unwrap().unwrap().name(), reader.name());
    assert_eq!(writer.clear().unwrap_err().kind(), ErrorKind::WouldBlock);
    drop(writer);
    store.gc().unwrap();
    assert!(store.legacy_record().exists());
    publish(&store, "2.0.0");
    assert!(!store.legacy_record().exists());
    assert!(!orphan.exists());
    assert!(old.exists());
    drop(reader);
    fs::write(store.legacy_record(), "stale").unwrap();
    assert_eq!(store.current().unwrap().unwrap().name(), "2.0.0");
    store.gc().unwrap();
    assert!(!store.legacy_record().exists());
    assert!(!tmp.path().join("versions").exists());
}

#[test]
fn invalid_current_never_falls_back_to_legacy() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    fs::write(store.legacy_record(), r#"{"directory":"../outside"}"#).unwrap();
    let error = store.current().err().unwrap();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    assert!(error.to_string().contains("current.json"), "{error}");
    let old = tmp.path().join("versions/random");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join(USAGE_LOCK), []).unwrap();
    fs::write(store.legacy_record(), r#"{"directory":"random"}"#).unwrap();
    fs::write(store.record(), "missing").unwrap();
    assert!(store.current().is_err());
    assert!(store.gc().is_err());
    assert!(old.exists());
    store.create().unwrap().clear().unwrap();
    assert!(store.current().unwrap().is_none());
    assert!(!old.exists());
}

#[test]
fn offline_repair_rechecks_readers_and_can_be_interrupted() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    publish(&store, "v1");
    store.ensure_unused().unwrap();
    let reader = store.current().unwrap().unwrap();
    let mut writer = store.create().unwrap();
    assert_eq!(writer.clear().unwrap_err().kind(), ErrorKind::WouldBlock);
    assert_eq!(writer.current().unwrap().unwrap().path(), reader.path());
    drop(reader);
    writer.clear().unwrap();
    assert!(writer.path().exists());
    assert!(!store.snapshots().join("v1").exists());
    drop(writer);
    assert!(store.current().unwrap().is_none());
    publish(&store, "v1");
}

#[test]
fn only_unreferenced_names_can_be_rebuilt() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    publish(&store, "v1");
    let reader = store.current().unwrap().unwrap();
    publish(&store, "v2");
    let error = store.create().unwrap().publish("v1").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::AlreadyExists);
    assert!(error.to_string().contains("v1"), "{error}");
    assert_eq!(fs::read(reader.path().join("name")).unwrap(), b"v1");
    assert_eq!(fs::read(store.record()).unwrap(), b"v2");
    drop(reader);
    store.create().unwrap().publish("v1").unwrap();
    assert!(
        !store
            .current()
            .unwrap()
            .unwrap()
            .path()
            .join("name")
            .exists()
    );
}

#[test]
fn gc_keeps_old_contents_until_the_last_reader_leaves() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    assert!(store.current().unwrap().is_none());
    publish(&store, "v1");
    let old = store.current().unwrap().unwrap();
    publish(&store, "v2");
    store.gc().unwrap();
    assert_eq!(fs::read(old.path().join("name")).unwrap(), b"v1");
    let old_path = old.path().to_owned();
    drop(old);
    store.gc().unwrap();
    assert_eq!(store.current().unwrap().unwrap().name(), "v2");
    assert!(!old_path.exists());
}

#[test]
fn publication_blocks_new_readers_and_writers_but_not_existing_readers() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    publish(&store, "v1");
    let old = store.current().unwrap().unwrap();
    let writer = store.create().unwrap();
    assert_eq!(writer.current().unwrap().unwrap().path(), old.path());
    assert_eq!(
        writer.ensure_unused().unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    let (tx, rx) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| {
            let new = store.current().unwrap().unwrap();
            tx.send(new.path().to_owned()).unwrap();
        });
        scope.spawn(|| {
            let _other = store.create().unwrap();
            tx.send(PathBuf::new()).unwrap();
        });
        assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
        assert_eq!(fs::read(old.path().join("name")).unwrap(), b"v1");
        writer.publish("v2").unwrap();
    });
    drop(tx);
    let paths: Vec<_> = rx.iter().collect();
    assert_eq!(paths.len(), 2);
    assert!(paths.contains(&store.snapshots().join("v2")));
}

#[test]
fn failed_and_abandoned_writes_do_not_replace_the_current_snapshot() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    publish(&store, "v1");
    let mut writer = store.create().unwrap();
    writer
        .write(Path::new("lib/a"), b"one".as_slice(), &[])
        .unwrap();
    assert_eq!(
        writer
            .write(Path::new("lib/a"), b"two".as_slice(), &[])
            .unwrap_err()
            .kind(),
        ErrorKind::AlreadyExists
    );
    assert!(writer.publish("v2").is_err());
    for name in ["v1", ".", "..", "../a", "a/b", "a\\b", ""] {
        assert!(store.create().unwrap().publish(name).is_err());
    }
    let orphan = store.create().unwrap().dir.keep();
    fs::create_dir(store.snapshots().join("empty")).unwrap();
    store.gc().unwrap();
    assert!(!orphan.exists());
    assert_eq!(store.snapshots().read_dir().unwrap().count(), 1);
    let snapshot = store.current().unwrap().unwrap();
    assert_eq!(fs::read(snapshot.path().join("name")).unwrap(), b"v1");
}

#[test]
fn broken_pointer_or_missing_lock_requires_repair() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    publish(&store, "v1");
    let lock = store.current().unwrap().unwrap().lock_path();
    fs::remove_file(&lock).unwrap();
    let error = store.current().err().unwrap();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(error.to_string().contains(USAGE_LOCK), "{error}");
    fs::write(store.record(), "missing").unwrap();
    let error = store.current().err().unwrap();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(error.to_string().contains("missing"), "{error}");
    assert!(store.gc().is_err());
    fs::write(store.record(), "../outside").unwrap();
    let error = store.current().err().unwrap();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    assert!(error.to_string().contains("current"), "{error}");
    assert!(error.to_string().contains("../outside"), "{error}");
    publish(&store, "v2");
    assert_eq!(
        store.current().unwrap().unwrap().path(),
        store.snapshots().join("v2")
    );
}

#[test]
fn duplicate_paths_fail_whether_reused_or_fresh() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    publish(&store, "base");
    let source = store.current().unwrap().unwrap();
    let path = Path::new("file");

    for (first, second) in [("base", "new"), ("new", "base"), ("base", "base")] {
        let mut writer = store.create().unwrap();
        writer.write(path, first.as_bytes(), &[&source]).unwrap();
        let error = writer
            .write(path, second.as_bytes(), &[&source])
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        assert!(writer.publish("v2").is_err());
    }
}

#[test]
fn identical_blobs_are_indexed_at_every_path_and_reused_across_stores() {
    struct Lazy(ObjectId);
    impl Blob for Lazy {
        fn id(&self) -> io::Result<ObjectId> {
            Ok(self.0)
        }

        fn write_to(self, _: &mut impl Write) -> io::Result<()> {
            panic!("unexpected blob load")
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let core = Store::new(tmp.path().join("core"));
    let resource = Store::new(tmp.path().join("resource"));
    let data = b"hello\n".as_slice();
    let id = data.id().unwrap();
    assert_eq!(id.to_string(), "ce013625030ba8dba906f756967f9e9ca394464a");
    let mut writer = core.create().unwrap();
    let mut bytes = Vec::new();
    for path in ["lib/a", "resource/b"] {
        writer.write(Path::new(path), data, &[]).unwrap();
        bytes.extend_from_slice(id.as_slice());
        bytes.extend_from_slice(path.as_bytes());
        bytes.push(0);
    }
    writer.publish("first").unwrap();
    let source = core.current().unwrap().unwrap();
    assert_eq!(fs::read(source.path().join(INDEX)).unwrap(), bytes);
    assert_eq!(source.index().unwrap().len(), 1);
    let mut writer = resource.create().unwrap();
    writer
        .write(Path::new("renamed"), Lazy(id), &[&source])
        .unwrap();
    writer.publish("git").unwrap();
    drop(source);
    publish(&core, "next");
    let snapshot = resource.current().unwrap().unwrap();
    assert_eq!(snapshot.index().unwrap()[&id], Path::new("renamed"));
    assert_eq!(fs::read(snapshot.path().join("renamed")).unwrap(), data);
}

#[test]
fn missing_and_malformed_indexes_disable_reuse() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    publish(&store, "v1");
    let index = store.current().unwrap().unwrap().path().join(INDEX);
    fs::remove_file(&index).unwrap();
    let snapshot = store.current().unwrap().unwrap();
    assert!(snapshot.index().is_none());
    for bad in [
        b"truncated".as_slice(),
        b"01234567890123456789../outside\0",
        b"01234567890123456789name",
    ] {
        fs::write(&index, bad).unwrap();
        assert!(store.current().unwrap().unwrap().index().is_none());
    }
    fs::write(index, []).unwrap();
    assert!(snapshot.index().is_none());
    assert!(
        store
            .current()
            .unwrap()
            .unwrap()
            .index()
            .unwrap()
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn symlinks_may_be_dangling_but_cannot_redirect_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    let mut writer = store.create().unwrap();
    let path = Path::new("lib/link");
    writer.symlink(path, Path::new("target")).unwrap();
    writer
        .write(Path::new("lib/target"), b"lib".as_slice(), &[])
        .unwrap();
    writer.publish("v1").unwrap();
    let first = store.current().unwrap().unwrap();
    assert_eq!(fs::read(first.path().join(path)).unwrap(), b"lib");
    assert_eq!(first.index().unwrap().len(), 1);
    let mut writer = store.create().unwrap();
    writer.symlink(path, Path::new("..")).unwrap();
    assert!(
        writer
            .write(Path::new("lib/link/escaped"), b"x".as_slice(), &[])
            .is_err()
    );
    assert!(!writer.path().join("escaped").exists());
    drop(writer);
    assert!(
        store
            .create()
            .unwrap()
            .symlink(path, Path::new("../../outside"))
            .is_err()
    );
}
