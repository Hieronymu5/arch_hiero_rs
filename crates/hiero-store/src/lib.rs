//! SQLite storage for diagrams. One database holds every diagram's current record (saved after
//! every change) and its versions (saved when the user asks). It knows nothing about diagram
//! types: type-specific fields live in JSON `props` columns.
//!
//! The GUI and the MCP server may open the same file at once. Every write takes the revision
//! it expects, so a change made elsewhere in the meantime fails with [`StoreError::Conflict`]
//! rather than being overwritten.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod codec;
pub mod locations;
mod migrations;
mod samples;
mod types;

pub use samples::SAMPLES;
pub use types::{Imported, Record, Result, Status, StoreError, Summary, VersionSummary};

use hiero_core::export::drawio::Stamp;
use hiero_core::file::{SubDiagram, diagram_from_json};
use hiero_core::history::DiagramSnapshot;
use hiero_core::model::{DiagramId, DiagramMeta, now_rfc3339};
use hiero_core::stored::{StoredContent, StoredDiagram};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use crate::codec::{
    SUB_DIAGRAM, break_parent_loops, descendants, drop_dead_links, exists, insert_diagram,
    insert_version, read_record, read_type, status_of, write_record,
};
use crate::migrations::migrations;

/// Where the database lives: the platform's data directory, such as
/// `~/Library/Application Support/ArchHiero/arch-hiero.sqlite3` on macOS.
pub fn default_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "ArchHiero")
        .map(|dirs| dirs.data_dir().join("arch-hiero.sqlite3"))
}

/// The sample diagrams, one of each type, which the diagram list offers while it's empty.
pub fn seed_diagrams() -> Vec<StoredDiagram> {
    SAMPLES
        .iter()
        .filter_map(|text| {
            let sample: Value = serde_json::from_str(text).expect("a sample is JSON");
            diagram_from_json(&sample).ok()
        })
        .collect()
}

/// `diagrams`, each with the diagram it's a sub diagram of: the first other one with an
/// element that opens it. They're put in an order that adds each after its parent; one whose
/// parents would loop has none.
fn with_parents(diagrams: Vec<StoredDiagram>) -> Vec<(StoredDiagram, Option<DiagramId>)> {
    let mut parent_of: BTreeMap<DiagramId, DiagramId> = BTreeMap::new();
    for d in &diagrams {
        let opened = d
            .content
            .elements
            .iter()
            .filter_map(|e| e.props.get(SUB_DIAGRAM)?.as_str());
        for target in opened {
            let target = DiagramId(target.to_owned());
            if target != d.meta.id && diagrams.iter().any(|o| o.meta.id == target) {
                parent_of.entry(target).or_insert_with(|| d.meta.id.clone());
            }
        }
    }
    let mut pending = diagrams;
    let mut ordered: Vec<(StoredDiagram, Option<DiagramId>)> = Vec::new();
    while !pending.is_empty() {
        let added = |id: &DiagramId| ordered.iter().any(|(d, _)| d.meta.id == *id);
        let ready = pending
            .iter()
            .position(|d| parent_of.get(&d.meta.id).is_none_or(added));
        // Only parents that loop are left: the first is added on its own.
        let (index, parent) = match ready {
            Some(i) => (i, parent_of.get(&pending[i].meta.id).cloned()),
            None => (0, None),
        };
        ordered.push((pending.remove(index), parent));
    }
    ordered
}

/// Whether a database is empty or already holds diagrams. A file that isn't SQLite at all
/// fails the query, so it isn't ours either.
fn is_ours(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT count(*) = 0 OR count(*) FILTER (WHERE name = 'diagrams') = 1
         FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        [],
        |row| row.get(0),
    )
    .unwrap_or(false)
}

/// The diagram store.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens (creating if need be) the database at `path`, upgrading its schema.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| {
                StoreError::Migration(format!("can't create {}: {e}", dir.display()))
            })?;
        }
        let conn = Connection::open(path)?;
        // Another app's database would otherwise get our tables added to it.
        if !is_ours(&conn) {
            return Err(StoreError::NotOurs(path.to_owned()));
        }
        Self::setup(conn)
    }

    /// A database that lives only in memory, for tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::setup(Connection::open_in_memory()?)
    }

    fn setup(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // Off while upgrading, so a migration can rebuild a table others refer to, then
        // checked before they're on again.
        conn.pragma_update(None, "foreign_keys", "OFF")?;
        migrations()
            .to_latest(&mut conn)
            .map_err(StoreError::Migration)?;
        let broken: i64 =
            conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })?;
        if broken > 0 {
            return Err(StoreError::Migration(format!(
                "{broken} rows refer to rows that don't exist"
            )));
        }
        conn.pragma_update(None, "foreign_keys", "ON")?;
        break_parent_loops(&conn)?;
        Ok(Self { conn })
    }

    /// A counter that changes when another connection commits, such as the MCP server's.
    pub fn data_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("PRAGMA data_version", [], |row| row.get(0))?)
    }

    /// Adds the sample diagrams when there are no diagrams yet, so they're never added twice.
    /// Returns how many were added.
    pub fn load_samples(&mut self) -> Result<usize> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM diagrams", [], |r| r.get(0))?;
        if count > 0 {
            return Ok(0);
        }
        let seeds = seed_diagrams();
        let n = seeds.len();
        for (diagram, parent) in with_parents(seeds) {
            self.create_under(&diagram, parent.as_ref())?;
        }
        Ok(n)
    }

    /// Every diagram, sorted by name, with its Release/Draft status and the diagram it belongs to.
    pub fn list(&self) -> Result<Vec<Summary>> {
        let mut statement = self.conn.prepare(
            "SELECT d.id, d.type, d.name, d.description, d.created_at, d.updated_at, d.revision,
                    d.content_hash,
                    (SELECT v.content_hash FROM diagram_versions v WHERE v.diagram_id = d.id
                     ORDER BY v.version DESC LIMIT 1),
                    (SELECT MAX(v.version) FROM diagram_versions v WHERE v.diagram_id = d.id),
                    d.parent_diagram_id, d.subtype
             FROM diagrams d ORDER BY d.name COLLATE NOCASE, d.id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<i64>>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, Option<String>>(11)?,
            ))
        })?;
        rows.map(|row| {
            let (
                id,
                ty,
                name,
                description,
                created,
                updated,
                revision,
                hash,
                latest_hash,
                latest,
                parent,
                subtype,
            ) = row?;
            Ok(Summary {
                meta: DiagramMeta {
                    id: DiagramId(id),
                    diagram_type: read_type(&ty)?,
                    name,
                    description,
                    created_at: created,
                    updated_at: updated,
                },
                status: Status {
                    saved: latest_hash.as_deref() == Some(hash.as_str()),
                    latest,
                },
                revision,
                parent: parent.map(DiagramId),
                subtype,
            })
        })
        .collect()
    }

    /// A diagram's current record.
    pub fn get(&self, id: &DiagramId) -> Result<Option<Record>> {
        read_record(&self.conn, id)
    }

    /// A diagram's Release/Draft status.
    pub fn status(&self, id: &DiagramId) -> Result<Status> {
        status_of(&self.conn, id)
    }

    /// Adds a diagram, recording it as version 1.
    pub fn create(&mut self, diagram: &StoredDiagram) -> Result<Record> {
        self.create_under(diagram, None)
    }

    /// Adds a diagram as a sub diagram of `parent`, which deleting deletes it with, or on its
    /// own, recording it as version 1.
    pub fn create_under(
        &mut self,
        diagram: &StoredDiagram,
        parent: Option<&DiagramId>,
    ) -> Result<Record> {
        let tx = self.conn.transaction()?;
        if let Some(parent) = parent
            && !exists(&tx, parent)?
        {
            return Err(StoreError::NotFound);
        }
        let now = now_rfc3339();
        let mut diagram = diagram.clone();
        if diagram.meta.created_at.is_empty() {
            diagram.meta.created_at.clone_from(&now);
        }
        diagram.meta.updated_at.clone_from(&now);
        insert_diagram(&tx, &diagram)?;
        if let Some(parent) = parent {
            tx.execute(
                "UPDATE diagrams SET parent_diagram_id = ?2 WHERE id = ?1",
                params![diagram.meta.id.0, parent.0],
            )?;
        }
        insert_version(&tx, &diagram, None)?;
        let record = read_record(&tx, &diagram.meta.id)?.ok_or(StoreError::NotFound)?;
        tx.commit()?;
        Ok(record)
    }

    /// Replaces a diagram's current record with `diagram`: its name, description, colours,
    /// and content. The type and creation date are kept. Fails with `Conflict` when
    /// `expected_revision` is given and the stored one differs.
    pub fn save(
        &mut self,
        diagram: &StoredDiagram,
        expected_revision: Option<i64>,
    ) -> Result<Record> {
        let tx = self.conn.transaction()?;
        let current = read_record(&tx, &diagram.meta.id)?.ok_or(StoreError::NotFound)?;
        if expected_revision.is_some_and(|r| r != current.revision) {
            return Err(StoreError::Conflict);
        }
        let mut next = current.diagram.clone();
        DiagramSnapshot::of(diagram).apply_to(&mut next);
        write_record(&tx, &next, current.revision)?;
        let record = read_record(&tx, &next.meta.id)?.ok_or(StoreError::NotFound)?;
        tx.commit()?;
        Ok(record)
    }

    /// Deletes a diagram and its versions, with its sub diagrams and theirs. Returns every
    /// diagram deleted, the given one first.
    pub fn delete(&mut self, id: &DiagramId) -> Result<Vec<DiagramId>> {
        let tx = self.conn.transaction()?;
        let deleted = descendants(&tx, id)?;
        let changed = tx.execute("DELETE FROM diagrams WHERE id = ?1", params![id.0])?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        tx.commit()?;
        Ok(deleted)
    }

    /// A diagram's sub diagrams, and theirs: what deleting it deletes with it.
    pub fn sub_diagrams(&self, id: &DiagramId) -> Result<Vec<DiagramId>> {
        Ok(descendants(&self.conn, id)?.into_iter().skip(1).collect())
    }

    /// A diagram's sub diagrams, and theirs, each with the diagram it's a sub diagram of:
    /// parents before their sub diagrams, and sorted by name among those as deep.
    pub fn sub_diagram_tree(&self, id: &DiagramId) -> Result<Vec<(DiagramId, DiagramId)>> {
        let mut statement = self.conn.prepare(
            "WITH RECURSIVE below(id, parent, depth) AS (
               SELECT id, parent_diagram_id, 0 FROM diagrams WHERE id = ?1
               UNION SELECT d.id, d.parent_diagram_id, b.depth + 1
                 FROM diagrams d JOIN below b ON d.parent_diagram_id = b.id
             )
             SELECT b.id, b.parent FROM below b JOIN diagrams d ON d.id = b.id
             WHERE b.depth > 0
             ORDER BY b.depth, d.name COLLATE NOCASE, b.id",
        )?;
        let rows = statement.query_map(params![id.0], |row| {
            Ok((DiagramId(row.get(0)?), DiagramId(row.get(1)?)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A diagram's sub diagrams, and theirs, as they are now, each under its parent, with links
    /// to diagrams that are gone left out: what an export of it takes along. `open` is a
    /// diagram that may have changes not saved yet, used in place of the one stored.
    pub fn sub_diagrams_to_export(
        &self,
        id: &DiagramId,
        open: Option<&StoredDiagram>,
    ) -> Result<Vec<SubDiagram>> {
        let mut subs = Vec::new();
        for (sub, parent) in self.sub_diagram_tree(id)? {
            let current = match open.filter(|o| o.meta.id == sub) {
                Some(open) => Some(open.clone()),
                None => self.get(&sub)?.map(|r| r.diagram),
            };
            if let Some(mut diagram) = current {
                self.drop_dead_links(&mut diagram.content)?;
                subs.push(SubDiagram { parent, diagram });
            }
        }
        Ok(subs)
    }

    /// The stamp for the legend of an export of a diagram as it's stored now, a draft when it
    /// has no status.
    pub fn export_stamp(&self, id: &DiagramId) -> Stamp {
        self.status(id)
            .map_or_else(|_| Stamp::today("Draft"), Status::stamp)
    }

    /// A diagram's own sub diagrams, not theirs, with their names, sorted by name.
    pub fn children(&self, id: &DiagramId) -> Result<Vec<(DiagramId, String)>> {
        let mut statement = self.conn.prepare(
            "SELECT id, name FROM diagrams WHERE parent_diagram_id = ?1
             ORDER BY name COLLATE NOCASE, id",
        )?;
        let rows = statement.query_map(params![id.0], |row| {
            Ok((DiagramId(row.get(0)?), row.get(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether there's a diagram with this id.
    pub fn exists(&self, id: &DiagramId) -> Result<bool> {
        exists(&self.conn, id)
    }

    /// Stops `content`'s elements opening diagrams that don't exist. Returns whether any did.
    pub fn drop_dead_links(&self, content: &mut StoredContent) -> Result<bool> {
        drop_dead_links(&self.conn, content)
    }

    /// Saves a diagram from a file: it replaces the diagram with the same id, every field of
    /// it, or else is added with that id. An existing diagram of another type is refused.
    pub fn import(&mut self, diagram: &StoredDiagram) -> Result<Imported> {
        self.import_under(diagram, None)
    }

    /// Imports a diagram from a file, as `import` does, then the sub diagrams in the file
    /// with it, in order. One that's new is added as a sub diagram of its parent in the file;
    /// one that's here already is replaced and stays where it is. Nothing is imported when
    /// any of them would change a diagram's type. Returns what each import did, the
    /// diagram's first.
    pub fn import_with_sub_diagrams(
        &mut self,
        diagram: &StoredDiagram,
        subs: &[SubDiagram],
    ) -> Result<Vec<Imported>> {
        let all = std::iter::once(diagram).chain(subs.iter().map(|s| &s.diagram));
        for incoming in all {
            self.check_import_type(incoming)?;
        }
        let mut imported = vec![self.import(diagram)?];
        for sub in subs {
            imported.push(self.import_under(&sub.diagram, Some(&sub.parent))?);
        }
        Ok(imported)
    }

    fn check_import_type(&self, diagram: &StoredDiagram) -> Result<Option<Record>> {
        let existing = self.get(&diagram.meta.id)?;
        if let Some(existing) = &existing
            && existing.diagram.meta.diagram_type != diagram.meta.diagram_type
        {
            return Err(StoreError::TypeMismatch {
                name: existing.diagram.meta.name.clone(),
                existing: existing.diagram.meta.diagram_type,
                incoming: diagram.meta.diagram_type,
            });
        }
        Ok(existing)
    }

    /// Imports `diagram`, added under `parent` when it's new.
    fn import_under(
        &mut self,
        diagram: &StoredDiagram,
        parent: Option<&DiagramId>,
    ) -> Result<Imported> {
        match self.check_import_type(diagram)? {
            Some(_) => {
                let record = self.save(diagram, None)?;
                Ok(Imported {
                    record,
                    replaced: true,
                })
            }
            None => {
                let mut fresh = diagram.clone();
                fresh.meta.created_at = String::new();
                let record = self.create_under(&fresh, parent)?;
                Ok(Imported {
                    record,
                    replaced: false,
                })
            }
        }
    }

    /// Records the current record as a new version. Its elements stop opening diagrams that
    /// have been deleted first, in the current record too. Returns the version's number, or
    /// `None` when the latest version already has the same content.
    pub fn save_version(
        &mut self,
        id: &DiagramId,
        description: Option<&str>,
    ) -> Result<Option<i64>> {
        let tx = self.conn.transaction()?;
        let mut record = read_record(&tx, id)?.ok_or(StoreError::NotFound)?;
        if drop_dead_links(&tx, &mut record.diagram.content)? {
            write_record(&tx, &record.diagram, record.revision)?;
        }
        let version = if status_of(&tx, id)?.saved {
            None
        } else {
            Some(insert_version(&tx, &record.diagram, description)?)
        };
        tx.commit()?;
        Ok(version)
    }

    /// A diagram's versions, newest first.
    pub fn list_versions(&self, id: &DiagramId) -> Result<Vec<VersionSummary>> {
        let hash: Option<String> = self
            .conn
            .query_row(
                "SELECT content_hash FROM diagrams WHERE id = ?1",
                params![id.0],
                |r| r.get(0),
            )
            .optional()?;
        let hash = hash.ok_or(StoreError::NotFound)?;
        let mut statement = self.conn.prepare(
            "SELECT version, saved_at, description, content_hash FROM diagram_versions
             WHERE diagram_id = ?1 ORDER BY version DESC",
        )?;
        let rows = statement.query_map(params![id.0], |row| {
            Ok(VersionSummary {
                version: row.get(0)?,
                saved_at: row.get(1)?,
                description: row.get(2)?,
                matches_current: row.get::<_, String>(3)? == hash,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// A version's content, as a diagram with the diagram's id and type.
    pub fn get_version(&self, id: &DiagramId, version: i64) -> Result<Option<StoredDiagram>> {
        let snapshot: Option<String> = self
            .conn
            .query_row(
                "SELECT snapshot FROM diagram_versions WHERE diagram_id = ?1 AND version = ?2",
                params![id.0, version],
                |r| r.get(0),
            )
            .optional()?;
        snapshot
            .map(|text| {
                let value: Value =
                    serde_json::from_str(&text).map_err(|e| StoreError::Corrupt(e.to_string()))?;
                diagram_from_json(&value).map_err(|e| StoreError::Corrupt(e.0))
            })
            .transpose()
    }

    /// Replaces the current record with version `version`'s content and records that as a new
    /// version, described as `description` or "Reverted to vN". Later versions are kept.
    /// Returns the new version's number.
    pub fn revert_to_version(
        &mut self,
        id: &DiagramId,
        version: i64,
        description: Option<&str>,
    ) -> Result<(Record, i64)> {
        let old = self.get_version(id, version)?.ok_or(StoreError::NotFound)?;
        let tx = self.conn.transaction()?;
        let current = read_record(&tx, id)?.ok_or(StoreError::NotFound)?;
        let mut next = current.diagram.clone();
        DiagramSnapshot::of(&old).apply_to(&mut next);
        drop_dead_links(&tx, &mut next.content)?;
        write_record(&tx, &next, current.revision)?;
        let default = format!("Reverted to v{version}");
        let new_version = insert_version(&tx, &next, Some(description.unwrap_or(&default)))?;
        let record = read_record(&tx, id)?.ok_or(StoreError::NotFound)?;
        tx.commit()?;
        Ok((record, new_version))
    }

    /// Deletes one version. Its number isn't used again.
    pub fn delete_version(&mut self, id: &DiagramId, version: i64) -> Result<()> {
        let changed = self.conn.execute(
            "DELETE FROM diagram_versions WHERE diagram_id = ?1 AND version = ?2",
            params![id.0, version],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) struct TempDir(PathBuf);

#[cfg(test)]
impl TempDir {
    pub(crate) fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        let pid = std::process::id();
        loop {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("arch-hiero-store-test-{pid}-{n}"));
            if std::fs::create_dir(&path).is_ok() {
                return Self(path);
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests;
