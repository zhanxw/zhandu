use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use std::{
    ffi::OsString,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const BATCH: i64 = 4096;
pub const MAX_ITEMS: usize = 300;

pub fn default_database() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|s| PathBuf::from(s).join("Library/Caches"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|s| Path::new(s).is_absolute())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|s| PathBuf::from(s).join(".cache")));
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    base.map(|p| p.join("zhandu/scans.sqlite3"))
}
pub fn decode(bytes: Vec<u8>) -> Result<OsString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(OsString::from_vec(bytes))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        if !bytes.len().is_multiple_of(2) {
            return Err("Invalid UTF-16 cache path".into());
        }
        Ok(OsString::from_wide(
            &bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| u16::from_le_bytes(b))
                .collect::<Vec<_>>(),
        ))
    }
}
fn encode_path(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str()
            .encode_wide()
            .flat_map(u16::to_le_bytes)
            .collect()
    }
}
fn source(path: &Path) -> Result<Connection> {
    let c = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    c.busy_timeout(Duration::from_millis(50))?;
    let app: i64 = c.pragma_query_value(None, "application_id", |r| r.get(0))?;
    let version: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if app != 0x5A445531 || !(2..=4).contains(&version) {
        return Err(
            "Expected a zhandu schema-v2/v3/v4 cache; run zhandu 0.7.0 or newer first".into(),
        );
    }
    c.execute_batch("PRAGMA query_only=ON; PRAGMA cache_size=-2048;")?;
    Ok(c)
}
#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub id: i64,
    pub root: String,
    pub scope_key: String,
    pub generation: String,
    pub saved: i64,
    pub started: i64,
    pub errors: i64,
    pub interrupted: bool,
    #[serde(skip)]
    pub root_path: PathBuf,
}
fn snapshot(c: &Connection, id: i64) -> Result<Snapshot> {
    let (key, saved, started, errors): (Vec<u8>, i64, i64, i64) = c.query_row(
        "SELECT root_key,saved,started,error_count FROM snapshots WHERE id=?",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let version: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let interrupted = if version >= 4 {
        c.query_row("SELECT interrupted FROM snapshots WHERE id=?", [id], |r| {
            r.get::<_, bool>(0)
        })?
    } else {
        false
    };
    let key: serde_json::Value = serde_json::from_slice(&key)?;
    if key[0].as_str() != Some(std::env::consts::OS) {
        return Err("Cache belongs to another operating system".into());
    }
    let bytes: Vec<u8> = serde_json::from_value(key[1].clone())?;
    let root_path = PathBuf::from(decode(bytes)?);
    if !root_path.is_absolute() {
        return Err("Cache root must be absolute".into());
    }
    Ok(Snapshot {
        id,
        root: root_path.to_string_lossy().into_owned(),
        scope_key: key.to_string(),
        generation: format!("{started}:{saved}:{id}:{interrupted}:{errors}"),
        root_path,
        saved,
        started,
        errors,
        interrupted,
    })
}
pub fn snapshots(path: &Path) -> Result<Vec<Snapshot>> {
    let c = source(path)?;
    let mut stmt =
        c.prepare("SELECT id FROM snapshots ORDER BY saved DESC,started DESC LIMIT 100")?;
    stmt.query_map([], |r| r.get::<_, i64>(0))?
        .map(|id| snapshot(&c, id?))
        .collect()
}

pub struct Store {
    pub db: Connection,
    _file: tempfile::NamedTempFile,
    pub snapshot: Snapshot,
    filter: (String, String),
    users: Vec<serde_json::Value>,
    groups: Vec<serde_json::Value>,
}
impl Store {
    /// Construct arguments only from a validated saved scan, never a browser-supplied path.
    pub fn rescan_command(
        database: &Path,
        id: i64,
        scanner: &Path,
    ) -> Result<std::process::Command> {
        let c = source(database)?;
        let snap = snapshot(&c, id)?;
        let key: serde_json::Value = serde_json::from_str(&snap.scope_key)?;
        let mut command = std::process::Command::new(scanner);
        command.arg("--scan-only").arg("--cache-db").arg(database);
        if key[3].as_bool().ok_or("Invalid filesystem option")? {
            command.arg("--one-file-system");
        }
        let excludes: Vec<Vec<u8>> = serde_json::from_value(key[4].clone())?;
        for name in excludes {
            let mut argument = OsString::from("--exclude=");
            argument.push(decode(name)?);
            command.arg(argument);
        }
        command.arg("--").arg(snap.root_path);
        Ok(command)
    }

    #[cfg(test)]
    pub fn import(path: &Path, id: i64, progress: &dyn Fn(String)) -> Result<Self> {
        Self::import_progress(
            path,
            id,
            progress,
            "allocated",
            "all",
            "",
            &|_, _, _| {},
            &|| false,
            &|_| {},
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn import_progress(
        path: &Path,
        id: i64,
        progress: &dyn Fn(String),
        metric: &str,
        kind: &str,
        owner: &str,
        publish: &dyn Fn(serde_json::Value, &Connection, &Snapshot),
        cancelled: &dyn Fn() -> bool,
        register: &dyn Fn(&Connection),
    ) -> Result<Self> {
        let mut src = source(path)?;
        register(&src);
        let snap = snapshot(&src, id)?;
        let file = tempfile::NamedTempFile::new()?;
        let mut db = Connection::open(file.path())?;
        register(&db);
        db.execute_batch("PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF; PRAGMA cache_size=-8192; PRAGMA temp_store=FILE;
        CREATE TABLE nodes(id INTEGER PRIMARY KEY,parent INTEGER,name BLOB NOT NULL,uid TEXT,gid TEXT,is_dir INTEGER,symlink INTEGER,dev INTEGER,ino INTEGER,a INTEGER,p INTEGER,ta INTEGER,tp INTEGER,cnt INTEGER);")?;
        let mut last = -1;
        let mut preview = crate::preview::Preview::new();
        let mut published = None;
        loop {
            if cancelled() {
                return Err("Request superseded".into());
            }
            // Never hold a source transaction during aggregation, layout, or metadata reads.
            let read = src.transaction()?;
            let current = snapshot(&read, id)?;
            if current.generation != snap.generation {
                return Err("Snapshot changed during import; refresh to retry".into());
            }
            let mut s=read.prepare("SELECT id,parent,name,uid,gid,is_dir,symlink,dev,ino,allocated,apparent FROM nodes WHERE snapshot=? AND id>? ORDER BY id LIMIT ?")?;
            let mut rows = s.query(params![id, last, BATCH])?;
            let tx = db.transaction()?;
            let mut insert =
                tx.prepare("INSERT INTO nodes VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,1)")?;
            let before = last;
            while let Some(r) = rows.next()? {
                let n: i64 = r.get(0)?;
                let parent: Option<i64> = r.get(1)?;
                let name: Vec<u8> = r.get(2)?;
                let a: i64 = r.get(9)?;
                let p: i64 = r.get(10)?;
                if n != last + 1
                    || (n == 0 && parent.is_some())
                    || (n > 0 && parent.is_none_or(|v| v < 0 || v >= n))
                    || a < 0
                    || p < 0
                {
                    return Err("Invalid cached node ordering or size".into());
                }
                if n > 0 {
                    let decoded = decode(name.clone())?;
                    let mut parts = Path::new(&decoded).components();
                    if !matches!(parts.next(), Some(Component::Normal(_))) || parts.next().is_some()
                    {
                        return Err("Invalid cached filename".into());
                    }
                }
                insert.execute(params![
                    n,
                    parent,
                    name,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, bool>(5)?,
                    r.get::<_, bool>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    a,
                    p,
                    a,
                    p
                ])?;
                let matched = match kind {
                    "uid" => r.get::<_, String>(3)? == owner,
                    "gid" => r.get::<_, String>(4)? == owner,
                    _ => true,
                };
                if matched {
                    preview.observe(
                        n,
                        if metric == "apparent" { p } else { a },
                        !r.get::<_, bool>(5)? && !r.get::<_, bool>(6)?,
                    );
                }
                last = n;
            }
            drop(insert);
            tx.commit()?;
            drop(rows);
            drop(s);
            read.commit()?;
            progress(format!("Importing snapshot · {} entries", last + 1));
            if published.is_none_or(|t: Instant| t.elapsed() >= Duration::from_millis(500))
                || last == before
            {
                publish(
                    preview.value(&db, &snap, metric, kind, owner, last + 1, last == before)?,
                    &db,
                    &snap,
                );
                published = Some(Instant::now());
            }
            if last == before {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if last < 0 {
            return Err("Snapshot has no entries".into());
        }
        drop(src);
        if cancelled() {
            return Err("Request superseded".into());
        }
        progress("Indexing private viewer database".into());
        #[cfg(debug_assertions)]
        if let Ok(delay) = std::env::var("ZHANDU_VIS_TEST_INDEX_DELAY_MS")
            && let Ok(ms) = delay.parse::<u64>()
        {
            for _ in 0..ms.min(15000) / 20 {
                if cancelled() {
                    return Err("Request superseded".into());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        db.execute_batch(
            "CREATE INDEX parent_idx ON nodes(parent); CREATE INDEX dirs_idx ON nodes(is_dir,id);",
        )?;
        let invalid:i64=db.query_row("SELECT count(*) FROM nodes n LEFT JOIN nodes p ON n.parent=p.id WHERE (n.id=0 AND n.is_dir!=1) OR (n.id>0 AND (p.id IS NULL OR p.is_dir!=1))",[],|r|r.get(0))?;
        if invalid != 0 {
            return Err("Invalid cached directory hierarchy".into());
        }
        let mut store = Self {
            db,
            _file: file,
            snapshot: snap,
            filter: ("initial".into(), String::new()),
            users: vec![],
            groups: vec![],
        };
        store.filter(kind, owner, progress)?;

        store.users = store.owners("uid")?;
        store.groups = store.owners("gid")?;
        Ok(store)
    }
    pub fn filter(&mut self, kind: &str, owner: &str, progress: &dyn Fn(String)) -> Result<()> {
        if self.filter == (kind.to_owned(), owner.to_owned()) {
            return Ok(());
        }
        let condition = match kind {
            "all" => "1",
            "uid" => "uid=?1",
            "gid" => "gid=?1",
            _ => return Err("Invalid owner filter".into()),
        };
        progress("Aggregating sizes in private viewer database".into());
        self.db
            .execute_batch("DROP INDEX IF EXISTS ranked_a; DROP INDEX IF EXISTS ranked_p;")?;
        let tx = self.db.transaction()?;
        let sql = format!(
            "UPDATE nodes SET ta=CASE WHEN {condition} THEN a ELSE 0 END,tp=CASE WHEN {condition} THEN p ELSE 0 END,cnt=CASE WHEN {condition} THEN 1 ELSE 0 END"
        );
        if kind == "all" {
            tx.execute(&sql, [])?;
        } else {
            tx.execute(&sql, [owner])?;
        }
        let mut before = i64::MAX;
        loop {
            let ids = tx
                .prepare(
                    "SELECT id FROM nodes WHERE is_dir=1 AND id<? ORDER BY id DESC LIMIT 1024",
                )?
                .query_map([before], |r| r.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if ids.is_empty() {
                break;
            }
            let mut update=tx.prepare("UPDATE nodes SET (ta,tp,cnt)=(SELECT nodes.ta+coalesce(sum(c.ta),0),nodes.tp+coalesce(sum(c.tp),0),nodes.cnt+coalesce(sum(c.cnt),0) FROM nodes c WHERE c.parent=nodes.id) WHERE id=?")?;
            for id in ids {
                update.execute([id])?;
                before = id;
            }
        }
        tx.commit()?;
        progress("Indexing filtered view".into());
        self.db.execute_batch("CREATE INDEX ranked_a ON nodes(parent,ta DESC,id); CREATE INDEX ranked_p ON nodes(parent,tp DESC,id);")?;
        self.filter = (kind.into(), owner.into());
        Ok(())
    }
    fn owners(&self, column: &str) -> Result<Vec<serde_json::Value>> {
        let mut q = self.db.prepare(&format!(
            "SELECT {column},sum(a) FROM nodes GROUP BY {column} ORDER BY sum(a) DESC LIMIT 200"
        ))?;
        Ok(q.query_map([], |r| {
            Ok(serde_json::json!({"id":r.get::<_,String>(0)?,"bytes":r.get::<_,i64>(1)?}))
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    fn entry(&self, id: i64) -> Result<Entry> {
        Ok(self.db.query_row(
            "SELECT id,name,is_dir,ta,tp,cnt FROM nodes WHERE id=?",
            [id],
            entry_row,
        )?)
    }
    pub fn locate(&self, path: &Path) -> Result<i64> {
        let Ok(relative) = path.strip_prefix(&self.snapshot.root_path) else {
            return Ok(0);
        };
        let mut id = 0;
        for component in relative.components() {
            let mut stmt = self
                .db
                .prepare("SELECT id,name FROM nodes WHERE parent=? AND is_dir=1")?;
            let rows =
                stmt.query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
            let mut found = None;
            for row in rows {
                let (child, name) = row?;
                if decode(name)? == component.as_os_str() {
                    found = Some(child);
                    break;
                }
            }
            match found {
                Some(child) => id = child,
                None => break,
            }
        }
        Ok(id)
    }
    pub fn path(&self, id: i64) -> Result<PathBuf> {
        native_path(&self.db, &self.snapshot, id)
    }
    pub fn view(&self, id: i64, metric: &str, files: bool) -> Result<serde_json::Value> {
        let metric = if metric == "apparent" { "tp" } else { "ta" };
        let mut budget = MAX_ITEMS;
        let tree = self.branch(id, metric, 0, &mut budget)?;
        let mut crumbs = Vec::new();
        let mut current = Some(id);
        while let Some(i) = current {
            let e = self.entry(i)?;
            crumbs.push(
                serde_json::json!({"id":i,"name":if i==0 {self.snapshot.root.clone()}else{e.name}}),
            );
            current = self
                .db
                .query_row("SELECT parent FROM nodes WHERE id=?", [i], |r| {
                    r.get::<_, Option<i64>>(0)
                })?;
            if crumbs.len() > 4096 {
                return Err("Path is too deep".into());
            }
        }
        crumbs.reverse();
        let mut large = Vec::new();
        if files {
            let sql = format!(
                "WITH RECURSIVE dirs(id) AS (SELECT ?1 UNION ALL SELECT n.id FROM nodes n JOIN dirs d ON n.parent=d.id WHERE n.is_dir=1) SELECT n.id,n.name,n.is_dir,n.ta,n.tp,n.cnt FROM nodes n JOIN dirs d ON n.parent=d.id WHERE n.is_dir=0 AND n.symlink=0 AND n.{metric}>0 ORDER BY n.{metric} DESC,n.id LIMIT 512"
            );
            large = self
                .db
                .prepare(&sql)?
                .query_map([id], entry_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for entry in &mut large {
                entry.path = Some(self.path(entry.id)?.to_string_lossy().into_owned());
            }
        }
        Ok(
            serde_json::json!({"directory_key":encode_path(&self.path(id)?),"snapshot":self.snapshot,"tree":tree,"breadcrumbs":crumbs,"users":self.users,"groups":self.groups,"files":large,"max_items":MAX_ITEMS,"file_limit":512,"filter":{"kind":self.filter.0,"owner":self.filter.1}}),
        )
    }
    pub fn top_view(
        &self,
        mut value: serde_json::Value,
        id: i64,
        metric: &str,
    ) -> Result<serde_json::Value> {
        let files: Vec<Entry> = serde_json::from_value(value["files"].clone())?;
        let tree = crate::preview::selected_tree(&self.db, id, &files)?;
        value["scope_bytes"] = value["tree"][metric].clone();
        value["tree"] = serde_json::to_value(tree)?;
        value["top"] = true.into();
        value["selection_complete"] = true.into();
        Ok(value)
    }
    fn branch(&self, id: i64, metric: &str, depth: usize, budget: &mut usize) -> Result<Entry> {
        let mut root = self.entry(id)?;
        if !root.directory || depth >= 3 || *budget < 2 {
            return Ok(root);
        }
        let limit = (*budget).min(24);
        let sql = format!(
            "SELECT id,name,is_dir,ta,tp,cnt FROM nodes WHERE parent=? AND {metric}>0 ORDER BY {metric} DESC,id LIMIT ?"
        );
        let children = self
            .db
            .prepare(&sql)?
            .query_map(params![id, limit as i64], entry_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        *budget -= children.len();
        let mut a = 0;
        let mut p = 0;
        let mut count = 0;
        for child in children {
            a += child.allocated;
            p += child.apparent;
            count += child.count;
            root.children
                .push(self.branch(child.id, metric, depth + 1, budget)?);
        }
        let rest_a = root.allocated - a;
        let rest_p = root.apparent - p;
        let rest_count = root.count - count;
        if rest_a > 0 || rest_p > 0 {
            root.children.push(Entry {
                id: -1,
                name: format!("Other / directory overhead ({rest_count} entries)"),
                allocated: rest_a,
                apparent: rest_p,
                count: rest_count,
                directory: false,
                children: vec![],
                modified: None,
                path: None,
            });
        }
        Ok(root)
    }
}
pub fn native_path(db: &Connection, snapshot: &Snapshot, id: i64) -> Result<PathBuf> {
    let mut id = id;
    let mut parts = Vec::new();
    while id != 0 {
        if parts.len() > 4096 {
            return Err("Path is too deep".into());
        }
        let (parent, name): (i64, Vec<u8>) =
            db.query_row("SELECT parent,name FROM nodes WHERE id=?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        parts.push(decode(name)?);
        id = parent;
    }
    let mut path = snapshot.root_path.clone();
    for p in parts.into_iter().rev() {
        path.push(p);
    }
    Ok(path)
}
pub fn metadata_plan(
    db: &Connection,
    snapshot: &Snapshot,
    value: &serde_json::Value,
) -> Result<crate::metadata::Plan> {
    let files = value["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let id = e["id"].as_i64().unwrap();
            let identity = db.query_row("SELECT dev,ino FROM nodes WHERE id=?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
            Ok(crate::metadata::File {
                id,
                key: (native_path(db, snapshot, id)?, identity),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(crate::metadata::Plan {
        root: snapshot.root_path.clone(),
        files,
    })
}
pub fn display_name(bytes: Vec<u8>) -> String {
    decode(bytes)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "[invalid filename]".into())
}
pub fn read_entry(db: &Connection, id: i64) -> rusqlite::Result<Entry> {
    db.query_row(
        "SELECT id,name,is_dir,ta,tp,cnt FROM nodes WHERE id=?",
        [id],
        entry_row,
    )
}
fn entry_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
    let bytes: Vec<u8> = r.get(1)?;
    let name = decode(bytes)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "[invalid filename]".into());
    Ok(Entry {
        id: r.get(0)?,
        name,
        directory: r.get(2)?,
        allocated: r.get(3)?,
        apparent: r.get(4)?,
        count: r.get(5)?,
        children: vec![],
        modified: None,
        path: None,
    })
}
#[derive(Clone, Serialize, serde::Deserialize)]
pub struct Entry {
    pub id: i64,
    pub name: String,
    pub directory: bool,
    pub allocated: i64,
    pub apparent: i64,
    pub count: i64,
    pub children: Vec<Entry>,
    pub modified: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}
pub fn live_mtime(root: &Path, path: &Path, identity: (i64, i64)) -> Option<u64> {
    // Do not follow paths replaced with symlinks since the scan. Results remain live, best-effort metadata.
    let rel = path.strip_prefix(root).ok()?;
    let mut check = root.to_path_buf();
    if std::fs::symlink_metadata(&check)
        .ok()?
        .file_type()
        .is_symlink()
    {
        return None;
    }
    let mut file_metadata = None;
    for part in rel.components() {
        check.push(part);
        let metadata = std::fs::symlink_metadata(&check).ok()?;
        if metadata.file_type().is_symlink() {
            return None;
        }
        file_metadata = Some(metadata);
    }
    let meta = file_metadata?;
    if !meta.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (meta.dev() as i64, meta.ino() as i64) != identity {
            return None;
        }
    }
    #[cfg(windows)]
    let _ = identity;
    meta.modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|t| t.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("source.sqlite3");
        let c = Connection::open(&path).unwrap();
        c.execute_batch("PRAGMA application_id=0x5A445531; PRAGMA user_version=3;
          CREATE TABLE snapshots(id INTEGER PRIMARY KEY,root_key BLOB,saved INTEGER,started INTEGER,error_count INTEGER);
          CREATE TABLE nodes(snapshot INTEGER,id INTEGER,parent INTEGER,name BLOB,uid TEXT,gid TEXT,is_dir INTEGER,symlink INTEGER,dev INTEGER,ino INTEGER,allocated INTEGER,apparent INTEGER,PRIMARY KEY(snapshot,id));").unwrap();
        #[cfg(unix)]
        let bytes = {
            use std::os::unix::ffi::OsStrExt;
            temp.path().as_os_str().as_bytes().to_vec()
        };
        #[cfg(windows)]
        let bytes = {
            use std::os::windows::ffi::OsStrExt;
            temp.path()
                .as_os_str()
                .encode_wide()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        let key = serde_json::to_vec(&serde_json::json!([std::env::consts::OS, bytes])).unwrap();
        c.execute("INSERT INTO snapshots VALUES (1,?,1,1,0)", [key])
            .unwrap();
        for (id, parent, name, owner, dir, a, p) in [
            (0, None, "root", "1", true, 10, 20),
            (1, Some(0), "sub", "1", true, 10, 20),
            (2, Some(1), "large", "2", false, 100, 200),
            (3, Some(0), "small", "1", false, 5, 10),
            (4, Some(0), "hardlink", "2", false, 0, 0),
        ] {
            #[cfg(unix)]
            let name = name.as_bytes().to_vec();
            #[cfg(windows)]
            let name = name
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            c.execute(
                "INSERT INTO nodes VALUES (1,?,?,?,?,?,?,0,0,0,?,?)",
                params![id, parent, name, owner, "9", dir, a, p],
            )
            .unwrap();
        }
        (temp, path)
    }
    #[test]
    fn aggregate_filter_and_read_only_source() {
        let (_temp, path) = fixture();
        let before = std::fs::read(&path).unwrap();
        let mut store = Store::import(&path, 1, &|_| {}).unwrap();
        assert_eq!(store.entry(0).unwrap().allocated, 125);
        assert_eq!(store.entry(1).unwrap().allocated, 110);
        let view = store.view(0, "allocated", true).unwrap();
        assert_eq!(view["files"].as_array().unwrap().len(), 2);
        store.filter("uid", "2", &|_| {}).unwrap();
        assert_eq!(store.entry(0).unwrap().allocated, 100);
        assert_eq!(store.entry(0).unwrap().count, 2);
        store.filter("gid", "9", &|_| {}).unwrap();
        assert_eq!(store.entry(0).unwrap().allocated, 125);
        store.filter("uid", "missing", &|_| {}).unwrap();
        assert_eq!(store.entry(0).unwrap().allocated, 0);
        assert_eq!(std::fs::read(path).unwrap(), before);
    }
    #[test]
    fn progressive_selection_filters_and_preserves_ancestors() {
        let (_temp, path) = fixture();
        let previews = std::cell::RefCell::new(Vec::new());
        let store = Store::import_progress(
            &path,
            1,
            &|_| {},
            "apparent",
            "uid",
            "2",
            &|v, _, _| previews.borrow_mut().push(v),
            &|| false,
            &|_| {},
        )
        .unwrap();
        let previews = previews.borrow();
        let last = previews.last().unwrap();
        assert_eq!(last["selection_complete"], true);
        assert_eq!(last["scope_bytes"], 200);
        assert_eq!(last["files"].as_array().unwrap().len(), 1);
        assert_eq!(last["tree"]["children"][0]["name"], "sub");
        assert_eq!(last["tree"]["children"][0]["apparent"], 200);
        let value = store
            .top_view(store.view(0, "apparent", true).unwrap(), 0, "apparent")
            .unwrap();
        assert_eq!(value["tree"]["apparent"], 200);
        assert_eq!(value["scope_bytes"], 200);
    }
    #[test]
    fn cancelled_import_does_not_publish() {
        let (_temp, path) = fixture();
        assert!(
            Store::import_progress(
                &path,
                1,
                &|_| {},
                "allocated",
                "all",
                "",
                &|_, _, _| panic!("cancelled import published"),
                &|| true,
                &|_| {},
            )
            .is_err()
        );
    }
    #[test]
    fn reject_traversal_and_unknown_schema() {
        let (_temp, path) = fixture();
        let c = Connection::open(&path).unwrap();
        #[cfg(unix)]
        let bad = b"../outside".to_vec();
        #[cfg(windows)]
        let bad = "../outside"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        c.execute("UPDATE nodes SET name=? WHERE id=1", [bad])
            .unwrap();
        assert!(Store::import(&path, 1, &|_| {}).is_err());
        c.pragma_update(None, "user_version", 99).unwrap();
        assert!(snapshots(&path).is_err());
    }
    #[test]
    fn reads_released_v070_schema_without_migrating_it() {
        let (_temp, path) = fixture();
        let c = Connection::open(&path).unwrap();
        c.pragma_update(None, "user_version", 2).unwrap();
        drop(c);
        let before = std::fs::read(&path).unwrap();
        let store = Store::import(&path, 1, &|_| {}).unwrap();
        assert_eq!(store.entry(0).unwrap().allocated, 125);
        assert_eq!(std::fs::read(path).unwrap(), before);
    }

    #[test]
    fn rejects_snapshot_replaced_between_batches() {
        let (_temp, path) = fixture();
        let changed = std::sync::atomic::AtomicBool::new(false);
        let result = Store::import(&path, 1, &|message| {
            if message.starts_with("Importing")
                && !changed.swap(true, std::sync::atomic::Ordering::Relaxed)
            {
                let writer = Connection::open(&path).unwrap();
                writer
                    .execute("UPDATE snapshots SET started=2", [])
                    .unwrap();
            }
        });
        assert!(
            result
                .err()
                .unwrap()
                .to_string()
                .contains("Snapshot changed")
        );
    }

    #[test]
    fn aggregation_keeps_other_bytes_exact() {
        let (_temp, path) = fixture();
        let c = Connection::open(&path).unwrap();
        for id in 5..1000 {
            #[cfg(unix)]
            let name = format!("file-{id}").into_bytes();
            #[cfg(windows)]
            let name = format!("file-{id}")
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            c.execute(
                "INSERT INTO nodes VALUES (1,?,0,?,'1','9',0,0,0,0,1,1)",
                params![id, name],
            )
            .unwrap();
        }
        let store = Store::import(&path, 1, &|_| {}).unwrap();
        let view = store.view(0, "allocated", false).unwrap();
        let children = view["tree"]["children"].as_array().unwrap();
        assert!(children.len() <= 25);
        assert_eq!(
            children
                .iter()
                .map(|e| e["allocated"].as_i64().unwrap())
                .sum::<i64>(),
            1120
        );
    }
    #[test]
    fn v4_interrupted_snapshots_are_distinct_from_completed_generations() {
        let (_temp, path) = fixture();
        let c = Connection::open(&path).unwrap();
        c.execute_batch("ALTER TABLE snapshots ADD COLUMN interrupted INTEGER NOT NULL DEFAULT 0; PRAGMA user_version=4").unwrap();
        let complete = snapshots(&path).unwrap().remove(0);
        c.execute("UPDATE snapshots SET interrupted=1", []).unwrap();
        let partial = snapshots(&path).unwrap().remove(0);
        assert!(partial.interrupted);
        assert_ne!(complete.generation, partial.generation);
        let store = Store::import(&path, partial.id, &|_| {}).unwrap();
        assert!(store.snapshot.interrupted);
    }
}
