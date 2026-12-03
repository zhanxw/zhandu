//! Journal hints are eligible only with a complete checkpoint and verified
//! directory/credential/volume identity. Unknown cases use the ordinary scanner.
use crate::{model::Tree, platform::EntryMetadata, scan::Progress};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

#[cfg(target_os = "macos")]
mod macos;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Token {
    version: u32,
    device: u64,
    root_identity: (u64, u64),
    boot: String,
    uuid: [u8; 16],
    credentials: Vec<u32>,
    mounts: Vec<(Vec<u8>, Vec<u8>, u32)>,
    relative_root: Vec<u8>,
    cursor: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Proof {
    identity: (u64, u64),
    uid: u32,
    gid: u32,
    mode: u32,
    modified: (i64, i64),
    changed: (i64, i64),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Checkpoint {
    pub token: Token,
    pub directories: Vec<(usize, Proof)>,
}

pub(crate) struct Reuse<'a> {
    tree: &'a Tree,
    directories: HashMap<PathBuf, usize>,
    dirty: HashSet<PathBuf>,
}
impl Reuse<'_> {
    pub(crate) fn entries(&self, path: &Path) -> Option<Vec<(OsString, EntryMetadata)>> {
        if path.ancestors().any(|p| self.dirty.contains(p)) {
            return None;
        }
        let node = &self.tree.nodes[*self.directories.get(path)?];
        node.children
            .iter()
            .map(|&id| {
                let n = &self.tree.nodes[id];
                let metadata = if n.is_dir {
                    crate::platform::read_metadata(&self.tree.path(id)).ok()?
                } else {
                    EntryMetadata {
                        dev: n.identity.0,
                        ino: n.identity.1,
                        nlink: 1,
                        uid: n.uid,
                        gid: n.gid,
                        is_dir: n.is_dir,
                        is_symlink: n.is_symlink,
                        usage: n.own,
                    }
                };
                Some((n.name.clone(), metadata))
            })
            .collect::<Option<Vec<_>>>()
    }
    pub fn unchanged(&self) -> bool {
        self.dirty.is_empty()
    }
}

pub(crate) fn begin(root: &Path) -> io::Result<Token> {
    #[cfg(target_os = "macos")]
    {
        macos::token(root)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = root;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no validated journal backend on this platform",
        ))
    }
}
fn proof(path: &Path) -> io::Result<Proof> {
    #[cfg(target_os = "macos")]
    {
        macos::proof(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err(io::ErrorKind::Unsupported.into())
    }
}

pub(crate) fn checkpoint(token: Token, tree: &Tree, progress: &Progress) -> io::Result<Checkpoint> {
    if progress.is_cancelled()
        || progress
            .hard_links
            .load(std::sync::atomic::Ordering::Relaxed)
        || tree.error_count != 0
        || tree
            .nodes
            .iter()
            .any(|n| n.shared_link || n.scan.uncertain() || n.identity.0 != token.device)
    {
        return Err(io::Error::other(
            "partial, cancelled, multi-volume or hard-linked scan",
        ));
    }
    let mut directories = Vec::new();
    for (id, n) in tree.nodes.iter().enumerate().filter(|(_, n)| n.is_dir) {
        if progress.is_cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let p = proof(&tree.path(id))?;
        if p.identity != n.identity {
            return Err(io::Error::other("directory identity changed"));
        }
        directories.push((id, p));
    }
    // Cursor was captured BEFORE scanning, never after. Changes during a scan
    // must remain in the next replay even when the scan saw their old metadata.
    let current = begin(&tree.root)?;
    if !compatible(&token, &current) {
        return Err(io::Error::other("journal identity changed during scan"));
    }
    Ok(Checkpoint { token, directories })
}
fn compatible(old: &Token, new: &Token) -> bool {
    let mut old = old.clone();
    old.cursor = new.cursor;
    old == *new
}

pub(crate) fn prepare<'a>(
    tree: &'a Tree,
    old: &Checkpoint,
    current: &Token,
    progress: &Progress,
) -> io::Result<Reuse<'a>> {
    if !compatible(&old.token, current)
        || old.token.cursor == 0
        || old.token.cursor > current.cursor
        || tree.error_count != 0
        || tree.nodes.is_empty()
        || tree.nodes[0].identity != current.root_identity
        || tree
            .nodes
            .iter()
            .any(|n| n.shared_link || n.scan.uncertain() || n.identity.0 != current.device)
    {
        return Err(io::Error::other("checkpoint no longer applies"));
    }
    #[cfg(target_os = "macos")]
    let events = macos::changes(
        &tree.root,
        &old.token,
        tree.nodes
            .iter()
            .filter(|n| !n.is_dir)
            .map(|n| n.identity.1)
            .collect(),
        progress,
    )?;
    #[cfg(not(target_os = "macos"))]
    let events = unsupported_changes()?;
    plan(tree, old, events, progress)
}

fn plan<'a>(
    tree: &'a Tree,
    old: &Checkpoint,
    events: Vec<PathBuf>,
    progress: &Progress,
) -> io::Result<Reuse<'a>> {
    plan_with(tree, old, events, progress, proof)
}
fn plan_with<'a>(
    tree: &'a Tree,
    old: &Checkpoint,
    events: Vec<PathBuf>,
    progress: &Progress,
    proof: impl Fn(&Path) -> io::Result<Proof>,
) -> io::Result<Reuse<'a>> {
    let mut directories = HashMap::new();
    let mut dirty = HashSet::new();
    if old.directories.len() != tree.nodes.iter().filter(|n| n.is_dir).count() {
        return Err(io::Error::other("incomplete directory proof"));
    }
    for (id, expected) in &old.directories {
        if progress.is_cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = tree
            .nodes
            .get(*id)
            .filter(|n| n.is_dir)
            .ok_or_else(|| io::Error::other("invalid directory proof"))?;
        let path = tree.path(*id);
        if directories.insert(path.clone(), *id).is_some() || expected.identity != n.identity {
            return Err(io::Error::other("invalid directory proof"));
        }
        let actual = proof(&path)?;
        // Replaced directories and changed permissions can invalidate access to
        // an entire subtree; use a full scan rather than reusing any descendants.
        if actual.identity != expected.identity
            || actual.mode != expected.mode
            || actual.uid != expected.uid
            || actual.gid != expected.gid
        {
            return Err(io::Error::other(
                "directory identity or permissions changed",
            ));
        }
        if actual != *expected {
            dirty.insert(path);
        }
    }
    for mut path in events {
        if !path.starts_with(&tree.root) {
            return Err(io::Error::other("journal path outside scan root"));
        }
        // Events are file-level. Rescan the containing directory recursively;
        // directory moves therefore include both old/new parent subtrees.
        path.pop();
        while !directories.contains_key(&path) && path.starts_with(&tree.root) {
            path.pop();
        }
        if path.starts_with(&tree.root) {
            dirty.insert(path);
        } else {
            dirty.insert(tree.root.clone());
        }
    }
    Ok(Reuse {
        tree,
        directories,
        dirty,
    })
}

#[cfg(not(target_os = "macos"))]
fn unsupported_changes() -> io::Result<Vec<PathBuf>> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cache::{Cache, CacheConfig},
        scan::{ScanOptions, scan, scan_reusing},
    };
    use std::{
        fs,
        sync::atomic::Ordering,
        sync::{Arc, mpsc},
    };
    fn checkpoint_for(tree: &Tree) -> Checkpoint {
        Checkpoint {
            token: Token {
                version: 1,
                device: tree.nodes[0].identity.0,
                root_identity: tree.nodes[0].identity,
                boot: "test".into(),
                uuid: [0; 16],
                credentials: vec![0],
                mounts: vec![],
                relative_root: vec![],
                cursor: 1,
            },
            directories: tree
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.is_dir)
                .map(|(id, n)| {
                    (
                        id,
                        Proof {
                            identity: n.identity,
                            uid: n.uid,
                            gid: n.gid,
                            mode: 0,
                            modified: (0, 0),
                            changed: (0, 0),
                        },
                    )
                })
                .collect(),
        }
    }
    fn fixture() -> (tempfile::TempDir, ScanOptions, Tree, Checkpoint) {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["a", "b"] {
            fs::create_dir(dir.path().join(sub)).unwrap();
            fs::write(dir.path().join(sub).join("file"), b"old").unwrap();
        }
        let options = ScanOptions {
            path: dir.path().into(),
            threads: 2,
            one_file_system: false,
            excludes: vec![],
        };
        let tree = scan(options.clone(), Arc::default()).unwrap();
        let old = checkpoint_for(&tree);
        (dir, options, tree, old)
    }
    #[test]
    fn unchanged_reuses_and_dirty_subtrees_match_full_accounting() {
        let (_dir, options, tree, old) = fixture();
        let proofs: HashMap<_, _> = old
            .directories
            .iter()
            .map(|(id, p)| (tree.path(*id), p.clone()))
            .collect();
        let p = Arc::new(Progress::default());
        let get = |path: &Path| Ok(proofs[path].clone());
        assert!(plan_with(&tree, &old, vec![], &p, get).unwrap().unchanged());
        fs::remove_file(tree.root.join("a/file")).unwrap();
        fs::write(tree.root.join("a/new"), vec![0; 8192]).unwrap();
        let reuse = plan_with(&tree, &old, vec![tree.root.join("a/new")], &p, get).unwrap();
        assert!(reuse.entries(&tree.root.join("a")).is_none());
        assert!(reuse.entries(&tree.root.join("b")).is_some());
        let (tx, rx) = mpsc::sync_channel(32);
        let drain = std::thread::spawn(move || for _ in rx {});
        let actual = scan_reusing(options.clone(), p.clone(), &tx, &reuse).unwrap();
        drop(tx);
        drain.join().unwrap();
        let expected = scan(options, Arc::default()).unwrap();
        assert!(p.reused.load(Ordering::Relaxed) > 0);
        assert_eq!(actual.nodes.len(), expected.nodes.len());
        for (a, b) in actual.nodes.iter().zip(&expected.nodes) {
            assert_eq!(
                (&a.name, a.identity, a.own, a.total, &a.owners),
                (&b.name, b.identity, b.own, b.total, &b.owners)
            );
        }
    }
    #[test]
    fn invalid_proofs_permissions_cancellation_and_identity_require_full_scan() {
        let (_dir, _, tree, old) = fixture();
        let p = Progress::default();
        let proofs: HashMap<_, _> = old
            .directories
            .iter()
            .map(|(id, p)| (tree.path(*id), p.clone()))
            .collect();
        let get = |path: &Path| Ok(proofs[path].clone());
        let mut bad = old.clone();
        bad.directories.pop();
        assert!(plan_with(&tree, &bad, vec![], &p, get).is_err());
        assert!(plan_with(&tree, &old, vec![PathBuf::from("outside")], &p, get).is_err());
        assert!(
            plan_with(&tree, &old, vec![], &p, |path| {
                let mut proof = proofs[path].clone();
                proof.mode = 1;
                Ok(proof)
            })
            .is_err()
        );
        assert!(
            plan_with(&tree, &old, vec![], &p, |_| Err(
                io::ErrorKind::PermissionDenied.into()
            ))
            .is_err()
        );
        let mut changed = old.token.clone();
        changed.boot = "new boot".into();
        assert!(!compatible(&old.token, &changed));
        changed = old.token.clone();
        changed.uuid = [1; 16];
        assert!(!compatible(&old.token, &changed));
        changed = old.token.clone();
        changed.cursor = 100;
        assert!(compatible(&old.token, &changed));
        p.cancel();
        assert!(plan_with(&tree, &old, vec![], &p, get).is_err());
    }
    #[test]
    fn unchanged_refresh_removes_its_periodic_preview_and_rejects_late_writes() {
        let (_dir, options, tree, old) = fixture();
        let db = tempfile::tempdir().unwrap();
        let config = CacheConfig {
            enabled: true,
            journal: true,
            path: Some(db.path().join("cache.sqlite")),
        };
        let initial = Cache::new(&options, &config).unwrap().unwrap();
        let p = Progress::default();
        initial.save_snapshot(&tree, &p, Some(&old)).unwrap();
        let refreshing = Cache::new(&options, &config).unwrap().unwrap();
        let loaded = refreshing.load_snapshot(&p).unwrap().unwrap();
        refreshing.save_partial(tree.clone()).unwrap();
        assert!(
            refreshing
                .load_snapshot(&p)
                .unwrap()
                .unwrap()
                .journal
                .is_none()
        );
        refreshing.advance(&loaded, &old, &p).unwrap();
        refreshing.save_partial(tree).unwrap();
        let done = refreshing.load_snapshot(&p).unwrap().unwrap();
        assert!(done.journal.is_some());
        assert!(!done.tree.nodes[0].scan.uncertain());
    }

    #[test]
    fn checkpoint_advance_cannot_overwrite_newer_snapshot_or_ignore_cancellation() {
        let (_dir, options, tree, old) = fixture();
        let db = tempfile::tempdir().unwrap();
        let config = CacheConfig {
            enabled: true,
            journal: true,
            path: Some(db.path().join("cache.sqlite")),
        };
        let older = Cache::new(&options, &config).unwrap().unwrap();
        let p = Progress::default();
        older.save_snapshot(&tree, &p, Some(&old)).unwrap();
        let loaded = older.load_snapshot(&p).unwrap().unwrap();
        let newer = Cache::new(&options, &config).unwrap().unwrap();
        let mut next = old.clone();
        next.token.cursor = 2;
        newer.save_snapshot(&tree, &p, Some(&next)).unwrap();
        older.advance(&loaded, &old, &p).unwrap();
        let loaded = newer.load_snapshot(&p).unwrap().unwrap();
        assert_eq!(loaded.journal.unwrap().token.cursor, 2);
        let loaded = newer.load_snapshot(&p).unwrap().unwrap();
        p.cancel();
        assert!(newer.advance(&loaded, &old, &p).is_err());
    }
}
