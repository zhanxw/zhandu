//! UI-owned checkpoint scheduling; SQLite writes run on at most one background
//! thread. Cancellation joins the pending write before saving the latest preview.
use crate::{cache::Cache, model::Tree};
use std::{
    io,
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};
pub(crate) const INTERVAL: Duration = Duration::from_secs(60);
pub(crate) struct Checkpointer {
    pub cache: Arc<Mutex<Option<Cache>>>,
    worker: Option<JoinHandle<io::Result<()>>>,
    last_attempt: Instant,
    revision: u64,
    interval: Duration,
}
impl Default for Checkpointer {
    fn default() -> Self {
        Self {
            cache: Default::default(),
            worker: None,
            last_attempt: Instant::now(),
            revision: 0,
            interval: INTERVAL,
        }
    }
}
impl Checkpointer {
    pub fn enabled(&self) -> bool {
        self.cache.lock().unwrap().is_some()
    }
    pub fn tick(&mut self, tree: &Tree, revision: u64) -> Option<String> {
        self.tick_at(tree, revision, Instant::now())
    }
    fn tick_at(&mut self, tree: &Tree, revision: u64, now: Instant) -> Option<String> {
        let result = if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            self.join().map(|result| {
                if result.is_err() {
                    self.revision = 0;
                }
                message(result)
            })
        } else {
            None
        };
        if self.worker.is_none()
            && now.saturating_duration_since(self.last_attempt) >= self.interval
            && revision != self.revision
        {
            self.last_attempt = now;
            if let Some(cache) = self.cache.lock().unwrap().clone() {
                self.revision = revision;
                let tree = tree.clone();
                self.worker = Some(std::thread::spawn(move || cache.save_partial(tree)));
            }
        }
        result
    }
    fn join(&mut self) -> Option<io::Result<()>> {
        self.worker.take().map(|w| {
            w.join()
                .unwrap_or_else(|_| Err(io::Error::other("checkpoint worker stopped")))
        })
    }
    pub fn save_on_cancel(&mut self, tree: &Tree) -> Option<String> {
        // The latest preview must be written after any older periodic preview.
        let _ = self.join();
        self.cache
            .lock()
            .unwrap()
            .as_ref()
            .map(|cache| message(cache.save_partial(tree.clone())))
    }
}
fn message(result: io::Result<()>) -> String {
    match result {
        Ok(()) => "Partial checkpoint saved; previous complete snapshot retained".into(),
        Err(e) => format!("Partial checkpoint not saved: {e}"),
    }
}
impl Drop for Checkpointer {
    fn drop(&mut self) {
        let _ = self.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cache::CacheConfig,
        scan::{Progress, ScanOptions, scan},
    };
    #[test]
    fn saves_every_sixty_seconds_only_when_changed_and_cancel_saves_latest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("file"), b"data").unwrap();
        let options = ScanOptions {
            path: root.clone(),
            threads: 1,
            one_file_system: false,
            excludes: vec![],
        };
        let config = CacheConfig {
            enabled: true,
            journal: false,
            path: Some(dir.path().join("cache.sqlite")),
        };
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        let tree = scan(options.clone(), Arc::default()).unwrap();
        let mut writer = Checkpointer::default();
        *writer.cache.lock().unwrap() = Some(cache.clone());
        assert_eq!(writer.interval, Duration::from_secs(60));
        let start = writer.last_attempt;
        writer.tick_at(&tree, 1, start + Duration::from_secs(59));
        assert!(writer.worker.is_none());
        writer.tick_at(&tree, 1, start + Duration::from_secs(60));
        assert!(writer.worker.is_some());
        writer.interval = Duration::ZERO;
        writer.join().unwrap().unwrap();
        assert!(
            cache
                .load_snapshot(&Progress::default())
                .unwrap()
                .unwrap()
                .tree
                .nodes[0]
                .scan
                .uncertain()
        );
        writer.tick(&tree, 1);
        assert!(writer.worker.is_none());
        let (tx, rx) = std::sync::mpsc::channel();
        writer.worker = Some(std::thread::spawn(move || {
            rx.recv().unwrap();
            Ok(())
        }));
        writer.tick(&tree, 2);
        assert_eq!(writer.revision, 1);
        tx.send(()).unwrap();
        writer.join().unwrap().unwrap();
        std::fs::write(root.join("new"), b"new").unwrap();
        let latest = scan(options, Arc::default()).unwrap();
        let cancelled = Progress::default();
        cancelled.cancel();
        assert!(
            writer
                .save_on_cancel(&latest)
                .unwrap()
                .contains("checkpoint saved")
        );
        let loaded = cache.load_snapshot(&Progress::default()).unwrap().unwrap();
        assert_eq!(loaded.tree.nodes.len(), latest.nodes.len());
        assert!(loaded.journal.is_none());
    }
    #[test]
    fn disabled_cache_does_not_spawn_writers() {
        let dir = tempfile::tempdir().unwrap();
        let tree = scan(
            ScanOptions {
                path: dir.path().into(),
                threads: 1,
                one_file_system: false,
                excludes: vec![],
            },
            Arc::default(),
        )
        .unwrap();
        let mut writer = Checkpointer {
            interval: Duration::ZERO,
            cache: Default::default(),
            worker: None,
            last_attempt: Instant::now(),
            revision: 0,
        };
        writer.tick(&tree, 1);
        assert!(writer.worker.is_none());
        assert!(writer.save_on_cancel(&tree).is_none());
    }
}
