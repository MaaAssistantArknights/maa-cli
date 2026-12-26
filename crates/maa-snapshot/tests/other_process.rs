//! A new process inherits all locks until it executes its program, so this must not run at the same
//! time as tests that expect versions to be unused.

use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    process::{Command, Stdio},
};

use maa_snapshot::Store;

fn publish(store: &Store<String>, name: &str) {
    let writer = store.lock().unwrap();
    let staging = writer.stage().unwrap();
    fs::write(staging.path().join("name"), name).unwrap();
    writer.publish(staging, name.to_owned()).unwrap();
}

fn count_versions(store: &Store<String>) -> usize {
    fs::read_dir(store.root().join("versions")).unwrap().count()
}

#[test]
fn versions_stay_on_disk_while_another_process_uses_them() {
    const ENV: &str = "MAA_TEST_SNAPSHOT_STORE";
    if let Some(root) = env::var_os(ENV) {
        let (_, snapshot) = Store::<String>::new(root).current().unwrap().unwrap();
        println!("ready");
        io::stdin().read_line(&mut String::new()).unwrap();
        let name = fs::read_to_string(snapshot.path().join("name")).unwrap();
        assert_eq!(name, "v1");
        return;
    }

    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    publish(&store, "v1");
    let mut reader = Command::new(env::current_exe().unwrap())
        .args([
            "versions_stay_on_disk_while_another_process_uses_them",
            "--exact",
            "--nocapture",
        ])
        .env(ENV, store.root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(reader.stdout.take().unwrap()).lines();
    assert!(lines.any(|line| line.unwrap().contains("ready")));

    publish(&store, "v2");
    assert_eq!(count_versions(&store), 2);
    reader.stdin.take().unwrap().write_all(b"\n").unwrap();
    assert!(reader.wait().unwrap().success());
    store.lock().unwrap().confirm().unwrap();
    assert_eq!(count_versions(&store), 1);
}
