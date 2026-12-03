//! Background scan lifecycle, shared by startup and manual refresh.
use crate::{
    cache::{Cache, CacheConfig, Snapshot},
    deletion::Mark,
    journal,
    model::Tree,
    scan::{LiveEvent, Progress, ScanOptions, scan_live, scan_reusing},
};
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, Receiver},
    },
};

type Startup = (Option<(Tree, i64)>, Option<String>);
pub(crate) type Completed = (io::Result<Tree>, Option<String>, Vec<PathBuf>);
pub(crate) struct ScanSession {
    pub startup: Receiver<Startup>,
    pub checkpoints: crate::checkpoint::Checkpointer,
    pub events: Receiver<LiveEvent>,
    pub completed: Receiver<Completed>,
}
impl ScanSession {
    pub fn start(
        options: ScanOptions,
        progress: Arc<Progress>,
        config: CacheConfig,
        load_cache: bool,
        marks: Vec<Mark>,
    ) -> Self {
        let journal = config.journal;
        Self::start_inner(options, progress, config, load_cache, marks, journal)
    }
    fn start_inner(
        options: ScanOptions,
        progress: Arc<Progress>,
        config: CacheConfig,
        load_cache: bool,
        marks: Vec<Mark>,
        use_journal: bool,
    ) -> Self {
        let checkpoints = crate::checkpoint::Checkpointer::default();
        let checkpoint_cache = checkpoints.cache.clone();
        let (startup_tx, startup) = mpsc::channel();
        let (live_tx, events) = mpsc::sync_channel(32);
        let (done_tx, completed) = mpsc::channel();
        std::thread::spawn(move || {
            let (cache, mut warning) = match Cache::new(&options, &config) {
                Ok(cache) => (cache, None),
                Err(error) => (None, Some(format!("Cache unavailable: {error}"))),
            };
            *checkpoint_cache.lock().unwrap() = cache.clone();
            let token = if use_journal {
                cache
                    .as_ref()
                    .and_then(|_| journal::begin(&options.path).ok())
            } else {
                None
            };
            let cached = if load_cache || token.is_some() {
                match cache
                    .as_ref()
                    .map(|c| c.load_snapshot(&progress))
                    .transpose()
                {
                    Ok(cached) => cached.flatten(),
                    Err(error) => {
                        warning = Some(format!("Cache ignored: {error}"));
                        None
                    }
                }
            } else {
                None
            };
            let eligible = token.is_some() && cached.as_ref().is_some_and(|s| s.journal.is_some());
            // Retain a second tree only when reuse is possible. Full scans keep
            // the existing bounded-delta preview behavior and memory footprint.
            let (preview, cached) = if load_cache {
                if eligible {
                    (cached.as_ref().map(|s| (s.tree.clone(), s.age)), cached)
                } else {
                    (cached.map(|s| (s.tree, s.age)), None)
                }
            } else {
                (None, cached)
            };
            if startup_tx.send((preview, warning.clone())).is_err() {
                return;
            }
            let (result, message) = refresh(
                options,
                progress.clone(),
                live_tx,
                cache.as_ref(),
                cached,
                token,
                warning,
                false,
            );
            // Never silently re-arm a changed file with its new identity/content.
            let valid = if let Ok(tree) = &result {
                marks
                    .into_iter()
                    .filter(|m| {
                        m.path.starts_with(&tree.root)
                            && !progress.is_cancelled()
                            && m.revalidate().is_ok()
                    })
                    .map(|m| m.path)
                    .collect()
            } else {
                vec![]
            };
            let _ = done_tx.send((result, message, valid));
        });
        Self {
            checkpoints,
            startup,
            events,
            completed,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn refresh(
    options: ScanOptions,
    progress: Arc<Progress>,
    live: mpsc::SyncSender<LiveEvent>,
    cache: Option<&Cache>,
    cached: Option<Snapshot>,
    token: Option<journal::Token>,
    warning: Option<String>,
    strict: bool,
) -> (io::Result<Tree>, Option<String>) {
    progress.reused.store(0, Ordering::Relaxed);
    progress.hard_links.store(false, Ordering::Relaxed);
    let started = std::time::Instant::now();
    let mut fallback = None;
    let mut incremental = None;
    if let (Some(snapshot), Some(token), Some(cache)) = (&cached, &token, cache)
        && let Some(old) = &snapshot.journal
    {
        progress.phase.store(3, Ordering::Relaxed);
        match journal::prepare(&snapshot.tree, old, token, &progress) {
            Ok(reuse) if reuse.unchanged() => {
                match journal::checkpoint(token.clone(), &snapshot.tree, &progress) {
                    Ok(checkpoint) => {
                        let message = match cache.advance(snapshot, &checkpoint, &progress) {
                            Ok(()) => format!(
                                "Journal refresh: {} entries reused; no changes",
                                snapshot.tree.nodes.len()
                            ),
                            Err(e) if strict => return (Err(e), None),
                            Err(e) => format!("Journal refresh; cache not updated: {e}"),
                        };
                        drop(reuse);
                        let mut tree = cached.unwrap().tree;
                        progress
                            .reused
                            .store(tree.nodes.len() as u64, Ordering::Relaxed);
                        progress.phase.store(2, Ordering::Relaxed);
                        tree.elapsed_seconds = started.elapsed().as_secs_f64();
                        return (Ok(tree), Some(message));
                    }
                    Err(e) => fallback = Some(e.to_string()),
                }
            }
            Ok(reuse) => {
                let result = scan_reusing(options.clone(), progress.clone(), &live, &reuse);
                if progress.hard_links.load(Ordering::Relaxed) {
                    fallback = Some("hard-link accounting changed".into());
                } else if let Ok(tree) = &result {
                    match journal::checkpoint(token.clone(), tree, &progress) {
                        Ok(checkpoint) => incremental = Some((result, Some(checkpoint))),
                        Err(e) => fallback = Some(e.to_string()),
                    }
                } else {
                    incremental = Some((result, None));
                }
            }
            Err(e) => fallback = Some(e.to_string()),
        }
    }
    drop(cached);
    let reused = incremental.is_some();
    let (result, checkpoint) = if let Some(result) = incremental {
        result
    } else {
        progress.reused.store(0, Ordering::Relaxed);
        let result = scan_live(options, progress.clone(), live);
        let checkpoint = token.and_then(|token| {
            result
                .as_ref()
                .ok()
                .and_then(|tree| journal::checkpoint(token, tree, &progress).ok())
        });
        (result, checkpoint)
    };
    let message = if let (Some(cache), Ok(tree)) = (cache, &result) {
        Some(
            match cache.save_snapshot(tree, &progress, checkpoint.as_ref()) {
                Ok(()) if reused => format!(
                    "Journal refresh: {} cached files reused; {} scanned entries",
                    progress.reused.load(Ordering::Relaxed),
                    progress.entries.load(Ordering::Relaxed)
                ),
                Ok(()) if tree.error_count > 0 => {
                    "Partial cache saved; previous complete snapshot retained".into()
                }
                Ok(()) => fallback
                    .map(|reason| format!("Full scan: {reason}; cache saved"))
                    .unwrap_or_else(|| "Cache saved".into()),
                Err(e) if strict => return (Err(e), None),
                Err(e) => format!("Cache not saved: {e}"),
            },
        )
    } else {
        warning
    };
    (result, message)
}

/// One-shot, noninteractive cache refresh. A kernel lock prevents duplicate
/// headless scans for this cache/root/options and releases even after a crash.
pub fn scan_only(
    options: ScanOptions,
    progress: Arc<Progress>,
    config: CacheConfig,
) -> io::Result<i32> {
    use std::{
        hash::{Hash, Hasher},
        time::{Duration, Instant},
    };
    let cache =
        Cache::new(&options, &config)?.ok_or_else(|| io::Error::other("Caching is required"))?;
    let database = config
        .path
        .clone()
        .or_else(crate::cache::default_path)
        .ok_or_else(|| io::Error::other("No cache path"))?;
    if let Some(parent) = database.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    std::fs::canonicalize(&options.path)?.hash(&mut hash);
    options.one_file_system.hash(&mut hash);
    let mut excludes = options.excludes.clone();
    excludes.sort();
    excludes.dedup();
    excludes.hash(&mut hash);
    let lock_path = database.with_extension(format!("scan-{:016x}.lock", hash.finish()));
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)?;
    lock.try_lock().map_err(|e| {
        io::Error::other(format!(
            "Another scan may already be running for this root: {e}"
        ))
    })?;
    let (done_tx, done_rx) = mpsc::channel();
    let (live_tx, live_rx) = mpsc::sync_channel(32);
    std::thread::spawn(move || for _ in live_rx {});
    let worker_progress = progress.clone();
    std::thread::spawn(move || {
        let _lock = lock;
        let result = (|| {
            let token = if config.journal {
                journal::begin(&options.path).ok()
            } else {
                None
            };
            let cached = if token.is_some() {
                cache.load_snapshot(&worker_progress)?
            } else {
                None
            };
            let (result, message) = refresh(
                options,
                worker_progress,
                live_tx,
                Some(&cache),
                cached,
                token,
                None,
                true,
            );
            let tree = result?;
            Ok::<_, io::Error>((tree.error_count, tree.nodes.len(), message))
        })();
        let _ = done_tx.send(result);
    });
    let mut last = Instant::now();
    eprintln!("Refreshing saved scan…");
    loop {
        if progress.is_cancelled() {
            return Ok(130);
        }
        match done_rx.recv_timeout(Duration::from_millis(100)) {
            Ok(result) => {
                let (errors, entries, message) = result?;
                eprintln!(
                    "{} entries; {} errors. {}",
                    entries,
                    errors,
                    message.unwrap_or_default()
                );
                return Ok(if errors == 0 { 0 } else { 2 });
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("Scan worker stopped"));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if last.elapsed() >= Duration::from_secs(1) {
            eprintln!(
                "{} entries scanned",
                progress.entries.load(Ordering::Relaxed)
            );
            last = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{deletion::Mark, scan::scan};
    #[test]
    fn refresh_revalidates_marks_and_reports_failure_without_losing_the_ui() {
        let dir = tempfile::tempdir().unwrap();
        let unchanged = dir.path().join("keep");
        let changed = dir.path().join("change");
        std::fs::write(&unchanged, b"same").unwrap();
        std::fs::write(&changed, b"old").unwrap();
        let options = ScanOptions {
            path: dir.path().into(),
            threads: 2,
            one_file_system: false,
            excludes: vec![],
        };
        let tree = scan(options.clone(), Arc::default()).unwrap();
        let marks: Vec<_> = tree
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.is_dir)
            .map(|(id, _)| Mark::new(&tree, id).unwrap())
            .collect();
        std::fs::write(&changed, b"different content").unwrap();
        let config = CacheConfig {
            enabled: false,
            journal: true,
            path: None,
        };
        let session = ScanSession::start(
            options.clone(),
            Arc::default(),
            config.clone(),
            false,
            marks,
        );
        for _ in &session.events {}
        let (result, _, valid) = session.completed.recv().unwrap();
        assert!(result.is_ok());
        assert_eq!(valid, vec![unchanged.canonicalize().unwrap()]);
        let session = ScanSession::start(
            ScanOptions {
                path: dir.path().join("missing"),
                ..options
            },
            Arc::default(),
            config,
            false,
            vec![],
        );
        let (result, _, valid) = session.completed.recv().unwrap();
        assert!(result.is_err());
        assert!(valid.is_empty());
    }
}

#[cfg(all(test, target_os = "macos"))]
mod journal_tests {
    use super::*;
    use crate::scan::{LiveState, scan};
    use std::{fs, time::Instant};
    fn run(options: &ScanOptions, config: &CacheConfig) -> (Tree, String, u64) {
        run_mode(options, config, true)
    }
    fn run_mode(
        options: &ScanOptions,
        config: &CacheConfig,
        use_journal: bool,
    ) -> (Tree, String, u64) {
        let p = Arc::new(Progress::default());
        let session = ScanSession::start_inner(
            options.clone(),
            p.clone(),
            config.clone(),
            true,
            vec![],
            use_journal,
        );
        let (cached, _) = session.startup.recv().unwrap();
        let mut preview = cached.map(|(tree, _)| {
            let state = LiveState::from_cached(&tree);
            (tree, state)
        });
        for event in session.events {
            if let Some((tree, state)) = &mut preview {
                state.apply(tree, event);
            } else if let LiveEvent::Root(root, metadata) = event {
                preview = Some(LiveState::start(root, metadata));
            }
        }
        let (tree, message, _) = session.completed.recv().unwrap();
        (
            tree.unwrap(),
            message.unwrap_or_default(),
            p.reused.load(Ordering::Relaxed),
        )
    }
    fn same(a: &Tree, b: &Tree) {
        assert_eq!(a.error_count, b.error_count);
        assert_eq!(a.nodes.len(), b.nodes.len());
        for (i, (a, b)) in a.nodes.iter().zip(&b.nodes).enumerate() {
            assert_eq!(
                (
                    &a.name,
                    a.identity,
                    a.parent,
                    a.uid,
                    a.gid,
                    a.own,
                    a.total,
                    &a.owners,
                    a.shared_link
                ),
                (
                    &b.name,
                    b.identity,
                    b.parent,
                    b.uid,
                    b.gid,
                    b.own,
                    b.total,
                    &b.owners,
                    b.shared_link
                ),
                "node {i}"
            );
        }
    }
    #[test]
    #[ignore = "requires native FSEvents; run serially outside sandbox"]
    fn journal_refresh_native_correctness() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("a/nested")).unwrap();
        fs::create_dir(root.join("b")).unwrap();
        fs::write(root.join("a/data"), b"initial").unwrap();
        fs::write(root.join("b/data"), b"stable").unwrap();
        let options = ScanOptions {
            path: root.clone(),
            threads: 2,
            one_file_system: false,
            excludes: vec![],
        };
        let config = CacheConfig {
            enabled: true,
            journal: true,
            path: Some(dir.path().join("cache.sqlite")),
        };
        run(&options, &config);
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        assert!(
            cache
                .load_snapshot(&Progress::default())
                .unwrap()
                .unwrap()
                .journal
                .is_some()
        );
        for i in 0..20 {
            match i % 5 {
                0 => fs::write(root.join("a/data"), vec![0; i * 4096 + 1]).unwrap(),
                1 => fs::rename(root.join("a/data"), root.join("a/nested/moved")).unwrap(),
                2 => fs::rename(root.join("a/nested/moved"), root.join("a/data")).unwrap(),
                3 => {
                    fs::hard_link(root.join("a/data"), dir.path().join("outside")).unwrap();
                    fs::write(dir.path().join("outside"), vec![1; i * 1024]).unwrap();
                }
                _ => fs::remove_file(dir.path().join("outside")).unwrap(),
            }
            let (actual, message, reused) = run(&options, &config);
            eprintln!("case {i}: {message}; reused={reused}");
            same(&actual, &scan(options.clone(), Arc::default()).unwrap());
        }
    }
    #[test]
    #[ignore = "native journal benchmark; ZHANDU_BENCH_PATH required"]
    fn journal_refresh_benchmark() {
        let root = PathBuf::from(std::env::var_os("ZHANDU_BENCH_PATH").expect("fixture path"));
        let dir = tempfile::tempdir().unwrap();
        let options = ScanOptions {
            path: root,
            threads: 8,
            one_file_system: false,
            excludes: vec![],
        };
        let config = CacheConfig {
            enabled: true,
            journal: true,
            path: Some(dir.path().join("cache.sqlite")),
        };
        // Previous runs deliberately created an outside hardlink. Replace that
        // one file before setup so the ordinary cases are not hardlink fallbacks.
        let changed = options.path.join("d000/f00000");
        fs::remove_file(&changed).unwrap();
        fs::write(&changed, vec![0; 4096]).unwrap();
        let full_config = CacheConfig {
            enabled: true,
            journal: true,
            path: Some(dir.path().join("full.sqlite")),
        };
        run_mode(&options, &full_config, false);
        run(&options, &config);
        for case in ["unchanged", "one_directory", "hardlink_fallback"] {
            for rep in 0..7 {
                if case == "one_directory" {
                    fs::write(
                        options.path.join("d000/f00000"),
                        vec![rep as u8; 4096 * (rep + 1)],
                    )
                    .unwrap();
                }
                let outside = dir.path().join("outside");
                if case == "hardlink_fallback" {
                    fs::hard_link(options.path.join("d000/f00000"), &outside).unwrap();
                }
                let expected = scan(options.clone(), Arc::default()).unwrap();
                let modes = if rep % 2 == 0 {
                    [true, false]
                } else {
                    [false, true]
                };
                for journal in modes {
                    let start = Instant::now();
                    let (actual, message, reused) = run_mode(
                        &options,
                        if journal { &config } else { &full_config },
                        journal,
                    );
                    let seconds = start.elapsed().as_secs_f64();
                    same(&actual, &expected);
                    println!(
                        "JOURNAL_BENCH {}",
                        serde_json::json!({"case":case,"mode":if journal {"journal"} else {"full"},"rep":rep,"seconds":seconds,"nodes":actual.nodes.len(),"reused":reused,"message":message})
                    );
                }
                if outside.exists() {
                    fs::remove_file(outside).unwrap();
                }
            }
        }
    }
}
