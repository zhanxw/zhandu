//! Transactional per-user scan snapshots. Cached data is never deletion authority.
use crate::{
    model::{Node, ScanState, Tree, Usage},
    platform,
    scan::{Progress, ScanOptions},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs, io,
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const APP_ID: i64 = 0x5A445531;
const VERSION: i64 = 4;

#[derive(Clone, Debug)]
pub struct CacheConfig {
    pub enabled: bool,
    pub journal: bool,
    pub path: Option<PathBuf>,
}
impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            journal: true,
            path: None,
        }
    }
}

pub(crate) struct Snapshot {
    pub tree: Tree,
    pub age: i64,
    pub journal: Option<crate::journal::Checkpoint>,
    generation: (i64, i64),
}

#[derive(Clone)]
pub(crate) struct Cache {
    path: PathBuf,
    root: PathBuf,
    identity: (u64, u64),
    key: Vec<u8>,
    started: i64,
    write_lock: std::sync::Arc<std::sync::Mutex<()>>,
}

fn error(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn default_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Caches"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|p| Path::new(p).is_absolute())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".cache")));
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    base.filter(|p| p.is_absolute())
        .map(|p| p.join("zhandu").join("scans.sqlite3"))
}

#[cfg(unix)]
fn encode(value: &OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    value.as_bytes().to_vec()
}
#[cfg(unix)]
fn decode(value: Vec<u8>) -> io::Result<OsString> {
    use std::os::unix::ffi::OsStringExt;
    Ok(OsString::from_vec(value))
}
#[cfg(windows)]
fn encode(value: &OsStr) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    value.encode_wide().flat_map(u16::to_le_bytes).collect()
}
#[cfg(windows)]
fn decode(value: Vec<u8>) -> io::Result<OsString> {
    use std::os::windows::ffi::OsStringExt;
    if !value.len().is_multiple_of(2) {
        return Err(error("Invalid cached UTF-16 filename"));
    }
    Ok(OsString::from_wide(
        &value
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&b| u16::from_le_bytes(b))
            .collect::<Vec<_>>(),
    ))
}

fn owner_key(id: u32) -> io::Result<String> {
    #[cfg(unix)]
    {
        Ok(id.to_string())
    }
    #[cfg(windows)]
    {
        platform::owner_identifier(id).ok_or_else(|| error("Missing owner SID"))
    }
}
fn owner_id(value: String, owners: &mut HashMap<String, u32>) -> io::Result<u32> {
    if let Some(&id) = owners.get(&value) {
        return Ok(id);
    }
    #[cfg(unix)]
    let id = value.parse().map_err(error)?;
    #[cfg(windows)]
    let id = platform::resolve_owner(&value, false).map_err(error)?;
    owners.insert(value, id);
    Ok(id)
}

impl Cache {
    pub fn new(options: &ScanOptions, config: &CacheConfig) -> io::Result<Option<Self>> {
        if !config.enabled {
            return Ok(None);
        }
        let path = config
            .path
            .clone()
            .or_else(default_path)
            .ok_or_else(|| error("No user cache directory; use --cache-db PATH"))?;
        let root = fs::canonicalize(&options.path)?;
        let metadata = platform::read_metadata(&root)?;
        let identity = (metadata.dev, metadata.ino);
        let mut excludes: Vec<_> = options.excludes.iter().map(|s| encode(s)).collect();
        excludes.sort();
        excludes.dedup();
        let key = serde_json::to_vec(&(
            std::env::consts::OS,
            encode(root.as_os_str()),
            identity,
            options.one_file_system,
            excludes,
        ))
        .map_err(error)?;
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .min(i64::MAX as u128) as i64;
        Ok(Some(Self {
            path,
            root,
            identity,
            key,
            started,
            write_lock: Default::default(),
        }))
    }

    fn open(&self) -> io::Result<Connection> {
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if !parent.exists() {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(parent)?;
        }
        let mut create = fs::OpenOptions::new();
        create.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            create.mode(0o600);
        }
        match create.open(&self.path) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let stat = fs::symlink_metadata(&self.path)?;
        if !stat.is_file() || stat.file_type().is_symlink() {
            return Err(error("Cache must be a regular file, not a symlink"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if stat.uid() != uzers::get_effective_uid() || stat.mode() & 0o077 != 0 {
                return Err(error("Cache must be owned by this user with mode 0600"));
            }
        }
        let conn = Connection::open(&self.path).map_err(error)?;
        conn.busy_timeout(Duration::from_millis(150))
            .map_err(error)?;
        let app: i64 = conn
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .map_err(error)?;
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(error)?;
        if app == 0 && version == 0 {
            let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get(0)).map_err(error)?;
            if tables != 0 {
                return Err(error("Not a zhandu cache database"));
            }
            conn.execute_batch("BEGIN IMMEDIATE;
                CREATE TABLE IF NOT EXISTS snapshots (id INTEGER PRIMARY KEY, key BLOB NOT NULL UNIQUE, started INTEGER NOT NULL, saved INTEGER NOT NULL, elapsed REAL NOT NULL);
                CREATE TABLE IF NOT EXISTS nodes (snapshot INTEGER NOT NULL, id INTEGER NOT NULL, parent INTEGER, name BLOB NOT NULL, dev INTEGER NOT NULL, ino INTEGER NOT NULL, uid TEXT NOT NULL, gid TEXT NOT NULL, is_dir INTEGER NOT NULL, symlink INTEGER NOT NULL, shared INTEGER NOT NULL, allocated INTEGER NOT NULL, apparent INTEGER NOT NULL, inodes INTEGER NOT NULL, PRIMARY KEY(snapshot,id), FOREIGN KEY(snapshot) REFERENCES snapshots(id) ON DELETE CASCADE);
                PRAGMA application_id=0x5A445531; PRAGMA user_version=1; COMMIT;").map_err(error)?;
        } else if app != APP_ID || !(1..=VERSION).contains(&version) {
            return Err(error("Unsupported cache database format"));
        }
        if version <= 1 {
            // Preserve v1 complete snapshots; all migrations are transactional.
            conn.execute_batch(
                "BEGIN IMMEDIATE;
                ALTER TABLE snapshots ADD COLUMN root_key BLOB;
                UPDATE snapshots SET root_key=key;
                ALTER TABLE snapshots ADD COLUMN error_count INTEGER NOT NULL DEFAULT 0;
                ALTER TABLE snapshots ADD COLUMN errors TEXT NOT NULL DEFAULT '[]';
                ALTER TABLE nodes ADD COLUMN read_errors INTEGER NOT NULL DEFAULT 0;
                CREATE INDEX snapshots_root ON snapshots(root_key);
                PRAGMA user_version=2; COMMIT;",
            )
            .map_err(error)?;
        }
        if version <= 2 {
            conn.execute_batch("BEGIN IMMEDIATE; ALTER TABLE snapshots ADD COLUMN journal TEXT; PRAGMA user_version=3; COMMIT;").map_err(error)?;
        }
        if version <= 3 {
            conn.execute_batch("BEGIN IMMEDIATE; ALTER TABLE snapshots ADD COLUMN interrupted INTEGER NOT NULL DEFAULT 0; PRAGMA user_version=4; COMMIT;").map_err(error)?;
        }
        conn.pragma_update(None, "foreign_keys", true)
            .map_err(error)?;
        Ok(conn)
    }

    #[cfg(test)]
    pub fn load(&self, progress: &Progress) -> io::Result<Option<(Tree, i64)>> {
        Ok(self.load_snapshot(progress)?.map(|s| (s.tree, s.age)))
    }
    pub fn load_snapshot(&self, progress: &Progress) -> io::Result<Option<Snapshot>> {
        // Do not create a database on read before any snapshot has been saved.
        if !self.path.exists() {
            return Ok(None);
        }
        let mut conn = self.open()?;
        let tx = conn.transaction().map_err(error)?;
        let info = tx
            .query_row(
                "SELECT id,saved,elapsed,error_count,errors,journal,started,interrupted FROM snapshots WHERE root_key=?1 ORDER BY started DESC,id DESC LIMIT 1",
                [&self.key],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, f64>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, i64>(6)?,
                        r.get::<_, bool>(7)?,
                    ))
                },
            )
            .optional()
            .map_err(error)?;
        let Some((snapshot, saved, elapsed, error_count, errors, journal, started, interrupted)) =
            info
        else {
            return Ok(None);
        };
        let mut tree = Tree {
            root: self.root.clone(),
            nodes: vec![],
            errors: serde_json::from_str(&errors).map_err(error)?,
            error_count: u64::try_from(error_count).map_err(error)?,
            elapsed_seconds: elapsed,
        };
        let mut owners = HashMap::new();
        let mut statement = tx.prepare("SELECT id,parent,name,dev,ino,uid,gid,is_dir,symlink,shared,allocated,apparent,inodes,read_errors FROM nodes WHERE snapshot=?1 ORDER BY id").map_err(error)?;
        let mut rows = statement.query([snapshot]).map_err(error)?;
        while let Some(row) = rows.next().map_err(error)? {
            if progress.is_cancelled() {
                return Err(error("Cache load cancelled"));
            }
            let id = usize::try_from(row.get::<_, i64>(0).map_err(error)?).map_err(error)?;
            let parent = row
                .get::<_, Option<i64>>(1)
                .map_err(error)?
                .map(usize::try_from)
                .transpose()
                .map_err(error)?;
            let name = decode(row.get(2).map_err(error)?)?;
            if id != tree.nodes.len()
                || (id == 0 && parent.is_some())
                || (id > 0 && parent.is_none_or(|p| p >= id || !tree.nodes[p].is_dir))
            {
                return Err(error("Invalid cached tree structure"));
            }
            if id > 0 {
                let mut components = Path::new(&name).components();
                if !matches!(components.next(), Some(Component::Normal(_)))
                    || components.next().is_some()
                {
                    return Err(error("Invalid cached filename"));
                }
            }
            let own = Usage {
                allocated: row.get::<_, i64>(10).map_err(error)? as u64,
                apparent: row.get::<_, i64>(11).map_err(error)? as u64,
                inodes: row.get::<_, i64>(12).map_err(error)? as u64,
            };
            let node = Node {
                scan: ScanState {
                    own_pending: interrupted && row.get::<_, bool>(7).map_err(error)?,
                    own_errors: u64::try_from(row.get::<_, i64>(13).map_err(error)?)
                        .map_err(error)?,
                    ..ScanState::default()
                },
                identity: (
                    row.get::<_, i64>(3).map_err(error)? as u64,
                    row.get::<_, i64>(4).map_err(error)? as u64,
                ),
                name,
                parent,
                children: vec![],
                uid: owner_id(row.get(5).map_err(error)?, &mut owners)?,
                gid: owner_id(row.get(6).map_err(error)?, &mut owners)?,
                is_dir: row.get(7).map_err(error)?,
                is_symlink: row.get(8).map_err(error)?,
                shared_link: row.get(9).map_err(error)?,
                own,
                total: own,
                owners: Default::default(),
            };
            tree.nodes.push(node);
            if let Some(parent) = parent {
                tree.nodes[parent].children.push(id);
            }
        }
        if tree
            .nodes
            .first()
            .is_none_or(|n| !n.is_dir || n.identity != self.identity)
        {
            return Err(error("Cached root no longer matches"));
        }
        tree.aggregate();
        if tree.nodes[0].scan.errors != tree.error_count {
            return Err(error("Inconsistent cached scan status"));
        }
        Ok(Some(Snapshot {
            tree,
            age: now().saturating_sub(saved).max(0),
            // Invalid/missing checkpoints never prevent the preview or full scan.
            journal: journal.and_then(|s| serde_json::from_str(&s).ok()),
            generation: (snapshot, started),
        }))
    }

    /// Advance only the checkpoint when no nodes changed. Match both id and start
    /// time: SQLite may reuse an id after another process replaces the snapshot.
    pub fn advance(
        &self,
        snapshot: &Snapshot,
        journal: &crate::journal::Checkpoint,
        progress: &Progress,
    ) -> io::Result<()> {
        let _guard = self.write_lock.lock().map_err(error)?;
        if progress.is_cancelled() {
            return Err(error("Refresh cancelled"));
        }
        let mut conn = self.open()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let updated=tx.execute("UPDATE snapshots SET journal=?1,started=?2,saved=?3 WHERE id=?4 AND started=?5 AND root_key=?6 AND started<=?2",
            params![serde_json::to_string(journal).map_err(error)?,self.started,now(),snapshot.generation.0,snapshot.generation.1,self.key]).map_err(error)?;
        if updated > 0 {
            tx.execute(
                "DELETE FROM snapshots WHERE root_key=?1 AND key!=?1 AND started<=?2",
                params![self.key, self.started],
            )
            .map_err(error)?;
        }
        if progress.is_cancelled() {
            return Err(error("Refresh cancelled"));
        }
        tx.commit().map_err(error)
    }

    /// Save finished results. In-progress previews use save_partial instead.
    pub fn save(&self, tree: &Tree, progress: &Progress) -> io::Result<()> {
        self.save_snapshot(tree, progress, None)
    }
    pub fn save_snapshot(
        &self,
        tree: &Tree,
        progress: &Progress,
        journal: Option<&crate::journal::Checkpoint>,
    ) -> io::Result<()> {
        self.save_impl(tree, progress, journal, false)
    }

    /// A live preview is never authoritative, even if all directory events have
    /// arrived. Retain only reachable nodes; cached replacements can leave orphans.
    pub fn save_partial(&self, mut tree: Tree) -> io::Result<()> {
        if tree.nodes.is_empty() {
            return Err(error("No scan results to checkpoint"));
        }
        let mut nodes: Vec<_> = std::mem::take(&mut tree.nodes)
            .into_iter()
            .map(Some)
            .collect();
        let mut stack = vec![(0, None)];
        while let Some((old, parent)) = stack.pop() {
            let mut node = nodes
                .get_mut(old)
                .and_then(Option::take)
                .ok_or_else(|| error("Invalid live tree"))?;
            let children = std::mem::take(&mut node.children);
            let id = tree.nodes.len();
            node.parent = parent;
            node.scan.own_pending = node.is_dir;
            tree.nodes.push(node);
            if let Some(parent) = parent {
                tree.nodes[parent].children.push(id);
            }
            for child in children.into_iter().rev() {
                stack.push((child, Some(id)));
            }
        }
        tree.aggregate();
        tree.error_count = tree.nodes[0].scan.errors;
        if tree.error_count == 0 {
            tree.errors.clear();
        }
        self.save_impl(&tree, &Progress::default(), None, true)
    }
    fn save_impl(
        &self,
        tree: &Tree,
        progress: &Progress,
        journal: Option<&crate::journal::Checkpoint>,
        interrupted: bool,
    ) -> io::Result<()> {
        let _guard = self.write_lock.lock().map_err(error)?;
        if tree.root != self.root
            || tree
                .nodes
                .first()
                .is_none_or(|n| n.identity != self.identity || !n.is_dir)
        {
            return Err(error("Scan root changed; previous cache retained"));
        }
        if progress.is_cancelled()
            || (!interrupted && tree.nodes.iter().any(|n| n.scan.own_pending))
        {
            return Err(error("Interrupted refresh; previous cache retained"));
        }
        let mut key = self.key.clone();
        if interrupted || tree.error_count > 0 {
            key.extend_from_slice(b":partial");
        }
        let mut conn = self.open()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let previous: Option<i64> = tx
            .query_row(
                "SELECT started FROM snapshots WHERE root_key=?1 ORDER BY started DESC LIMIT 1",
                [&self.key],
                |r| r.get(0),
            )
            .optional()
            .map_err(error)?;
        if previous.is_some_and(|started| started > self.started) {
            return Ok(());
        }
        // A delayed periodic save must not supersede this session's completed scan.
        if interrupted
            && tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM snapshots WHERE root_key=?1 AND started>=?2 AND interrupted=0)",
                    params![self.key, self.started],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(error)?
        {
            return Ok(());
        }
        if !interrupted && tree.error_count == 0 {
            tx.execute("DELETE FROM snapshots WHERE root_key=?1", [&self.key])
                .map_err(error)?;
        }
        tx.execute("DELETE FROM snapshots WHERE key=?1", [&key])
            .map_err(error)?;
        tx.execute(
            "INSERT INTO snapshots (key,started,saved,elapsed,root_key,error_count,errors,journal,interrupted) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![key, self.started, now(), tree.elapsed_seconds, self.key, tree.error_count as i64, serde_json::to_string(&tree.errors).map_err(error)?, journal.map(serde_json::to_string).transpose().map_err(error)?,interrupted],
        )
        .map_err(error)?;
        let snapshot = tx.last_insert_rowid();
        {
            let mut statement = tx
                .prepare(
                    "INSERT INTO nodes VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
                )
                .map_err(error)?;
            let mut owners = HashMap::new();
            for (id, node) in tree.nodes.iter().enumerate() {
                if progress.is_cancelled() {
                    return Err(error("Cache save cancelled; previous cache retained"));
                }
                for owner in [node.uid, node.gid] {
                    if let std::collections::hash_map::Entry::Vacant(entry) = owners.entry(owner) {
                        entry.insert(owner_key(owner)?);
                    }
                }
                statement
                    .execute(params![
                        snapshot,
                        id as i64,
                        node.parent.map(|p| p as i64),
                        encode(&node.name),
                        node.identity.0 as i64,
                        node.identity.1 as i64,
                        owners[&node.uid],
                        owners[&node.gid],
                        node.is_dir,
                        node.is_symlink,
                        node.shared_link,
                        node.own.allocated as i64,
                        node.own.apparent as i64,
                        node.own.inodes as i64,
                        node.scan.own_errors as i64
                    ])
                    .map_err(error)?;
            }
        }
        // Retain the 16 most recently saved roots/configurations; freed pages are reused.
        tx.execute("DELETE FROM snapshots WHERE root_key NOT IN (SELECT root_key FROM snapshots GROUP BY root_key ORDER BY MAX(saved) DESC,MAX(started) DESC LIMIT 16)", []).map_err(error)?;
        if progress.is_cancelled() {
            return Err(error("Cache save cancelled; previous cache retained"));
        }
        tx.commit().map_err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::scan;
    use std::sync::Arc;

    fn fixture() -> (tempfile::TempDir, ScanOptions, CacheConfig) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("nested")).unwrap();
        fs::write(root.join("nested/data"), [7; 8192]).unwrap();
        fs::hard_link(root.join("nested/data"), root.join("link")).unwrap();
        let options = ScanOptions {
            path: root,
            threads: 2,
            one_file_system: false,
            excludes: vec![],
        };
        let config = CacheConfig {
            enabled: true,
            journal: true,
            path: Some(dir.path().join("cache/scans.sqlite3")),
        };
        (dir, options, config)
    }

    #[test]
    fn snapshot_roundtrip_preserves_paths_owners_hardlinks_and_totals() {
        let (_dir, options, config) = fixture();
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        let tree = scan(options.clone(), Arc::default()).unwrap();
        assert!(cache.load(&Progress::default()).unwrap().is_none());
        assert!(!cache.path.exists());
        cache.save(&tree, &Progress::default()).unwrap();
        let (loaded, age) = cache.load(&Progress::default()).unwrap().unwrap();
        assert!(age >= 0);
        assert_eq!(loaded.nodes.len(), tree.nodes.len());
        for (id, node) in tree.nodes.iter().enumerate() {
            let other = &loaded.nodes[id];
            assert_eq!(tree.path(id), loaded.path(id));
            assert_eq!(
                (
                    node.uid,
                    node.gid,
                    node.identity,
                    node.shared_link,
                    node.own,
                    node.total
                ),
                (
                    other.uid,
                    other.gid,
                    other.identity,
                    other.shared_link,
                    other.own,
                    other.total
                )
            );
            assert_eq!(node.owners, other.owners);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&cache.path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let mut different = options.clone();
        different.threads = 1;
        assert!(
            Cache::new(&different, &config)
                .unwrap()
                .unwrap()
                .load(&Progress::default())
                .unwrap()
                .is_some()
        );
        different.excludes.push("nested".into());
        assert!(
            Cache::new(&different, &config)
                .unwrap()
                .unwrap()
                .load(&Progress::default())
                .unwrap()
                .is_none()
        );
        different.excludes.clear();
        different.one_file_system = true;
        assert!(
            Cache::new(&different, &config)
                .unwrap()
                .unwrap()
                .load(&Progress::default())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn fresh_snapshot_removes_missing_entries_and_incomplete_refresh_keeps_previous() {
        let (_dir, options, config) = fixture();
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        let tree = scan(options.clone(), Arc::default()).unwrap();
        cache.save(&tree, &Progress::default()).unwrap();
        fs::remove_file(options.path.join("link")).unwrap();
        fs::write(options.path.join("new"), b"new data").unwrap();
        let mut fresh = scan(options, Arc::default()).unwrap();
        let cancelled = Progress::default();
        cancelled.cancel();
        assert!(cache.save(&fresh, &cancelled).is_err());
        let old = cache.load(&Progress::default()).unwrap().unwrap().0;
        assert!(old.nodes.iter().any(|n| n.name == "link"));
        fresh.error_count = 1;
        fresh.errors = vec!["permission denied".into()];
        fresh.nodes[0].scan.own_errors = 1;
        fresh.aggregate();
        cache.save(&fresh, &Progress::default()).unwrap();
        let partial = cache.load(&Progress::default()).unwrap().unwrap().0;
        assert_eq!(partial.error_count, 1);
        assert_eq!(partial.nodes[0].scan.errors, 1);
        assert_eq!(partial.errors, fresh.errors);
        assert!(partial.nodes.iter().any(|n| n.name == "new"));
        let conn = cache.open().unwrap();
        let complete: i64 = conn
            .query_row(
                "SELECT count(*) FROM snapshots WHERE error_count=0",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(complete, 1);
        fresh.error_count = 0;
        fresh.errors.clear();
        fresh.nodes[0].scan.own_errors = 0;
        fresh.aggregate();
        cache.save(&fresh, &Progress::default()).unwrap();
        let loaded = cache.load(&Progress::default()).unwrap().unwrap().0;
        assert!(!loaded.nodes.iter().any(|n| n.name == "link"));
        assert!(loaded.nodes.iter().any(|n| n.name == "new"));
        assert_eq!(loaded.nodes[0].total, fresh.nodes[0].total);
    }

    #[test]
    fn changed_root_cannot_overwrite_previous_snapshot() {
        let (_dir, options, config) = fixture();
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        let mut tree = scan(options, Arc::default()).unwrap();
        cache.save(&tree, &Progress::default()).unwrap();
        tree.nodes[0].identity.1 = tree.nodes[0].identity.1.wrapping_add(1);
        assert!(cache.save(&tree, &Progress::default()).is_err());
        assert_eq!(
            cache.load(&Progress::default()).unwrap().unwrap().0.nodes[0].identity,
            cache.identity
        );
    }

    #[test]
    fn v1_cache_migrates_without_discarding_complete_snapshot() {
        let (_dir, options, config) = fixture();
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        let tree = scan(options, Arc::default()).unwrap();
        cache.save(&tree, &Progress::default()).unwrap();
        let conn = cache.open().unwrap();
        conn.execute_batch(
            "ALTER TABLE snapshots DROP COLUMN interrupted; ALTER TABLE snapshots DROP COLUMN journal;
            DROP INDEX snapshots_root;
            ALTER TABLE snapshots DROP COLUMN root_key;
            ALTER TABLE snapshots DROP COLUMN error_count;
            ALTER TABLE snapshots DROP COLUMN errors;
            ALTER TABLE nodes DROP COLUMN read_errors;
            PRAGMA user_version=1;",
        )
        .unwrap();
        drop(conn);
        let loaded = cache.load(&Progress::default()).unwrap().unwrap().0;
        assert_eq!(loaded.nodes[0].total, tree.nodes[0].total);
        assert_eq!(loaded.error_count, 0);
        assert_eq!(
            cache
                .open()
                .unwrap()
                .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            VERSION
        );
    }

    #[test]
    fn v2_preview_survives_migration_and_invalid_journal_is_ignored() {
        let (_dir, options, config) = fixture();
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        let p = Progress::default();
        let tree = scan(options, std::sync::Arc::default()).unwrap();
        cache.save(&tree, &p).unwrap();
        let conn = cache.open().unwrap();
        conn.execute_batch("ALTER TABLE snapshots DROP COLUMN interrupted; ALTER TABLE snapshots DROP COLUMN journal; PRAGMA user_version=2;")
            .unwrap();
        drop(conn);
        let snapshot = cache.load_snapshot(&p).unwrap().unwrap();
        assert!(snapshot.journal.is_none());
        assert_eq!(snapshot.tree.nodes[0].total, tree.nodes[0].total);
        cache
            .open()
            .unwrap()
            .execute("UPDATE snapshots SET journal='invalid'", [])
            .unwrap();
        assert!(cache.load_snapshot(&p).unwrap().unwrap().journal.is_none());
    }

    #[test]
    fn interrupted_checkpoints_preserve_complete_results_and_never_authorize_reuse() {
        let (_dir, options, config) = fixture();
        let p = Progress::default();
        let initial = Cache::new(&options, &config).unwrap().unwrap();
        let tree = scan(options.clone(), std::sync::Arc::default()).unwrap();
        initial.save(&tree, &p).unwrap();
        let refresh = Cache::new(&options, &config).unwrap().unwrap();
        let mut partial = tree.clone();
        partial.nodes[0].scan.own_pending = true;
        refresh.save_partial(partial).unwrap();
        let cached = refresh.load_snapshot(&p).unwrap().unwrap();
        assert!(cached.tree.nodes[0].scan.uncertain());
        assert_eq!(cached.tree.error_count, 0);
        assert!(cached.journal.is_none());
        assert_eq!(
            refresh
                .open()
                .unwrap()
                .query_row("SELECT count(*) FROM snapshots", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
        refresh.save(&tree, &p).unwrap();
        // A periodic write racing completion must not put stale data back.
        refresh.save_partial(tree).unwrap();
        assert!(
            !refresh.load_snapshot(&p).unwrap().unwrap().tree.nodes[0]
                .scan
                .uncertain()
        );
        assert_eq!(
            refresh
                .open()
                .unwrap()
                .query_row("SELECT count(*) FROM snapshots", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
    #[test]
    fn checkpoint_prunes_detached_cached_children_and_reindexes_parents() {
        let (_dir, options, config) = fixture();
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        let mut tree = scan(options, std::sync::Arc::default()).unwrap();
        let id = tree.nodes[0]
            .children
            .iter()
            .copied()
            .find(|&id| tree.nodes[id].is_dir)
            .unwrap();
        tree.nodes[id].children.clear();
        let removed = tree.nodes.len();
        cache.save_partial(tree).unwrap();
        let loaded = cache
            .load_snapshot(&Progress::default())
            .unwrap()
            .unwrap()
            .tree;
        assert!(loaded.nodes.len() < removed);
        assert!(loaded.nodes[0].scan.uncertain());
        assert!(
            loaded
                .nodes
                .iter()
                .enumerate()
                .all(|(id, n)| n.parent.is_none_or(|p| p < id))
        );
    }
    #[test]
    fn version_three_migrates_without_inventing_interrupted_state() {
        let (_dir, options, config) = fixture();
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        let p = Progress::default();
        let tree = scan(options, std::sync::Arc::default()).unwrap();
        cache.save(&tree, &p).unwrap();
        cache
            .open()
            .unwrap()
            .execute_batch("ALTER TABLE snapshots DROP COLUMN interrupted; PRAGMA user_version=3;")
            .unwrap();
        assert!(
            !cache.load_snapshot(&p).unwrap().unwrap().tree.nodes[0]
                .scan
                .uncertain()
        );
    }

    #[test]
    fn rollback_and_older_scans_cannot_replace_newer_snapshot() {
        let (_dir, options, config) = fixture();
        let older = Cache::new(&options, &config).unwrap().unwrap();
        let old = scan(options.clone(), Arc::default()).unwrap();
        let mut newer = older.clone();
        newer.started += 1;
        fs::write(options.path.join("new"), b"new").unwrap();
        let fresh = scan(options, Arc::default()).unwrap();
        newer.save(&fresh, &Progress::default()).unwrap();
        older.save(&old, &Progress::default()).unwrap();
        {
            let mut conn = newer.open().unwrap();
            let tx = conn.transaction().unwrap();
            tx.execute("DELETE FROM snapshots", []).unwrap();
            // Simulate an interrupted update: Drop rolls back the transaction.
        }
        assert_eq!(
            newer.load(&Progress::default()).unwrap().unwrap().0.nodes[0].total,
            fresh.nodes[0].total
        );
    }

    #[test]
    fn disabled_corrupt_and_invalid_cache_do_not_provide_results() {
        let (_dir, options, mut config) = fixture();
        config.enabled = false;
        assert!(Cache::new(&options, &config).unwrap().is_none());
        assert!(!config.path.as_ref().unwrap().exists());
        config.enabled = true;
        let cache = Cache::new(&options, &config).unwrap().unwrap();
        let tree = scan(options, Arc::default()).unwrap();
        cache.save(&tree, &Progress::default()).unwrap();
        let conn = cache.open().unwrap();
        conn.execute(
            "UPDATE nodes SET name=?1 WHERE id=1",
            [encode(OsStr::new("../escape"))],
        )
        .unwrap();
        assert!(cache.load(&Progress::default()).is_err());
        drop(conn);
        fs::write(&cache.path, b"not SQLite").unwrap();
        assert!(cache.load(&Progress::default()).is_err());
    }

    #[test]
    fn filename_encoding_is_lossless() {
        #[cfg(unix)]
        let name = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(vec![b'a', 0xff, b'z'])
        };
        #[cfg(windows)]
        let name = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[97, 0xd800, 122])
        };
        assert_eq!(decode(encode(&name)).unwrap(), name);
    }
}
