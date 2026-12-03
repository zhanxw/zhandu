use std::{fs, process::Command};
#[test]
fn headless_updates_cache_without_terminal_and_preserves_it_on_failure() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("one"), b"data").unwrap();
    let db = temp.path().join("cache.sqlite");
    let run = |path: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_zhandu"))
            .arg(path)
            .args(["--scan-only", "--no-journal", "--cache-db"])
            .arg(&db)
            .output()
            .unwrap()
    };
    let first = run(&root);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(first.stdout.is_empty());
    let read = || {
        let c = rusqlite::Connection::open(&db).unwrap();
        c.query_row("SELECT COUNT(*) FROM nodes", [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    assert_eq!(read(), 2);
    fs::write(root.join("two"), b"more").unwrap();
    assert!(run(&root).status.success());
    assert_eq!(read(), 3);
    assert!(!run(&root.join("missing")).status.success());
    assert_eq!(read(), 3);
    for flag in ["--json", "--no-cache"] {
        assert!(
            !Command::new(env!("CARGO_BIN_EXE_zhandu"))
                .args(["--scan-only", flag])
                .output()
                .unwrap()
                .status
                .success()
        );
    }
}

#[test]
fn duplicate_headless_scan_is_rejected_by_kernel_lock() {
    use std::hash::{Hash, Hasher};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let db = root.join("cache.sqlite");
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    root.hash(&mut hash);
    false.hash(&mut hash);
    Vec::<std::ffi::OsString>::new().hash(&mut hash);
    let lock =
        fs::File::create(db.with_extension(format!("scan-{:016x}.lock", hash.finish()))).unwrap();
    lock.lock().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_zhandu"))
        .arg(&root)
        .args(["--scan-only", "--cache-db"])
        .arg(&db)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("already be running"));
    assert!(!db.exists());
}
