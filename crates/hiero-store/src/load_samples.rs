//! Loading the sample diagrams, and again when the stored ones differ from the app's.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use hiero_core::file::diagram_from_json;
use hiero_core::history::DiagramSnapshot;
use hiero_core::model::DiagramId;
use hiero_core::stored::StoredDiagram;
use rusqlite::params;
use serde_json::Value;

use crate::codec::{SUB_DIAGRAM, break_parent_loops};
use crate::{Imported, Result, SAMPLES, Store, StoreError};

/// The Samples diagram, which opens the others.
pub const SAMPLES_ID: &str = "1e7d8560-be7a-43e4-8718-6818d248de20";

/// The sample diagrams, which the diagram list offers while it's empty, and beside Samples while the
/// stored ones differ.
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
pub(crate) fn with_parents(
    diagrams: Vec<StoredDiagram>,
) -> Vec<(StoredDiagram, Option<DiagramId>)> {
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

/// Each sample's id and the hash of its content, worked out once.
fn sample_hashes() -> &'static [(DiagramId, String)] {
    static HASHES: OnceLock<Vec<(DiagramId, String)>> = OnceLock::new();
    HASHES.get_or_init(|| {
        seed_diagrams()
            .iter()
            .map(|d| (d.meta.id.clone(), DiagramSnapshot::of(d).hash()))
            .collect()
    })
}

impl Store {
    /// The content hash of every diagram, by id.
    fn content_hashes(&self) -> Result<HashMap<DiagramId, String>> {
        let mut statement = self.conn.prepare("SELECT id, content_hash FROM diagrams")?;
        let rows = statement.query_map([], |row| Ok((DiagramId(row.get(0)?), row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether the samples have been loaded, and any is missing now or isn't the app's: one
    /// that was changed, or that a newer version of the app changed.
    pub fn samples_differ(&self) -> Result<bool> {
        if !self.exists(&DiagramId(SAMPLES_ID.to_owned()))? {
            return Ok(false);
        }
        let stored = self.content_hashes()?;
        Ok(sample_hashes()
            .iter()
            .any(|(id, hash)| stored.get(id) != Some(hash)))
    }

    /// Adds the sample diagrams that aren't here, and replaces those that differ, each keeping
    /// what it was as a version. A sample that another opens is a sub diagram of the first to
    /// open it, and one already here moves there. Nothing is loaded when a diagram of another
    /// type has a sample's id. Returns the samples added or replaced.
    pub fn load_samples(&mut self) -> Result<Vec<Imported>> {
        let samples = with_parents(seed_diagrams());
        for (sample, _) in &samples {
            self.check_import_type(sample)?;
        }
        let stored = self.content_hashes()?;
        let mut loaded = Vec::new();
        for (sample, parent) in &samples {
            let id = &sample.meta.id;
            match stored.get(id) {
                None => {
                    self.create_under(sample, parent.as_ref())?;
                    loaded.push((id, false));
                }
                Some(hash) => {
                    if *hash != DiagramSnapshot::of(sample).hash() {
                        self.save_version(id, Some("Before loading the latest samples"))?;
                        self.save(sample, None)?;
                        loaded.push((id, true));
                    }
                    if let Some(parent) = parent {
                        self.conn.execute(
                            "UPDATE diagrams SET parent_diagram_id = ?2
                             WHERE id = ?1 AND parent_diagram_id IS NOT ?2",
                            params![id.0, parent.0],
                        )?;
                    }
                }
            }
        }
        break_parent_loops(&self.conn)?;
        // Once they're all here: saving a version drops links to diagrams that aren't.
        loaded
            .into_iter()
            .map(|(id, replaced)| {
                if replaced {
                    self.save_version(id, Some("Latest sample"))?;
                }
                let record = self.get(id)?.ok_or(StoreError::NotFound)?;
                Ok(Imported { record, replaced })
            })
            .collect()
    }
}
