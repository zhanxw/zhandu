//! Bounded top-file selection; all work uses the viewer's private database.
use crate::data::{Entry, Snapshot};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

pub struct Preview {
    heap: BinaryHeap<Reverse<(i64, Reverse<i64>)>>,
    pub bytes: i64,
}
impl Preview {
    pub fn new() -> Self {
        Self {
            heap: BinaryHeap::new(),
            bytes: 0,
        }
    }
    pub fn observe(&mut self, id: i64, size: i64, file: bool) {
        self.bytes += size;
        if file && size > 0 {
            self.heap.push(Reverse((size, Reverse(id))));
            if self.heap.len() > 512 {
                self.heap.pop();
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn value(
        &self,
        db: &Connection,
        snapshot: &Snapshot,
        metric: &str,
        kind: &str,
        owner: &str,
        processed: i64,
        complete: bool,
    ) -> rusqlite::Result<Value> {
        let mut ranked: Vec<_> = self
            .heap
            .iter()
            .map(|Reverse((size, Reverse(id)))| (*size, *id))
            .collect();
        ranked.sort_by_key(|(size, id)| (Reverse(*size), *id));
        let mut files = ranked
            .iter()
            .map(|(_, id)| crate::data::read_entry(db, *id))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for file in &mut files {
            file.path = Some(
                crate::data::native_path(db, snapshot, file.id)
                    .map_err(rusqlite::Error::ToSqlConversionFailure)?
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        let tree = selected_tree(db, 0, &files)?;
        Ok(
            json!({"snapshot":snapshot,"tree":tree,"files":files,"breadcrumbs":[{"id":0,"name":snapshot.root}],"users":[],"groups":[],"filter":{"kind":kind,"owner":owner},"preview":true,"selection_complete":complete,"processed":processed,"scope_bytes":self.bytes,"top":true,"metric":metric}),
        )
    }
}

/// Retain at most three ancestor levels per selected file. Deeper ancestry is
/// represented by the leaf's relative path, bounding both JSON and chart size.
pub fn selected_tree(db: &Connection, root: i64, files: &[Entry]) -> rusqlite::Result<Entry> {
    let mut entries = BTreeMap::new();
    let mut children: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut top = crate::data::read_entry(db, root)?;
    top.allocated = 0;
    top.apparent = 0;
    top.count = 0;
    entries.insert(root, top);
    for file in files {
        let mut chain = vec![];
        let mut current = file.id;
        while current != root {
            if chain.len() > 4096 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let parent: i64 =
                db.query_row("SELECT parent FROM nodes WHERE id=?", [current], |r| {
                    r.get(0)
                })?;
            chain.push(current);
            current = parent;
        }
        chain.reverse();
        let mut parent = root;
        for id in chain.iter().take(chain.len().saturating_sub(1).min(3)) {
            if !entries.contains_key(id) {
                let mut e = crate::data::read_entry(db, *id)?;
                e.allocated = 0;
                e.apparent = 0;
                e.count = 0;
                entries.insert(*id, e);
                children.entry(parent).or_default().push(*id);
            }
            parent = *id;
        }
        let mut leaf = file.clone();
        let names = chain
            .iter()
            .map(|id| {
                db.query_row("SELECT name FROM nodes WHERE id=?", params![id], |r| {
                    r.get::<_, Vec<u8>>(0)
                })
                .map(crate::data::display_name)
            })
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if leaf.path.is_none() {
            leaf.path = Some(names.join("/"));
        }
        if names.len() > 4 {
            leaf.name = names[3..].join("/");
        }
        entries.insert(file.id, leaf);
        children.entry(parent).or_default().push(file.id);
    }
    fn build(
        id: i64,
        entries: &mut BTreeMap<i64, Entry>,
        children: &BTreeMap<i64, Vec<i64>>,
    ) -> Entry {
        let mut e = entries.remove(&id).unwrap();
        if let Some(ids) = children.get(&id) {
            for id in ids {
                let c = build(*id, entries, children);
                e.allocated += c.allocated;
                e.apparent += c.apparent;
                e.count += c.count;
                e.children.push(c);
            }
        }
        e
    }
    Ok(build(root, &mut entries, &children))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_selection_uses_size_then_lowest_id() {
        let mut p = Preview::new();
        for id in 0..2000 {
            p.observe(id, 100, true);
        }
        assert_eq!(p.heap.len(), 512);
        assert!(p.heap.iter().all(|Reverse((_, Reverse(id)))| *id < 512));
        p.observe(9999, 101, true);
        assert!(p.heap.iter().any(|Reverse((_, Reverse(id)))| *id == 9999));
        p.observe(10000, 1000, false);
        assert!(!p.heap.iter().any(|Reverse((_, Reverse(id)))| *id == 10000));
    }
}
