use hiero_core::file::diagram_to_json;
use hiero_core::model::{DiagramTypeId, ElementId, LineWeight};
use hiero_core::stored::{StoredConnection, StoredElement};
use serde_json::json;

use std::collections::BTreeMap;

use super::*;
use crate::codec::SUB_DIAGRAM;
use crate::codec::{insert_content, parent_of};
use crate::load_samples::with_parents;

mod migrations;
mod samples;
mod sub_diagrams;

fn diagram(id: &str, ty: DiagramTypeId) -> StoredDiagram {
    StoredDiagram {
            meta: DiagramMeta {
                id: id.into(),
                diagram_type: ty,
                name: "Overview".into(),
                description: None,
                created_at: String::new(),
                updated_at: String::new(),
            },
            colors: BTreeMap::new(),
            line_weight: None,
            subtype: None,
            tags: Vec::new(),
            scenes: Vec::new(),
            fields: std::collections::BTreeMap::new(),
            content: StoredContent {
                elements: vec![
                    StoredElement::from_json(&json!({"id": "a", "kind": "actor", "label": "A", "x": 40, "y": 40})).unwrap(),
                    StoredElement::from_json(&json!({"id": "b", "kind": "application", "label": "B", "description": "d", "x": 240, "y": 40, "cloudHosted": true})).unwrap(),
                ],
                connections: vec![
                    StoredConnection::from_json(&json!({"id": "c", "sourceId": "a", "targetId": "b", "label": "uses"})).unwrap(),
                ],
            },
        }
}

#[test]
fn tags_and_scenes_are_kept_in_the_record_and_its_versions() {
    use hiero_core::tags::{DiagramScene, DiagramTag, element_tags, set_element_tags};
    let mut store = Store::open_in_memory().unwrap();
    let record = store
        .create(&diagram("t", DiagramTypeId::Conceptual))
        .unwrap();
    assert!(record.diagram.tags.is_empty());
    let mut tagged = record.diagram.clone();
    tagged.tags = vec![DiagramTag {
        id: "x".into(),
        name: "Phase 1".into(),
    }];
    tagged.scenes = vec![DiagramScene {
        id: "s".into(),
        name: "First".into(),
        tags: vec!["x".into()],
    }];
    set_element_tags(&mut tagged.content.elements[0], vec!["x".into()]);
    store.save(&tagged, Some(record.revision)).unwrap();
    let got = store.get(&"t".into()).unwrap().unwrap().diagram;
    assert_eq!((&got.tags, &got.scenes), (&tagged.tags, &tagged.scenes));
    assert_eq!(element_tags(&got.content.elements[0]), ["x"]);
    // Tags change the content, so it's a draft until a version is saved.
    assert_eq!(store.status(&"t".into()).unwrap().label(), "Draft · v1");
    assert_eq!(store.save_version(&"t".into(), None).unwrap(), Some(2));
    assert_eq!(
        store.get_version(&"t".into(), 2).unwrap().unwrap().tags,
        tagged.tags
    );
    let (reverted, _) = store.revert_to_version(&"t".into(), 1, None).unwrap();
    assert!(reverted.diagram.tags.is_empty() && reverted.diagram.scenes.is_empty());
}

#[test]
fn create_list_get_round_trip() {
    let mut store = Store::open_in_memory().unwrap();
    let created = store
        .create(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    assert_eq!(created.revision, 0);
    let list = store.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].status,
        Status {
            saved: true,
            latest: Some(1)
        }
    );
    let got = store.get(&"d1".into()).unwrap().unwrap();
    assert_eq!(
        got.diagram.content,
        diagram("d1", DiagramTypeId::Conceptual).content
    );
    assert!(!got.diagram.meta.created_at.is_empty());
}

#[test]
fn saving_changes_status_and_checks_revisions() {
    let mut store = Store::open_in_memory().unwrap();
    let record = store
        .create(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    let mut changed = record.diagram.clone();
    changed.meta.name = "Renamed".into();
    let saved = store.save(&changed, Some(record.revision)).unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(store.status(&"d1".into()).unwrap().label(), "Draft · v1");
    // A stale revision is refused.
    assert!(matches!(
        store.save(&changed, Some(0)),
        Err(StoreError::Conflict)
    ));
    // Changing it back matches version 1 again.
    changed.meta.name = "Overview".into();
    store.save(&changed, Some(1)).unwrap();
    assert!(store.status(&"d1".into()).unwrap().saved);
}

#[test]
fn line_weights_are_kept_in_records_and_versions() {
    let mut store = Store::open_in_memory().unwrap();
    let record = store
        .create(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    let mut thin = record.diagram.clone();
    thin.set_line_weight(LineWeight::Thin);
    store.save(&thin, Some(record.revision)).unwrap();
    let got = store.get(&"d1".into()).unwrap().unwrap().diagram;
    assert_eq!(got.line_weight, Some(LineWeight::Thin));
    assert_eq!(store.status(&"d1".into()).unwrap().label(), "Draft · v1");
    assert_eq!(store.save_version(&"d1".into(), None).unwrap(), Some(2));
    let v2 = store.get_version(&"d1".into(), 2).unwrap().unwrap();
    assert_eq!(v2.line_weight(), LineWeight::Thin);
    let (reverted, _) = store.revert_to_version(&"d1".into(), 1, None).unwrap();
    assert_eq!(reverted.diagram.line_weight(), LineWeight::Thick);
}

/// A diagram whose second element opens each of `opens`.
fn opening(id: &str, opens: &[&str]) -> StoredDiagram {
    let mut d = diagram(id, DiagramTypeId::Conceptual);
    d.content.elements.truncate(1);
    for (i, sub) in opens.iter().enumerate() {
        let mut e = d.content.elements[0].clone();
        e.id = format!("x{i}").as_str().into();
        e.props.insert("subDiagramId".into(), json!(sub));
        d.content.elements.push(e);
    }
    d.content.connections.clear();
    d
}

fn parent(store: &Store, id: &str) -> Option<String> {
    parent_of(&store.conn, id).unwrap()
}

fn ids(store: &Store) -> Vec<String> {
    let mut ids: Vec<String> = store
        .list()
        .unwrap()
        .into_iter()
        .map(|s| s.meta.id.0)
        .collect();
    ids.sort();
    ids
}

#[test]
fn saving_a_version_drops_links_to_deleted_diagrams() {
    let mut store = Store::open_in_memory().unwrap();
    store.create(&opening("a", &["b", "gone", ""])).unwrap();
    store.create(&opening("b", &[])).unwrap();
    let links = |d: &StoredDiagram| -> Vec<Option<Value>> {
        d.content
            .elements
            .iter()
            .map(|e| e.props.get(SUB_DIAGRAM).cloned())
            .collect()
    };
    // Created as it came, links and all.
    let before = store.get(&"a".into()).unwrap().unwrap();
    assert_eq!(links(&before.diagram)[2], Some(json!("gone")));
    let version = store.save_version(&"a".into(), None).unwrap();
    assert_eq!(version, Some(2));
    let after = store.get(&"a".into()).unwrap().unwrap();
    assert_eq!(links(&after.diagram), [None, Some(json!("b")), None, None]);
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(
        links(&store.get_version(&"a".into(), 2).unwrap().unwrap()),
        links(&after.diagram)
    );
    assert!(store.status(&"a".into()).unwrap().saved);
    // Saving again finds nothing to do.
    assert_eq!(store.save_version(&"a".into(), None).unwrap(), None);
    // Reverting to the version with the dead link records it without.
    let (reverted, _) = store.revert_to_version(&"a".into(), 1, None).unwrap();
    assert_eq!(links(&reverted.diagram), links(&after.diagram));
}

#[test]
fn versions_revert_forwards_and_numbers_are_not_reused() {
    let mut store = Store::open_in_memory().unwrap();
    let record = store
        .create(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    let mut changed = record.diagram.clone();
    changed.content.elements.pop();
    changed.content.connections.clear();
    store.save(&changed, None).unwrap();
    assert_eq!(
        store.save_version(&"d1".into(), Some("  Fewer  ")).unwrap(),
        Some(2)
    );
    assert_eq!(
        store.save_version(&"d1".into(), None).unwrap(),
        None,
        "already saved"
    );
    let (reverted, version) = store.revert_to_version(&"d1".into(), 1, None).unwrap();
    assert_eq!(version, 3);
    assert_eq!(reverted.diagram.content.elements.len(), 2);
    let versions = store.list_versions(&"d1".into()).unwrap();
    let numbers: Vec<i64> = versions.iter().map(|v| v.version).collect();
    assert_eq!(numbers, [3, 2, 1]);
    assert_eq!(versions[0].description.as_deref(), Some("Reverted to v1"));
    assert_eq!(versions[1].description.as_deref(), Some("Fewer"));
    assert!(versions[0].matches_current && versions[2].matches_current);
    assert!(store.status(&"d1".into()).unwrap().saved);
    // Delete the newest; the next save is v4, not v3.
    store.delete_version(&"d1".into(), 3).unwrap();
    store.delete_version(&"d1".into(), 2).unwrap();
    let mut again = store.get(&"d1".into()).unwrap().unwrap().diagram;
    again.meta.name = "Again".into();
    store.save(&again, None).unwrap();
    assert_eq!(store.save_version(&"d1".into(), None).unwrap(), Some(4));
}

#[test]
fn every_version_deleted_reads_unsaved() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    store.delete_version(&"d1".into(), 1).unwrap();
    assert_eq!(
        store.status(&"d1".into()).unwrap().label(),
        "Draft · no versions"
    );
}

#[test]
fn imports_replace_or_add_and_refuse_type_changes() {
    let mut store = Store::open_in_memory().unwrap();
    let first = store
        .import(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    assert!(!first.replaced);
    let mut again = diagram("d1", DiagramTypeId::Conceptual);
    again.meta.name = "Imported".into();
    let second = store.import(&again).unwrap();
    assert!(second.replaced);
    assert_eq!(second.record.diagram.meta.name, "Imported");
    let error = store
        .import(&diagram("d1", DiagramTypeId::Physical))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "“Imported” is a conceptual diagram, but the file holds a physical diagram."
    );
}

#[test]
fn the_type_cannot_be_changed() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    let result = store
        .conn
        .execute("UPDATE diagrams SET type = 'physical' WHERE id = 'd1'", []);
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("type can't be changed")
    );
}

#[test]
fn deleting_cascades() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    store.delete(&"d1".into()).unwrap();
    let count = |table: &str| -> i64 {
        store
            .conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(
        count("elements") + count("connections") + count("diagram_versions"),
        0
    );
    assert!(matches!(
        store.delete(&"d1".into()),
        Err(StoreError::NotFound)
    ));
}

#[test]
fn two_connections_see_each_others_changes() {
    let dir = TempDir::new();
    let path = dir.path().join("db.sqlite3");
    let mut gui = Store::open(&path).unwrap();
    let mut agent = Store::open(&path).unwrap();
    let record = gui
        .create(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    let before = gui.data_version().unwrap();
    let mut changed = record.diagram.clone();
    changed.meta.name = "By agent".into();
    agent.save(&changed, Some(record.revision)).unwrap();
    assert_ne!(gui.data_version().unwrap(), before);
    // The GUI's stale write is refused rather than overwriting the agent's.
    let mut mine = record.diagram.clone();
    mine.meta.name = "By me".into();
    assert!(matches!(
        gui.save(&mine, Some(record.revision)),
        Err(StoreError::Conflict)
    ));
    assert_eq!(
        gui.get(&"d1".into()).unwrap().unwrap().diagram.meta.name,
        "By agent"
    );
}

#[test]
fn opens_only_its_own_databases() {
    let dir = TempDir::new();
    // A new file, and one already ours, open.
    let ours = dir.path().join("ours.sqlite3");
    drop(Store::open(&ours).unwrap());
    Store::open(&ours).unwrap();
    // Another app's database and a file that isn't SQLite are left alone.
    let theirs = dir.path().join("theirs.sqlite3");
    Connection::open(&theirs)
        .unwrap()
        .execute_batch("CREATE TABLE notes (text TEXT)")
        .unwrap();
    assert!(matches!(Store::open(&theirs), Err(StoreError::NotOurs(_))));
    let text = dir.path().join("notes.txt");
    std::fs::write(&text, "not a database, just some words in a file").unwrap();
    assert!(matches!(Store::open(&text), Err(StoreError::NotOurs(_))));
    assert_eq!(
        std::fs::read_to_string(&text).unwrap(),
        "not a database, just some words in a file"
    );
}
