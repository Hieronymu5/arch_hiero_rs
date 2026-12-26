use hiero_core::file::diagram_to_json;
use hiero_core::model::{DiagramTypeId, ElementId, LineWeight};
use hiero_core::stored::{StoredConnection, StoredElement};
use serde_json::json;

use super::*;
use crate::codec::{insert_content, parent_of};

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
fn diagrams_list_the_diagram_they_were_added_under() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create(&diagram("d1", DiagramTypeId::Conceptual))
        .unwrap();
    store
        .create_under(
            &diagram("d2", DiagramTypeId::Conceptual),
            Some(&"d1".into()),
        )
        .unwrap();
    let list = store.list().unwrap();
    let parent_of = |id: &str| {
        list.iter()
            .find(|s| s.meta.id.as_str() == id)
            .unwrap()
            .parent
            .clone()
    };
    assert_eq!(parent_of("d1"), None);
    assert_eq!(parent_of("d2"), Some("d1".into()));
    assert_eq!(
        store.children(&"d1".into()).unwrap(),
        [(DiagramId::from("d2"), "Overview".to_owned())]
    );
    assert!(matches!(
        store.create_under(
            &diagram("d3", DiagramTypeId::Conceptual),
            Some(&"gone".into())
        ),
        Err(StoreError::NotFound)
    ));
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

#[test]
fn a_canvas_size_is_dropped_and_its_diagrams_stay_saved() {
    // A database from before, with a diagram whose canvas was made bigger, saved as a
    // version with that size.
    let mut conn = Connection::open_in_memory().unwrap();
    migrations().to_version(&mut conn, 13).unwrap();
    let d = diagram("d", DiagramTypeId::Conceptual);
    let mut snapshot = diagram_to_json(&d);
    snapshot["canvasWidth"] = json!(4800);
    snapshot["canvasHeight"] = json!(1600);
    conn.execute(
        "INSERT INTO diagrams (id, type, name, content_hash, created_at, updated_at,
                                   canvas_width, canvas_height, next_version)
             VALUES ('d', 'conceptual', 'Overview', 'old', '', '', 4800, 1600, 2)",
        [],
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    insert_content(&tx, &"d".into(), &d.content).unwrap();
    tx.commit().unwrap();
    conn.execute(
        "INSERT INTO diagram_versions (diagram_id, version, saved_at, content_hash, snapshot)
             VALUES ('d', 1, '', 'old too', ?1)",
        params![snapshot.to_string()],
    )
    .unwrap();
    let store = Store::setup(conn).unwrap();
    let summary = store.list().unwrap().remove(0);
    assert_eq!(summary.status.label(), "Release · v1");
    let version = store.get_version(&"d".into(), 1).unwrap().unwrap();
    assert_eq!(version.content, d.content);
    let kept: String = store
        .conn
        .query_row("SELECT snapshot FROM diagram_versions", [], |r| r.get(0))
        .unwrap();
    assert!(!kept.contains("canvasWidth"));
}

#[test]
fn the_three_c4_types_give_way_to_one_with_a_sub_type() {
    // A database from before, with a diagram of an old C4 type that has a version and a
    // sub diagram, beside a diagram of another type.
    let mut conn = Connection::open_in_memory().unwrap();
    migrations().to_version(&mut conn, 6).unwrap();
    conn.execute_batch(
        "INSERT INTO diagrams (id, type, name, content_hash, created_at, updated_at,
                                   line_weight, canvas_width, canvas_height)
             VALUES ('p', 'conceptual', 'Keep', '', '', '', 'thin', 3000, 2000),
                    ('old', 'c4-container', 'Old', '', '', '', NULL, NULL, NULL);
             INSERT INTO diagrams (id, type, name, content_hash, created_at, updated_at,
                                   parent_diagram_id)
             VALUES ('s', 'physical', 'Sub', '', '', '', 'old');
             INSERT INTO elements (diagram_id, id, ord, kind, label, x, y)
             VALUES ('s', 'e', 0, 'user', 'E', 0, 0),
                    ('old', 'e', 0, 'database', 'DB', 0, 0);
             INSERT INTO diagram_versions (diagram_id, version, saved_at, content_hash, snapshot)
             VALUES ('old', 1, '', '', '{}');",
    )
    .unwrap();
    let mut store = Store::setup(conn).unwrap();
    // The old C4 diagram is gone, with its elements and versions; the rest are kept, the
    // sub diagram now on its own.
    assert!(store.get(&"old".into()).unwrap().is_none());
    let count =
        |store: &Store, sql: &str| -> i64 { store.conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(
        count(
            &store,
            "SELECT count(*) FROM elements WHERE diagram_id = 'old'"
        ),
        0
    );
    assert_eq!(
        count(
            &store,
            "SELECT count(*) FROM diagram_versions WHERE diagram_id = 'old'"
        ),
        0
    );
    let kept = store.get(&"p".into()).unwrap().unwrap().diagram;
    assert_eq!(kept.line_weight, Some(LineWeight::Thin));
    let sub = store.get(&"s".into()).unwrap().unwrap();
    assert_eq!(sub.diagram.content.elements.len(), 1);
    assert_eq!(store.list().unwrap().len(), 2);
    // A C4 diagram keeps its sub type in its record and its versions.
    let mut c4 = diagram("c", DiagramTypeId::C4);
    c4.content = StoredContent::default();
    let record = store.create(&c4).unwrap();
    assert_eq!(record.diagram.subtype(), "context");
    let mut container = record.diagram.clone();
    container.set_subtype("container");
    store.save(&container, Some(record.revision)).unwrap();
    let got = store.get(&"c".into()).unwrap().unwrap().diagram;
    assert_eq!(got.subtype.as_deref(), Some("container"));
    assert_eq!(got.type_label(), "C4 - Container");
    assert_eq!(store.status(&"c".into()).unwrap().label(), "Draft · v1");
    assert_eq!(store.save_version(&"c".into(), None).unwrap(), Some(2));
    let v2 = store.get_version(&"c".into(), 2).unwrap().unwrap();
    assert_eq!(v2.subtype(), "container");
    let (reverted, _) = store.revert_to_version(&"c".into(), 1, None).unwrap();
    assert_eq!(reverted.diagram.subtype, None);
    // A type still can't change.
    assert!(
        store
            .conn
            .execute("UPDATE diagrams SET type = 'c4' WHERE id = 'p'", [])
            .is_err()
    );
}

#[test]
fn medium_line_weights_keep_what_the_old_column_held() {
    // A database from before medium existed, with a thin diagram in it.
    let mut conn = Connection::open_in_memory().unwrap();
    migrations().to_version(&mut conn, 2).unwrap();
    conn.execute_batch(
        "INSERT INTO diagrams (id, type, name, content_hash, created_at, updated_at,
                                   line_weight)
             VALUES ('d1', 'conceptual', 'Old', '', '2026-01-01', '2026-01-01', 'thin')",
    )
    .unwrap();
    let mut store = Store::setup(conn).unwrap();
    let mut got = store.get(&"d1".into()).unwrap().unwrap();
    assert_eq!(got.diagram.line_weight, Some(LineWeight::Thin));
    got.diagram.set_line_weight(LineWeight::Medium);
    store.save(&got.diagram, Some(got.revision)).unwrap();
    let got = store.get(&"d1".into()).unwrap().unwrap().diagram;
    assert_eq!(got.line_weight, Some(LineWeight::Medium));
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
fn deleting_a_diagram_deletes_its_sub_diagrams_and_theirs() {
    let mut store = Store::open_in_memory().unwrap();
    store.create(&opening("top", &["mid"])).unwrap();
    store
        .create_under(&opening("mid", &["leaf"]), Some(&"top".into()))
        .unwrap();
    store
        .create_under(&opening("leaf", &[]), Some(&"mid".into()))
        .unwrap();
    store.create(&opening("other", &["mid"])).unwrap();
    assert_eq!(parent(&store, "mid").as_deref(), Some("top"));
    assert_eq!(parent(&store, "leaf").as_deref(), Some("mid"));
    let mut below = store.sub_diagrams(&"top".into()).unwrap();
    below.sort();
    assert_eq!(below, [DiagramId::from("leaf"), DiagramId::from("mid")]);
    let deleted = store.delete(&"top".into()).unwrap();
    assert_eq!(deleted[0], DiagramId::from("top"));
    assert_eq!(deleted.len(), 3);
    assert_eq!(ids(&store), ["other"]);
    let versions: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM diagram_versions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(versions, 1, "their versions go too");
}

#[test]
fn links_never_change_which_diagram_a_sub_diagram_is_under() {
    let mut store = Store::open_in_memory().unwrap();
    let top = store.create(&opening("top", &["sub"])).unwrap();
    store
        .create_under(&opening("sub", &["top"]), Some(&"top".into()))
        .unwrap();
    store.create(&opening("other", &["sub", "top"])).unwrap();
    // Unlinking keeps it a sub diagram; another diagram linking it doesn't take it over.
    store
        .save(&opening("top", &[]), Some(top.revision))
        .unwrap();
    assert_eq!(parent(&store, "sub").as_deref(), Some("top"));
    assert_eq!(parent(&store, "top"), None);
    assert_eq!(parent(&store, "other"), None);
    // Deleting the linked diagram leaves the diagrams that linked it.
    store.delete(&"sub".into()).unwrap();
    assert_eq!(ids(&store), ["other", "top"]);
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
fn parents_are_filled_in_from_links_made_before_the_column() {
    let mut conn = Connection::open_in_memory().unwrap();
    migrations().to_version(&mut conn, 3).unwrap();
    conn.execute_batch(
        "INSERT INTO diagrams (id, type, name, content_hash, created_at, updated_at)
             VALUES ('a', 'conceptual', 'A', '', '', ''), ('b', 'conceptual', 'B', '', '', ''),
                    ('c', 'conceptual', 'C', '', '', '');
             INSERT INTO elements (diagram_id, id, ord, kind, label, x, y, props)
             VALUES ('a', 'e', 0, 'actor', 'E', 0, 0, '{\"subDiagramId\": \"b\"}'),
                    ('b', 'e', 0, 'actor', 'E', 0, 0, '{\"subDiagramId\": \"a\"}'),
                    ('b', 'f', 1, 'actor', 'F', 0, 0, '{\"subDiagramId\": \"c\"}');",
    )
    .unwrap();
    let store = Store::setup(conn).unwrap();
    assert_eq!(parent(&store, "c").as_deref(), Some("b"));
    // a and b open each other: one of them is left at the top.
    let a = parent(&store, "a");
    let b = parent(&store, "b");
    assert!(a.is_none() != b.is_none(), "{a:?} {b:?}");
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
fn imports_bring_sub_diagrams_under_their_parents() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create(&diagram("top", DiagramTypeId::Conceptual))
        .unwrap();
    let mut named = |id: &str, name: &str, parent: &str| {
        let mut d = diagram(id, DiagramTypeId::Conceptual);
        d.meta.name = name.into();
        store
            .create_under(&d, Some(&DiagramId(parent.into())))
            .unwrap();
    };
    named("b", "Beta", "top");
    named("a", "Alpha", "top");
    named("a1", "Deep", "a");
    let tree = store.sub_diagram_tree(&DiagramId("top".into())).unwrap();
    let pairs: Vec<(&str, &str)> = tree.iter().map(|(i, p)| (i.as_str(), p.as_str())).collect();
    assert_eq!(pairs, [("a", "top"), ("b", "top"), ("a1", "a")]);
    // Into another database: the sub diagrams come back under their parents.
    let subs: Vec<SubDiagram> = tree
        .iter()
        .map(|(id, parent)| SubDiagram {
            parent: parent.clone(),
            diagram: store.get(id).unwrap().unwrap().diagram,
        })
        .collect();
    let top = store
        .get(&DiagramId("top".into()))
        .unwrap()
        .unwrap()
        .diagram;
    let mut other = Store::open_in_memory().unwrap();
    let imported = other.import_with_sub_diagrams(&top, &subs).unwrap();
    assert_eq!(imported.len(), 4);
    assert!(imported.iter().all(|i| !i.replaced));
    assert_eq!(other.sub_diagram_tree(&top.meta.id).unwrap(), tree);
    // Again: each is replaced.
    let again = other.import_with_sub_diagrams(&top, &subs).unwrap();
    assert!(again.iter().all(|i| i.replaced));
    // A sub diagram that would change type stops the whole import.
    let mut wrong = subs.clone();
    wrong[2].diagram.meta.diagram_type = DiagramTypeId::Physical;
    let mut renamed = top.clone();
    renamed.meta.name = "Renamed".into();
    assert!(matches!(
        other.import_with_sub_diagrams(&renamed, &wrong),
        Err(StoreError::TypeMismatch { .. })
    ));
    assert_eq!(
        other.get(&top.meta.id).unwrap().unwrap().diagram.meta.name,
        top.meta.name
    );
}

#[test]
fn exports_take_sub_diagrams_with_unsaved_changes_and_no_dead_links() {
    let mut store = Store::open_in_memory().unwrap();
    let top = DiagramId("top".into());
    store
        .create(&diagram("top", DiagramTypeId::Conceptual))
        .unwrap();
    for (id, parent) in [("a", "top"), ("a1", "a"), ("b", "top")] {
        let mut d = diagram(id, DiagramTypeId::Conceptual);
        d.meta.name = id.into();
        store
            .create_under(&d, Some(&DiagramId(parent.into())))
            .unwrap();
    }
    let names = |subs: &[SubDiagram]| -> Vec<(String, String)> {
        subs.iter()
            .map(|s| (s.parent.0.clone(), s.diagram.meta.name.clone()))
            .collect()
    };
    let pair = |parent: &str, name: &str| (parent.to_owned(), name.to_owned());
    let stored = store.sub_diagrams_to_export(&top, None).unwrap();
    assert_eq!(
        names(&stored),
        [pair("top", "a"), pair("top", "b"), pair("a", "a1")]
    );
    // One open with changes not saved yet goes as it is there.
    let mut open = stored[1].diagram.clone();
    open.meta.name = "b, changed".into();
    let subs = store.sub_diagrams_to_export(&top, Some(&open)).unwrap();
    assert_eq!(
        names(&subs),
        [pair("top", "a"), pair("top", "b, changed"), pair("a", "a1")]
    );
    // The diagram exported isn't one of its own sub diagrams.
    let itself = store.get(&top).unwrap().unwrap().diagram;
    assert_eq!(
        store.sub_diagrams_to_export(&top, Some(&itself)).unwrap(),
        stored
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
fn samples_have_medium_lines() {
    for sample in seed_diagrams() {
        // But the physical sample, drawn thin.
        let expected = if sample.meta.name == "Website Example - Active - Active" {
            LineWeight::Thin
        } else {
            LineWeight::Medium
        };
        assert_eq!(sample.line_weight(), expected, "{}", sample.meta.name);
    }
    assert_eq!(seed_diagrams().len(), SAMPLES.len());
}

#[test]
fn samples_load_once() {
    let mut store = Store::open_in_memory().unwrap();
    assert_eq!(store.load_samples().unwrap(), SAMPLES.len());
    assert_eq!(store.load_samples().unwrap(), 0);
    let names: Vec<String> = store
        .list()
        .unwrap()
        .into_iter()
        .map(|s| s.meta.name)
        .collect();
    assert_eq!(
        names,
        [
            "Arch Hiero - Containers",
            "Arch Hiero - MCP Capabilities",
            "Arch Hiero - MCP Server Components",
            "Arch Hiero - System Context",
            "ArchiMate - Bakery & Coffee Shop",
            "ArchiMate - Billing & Accounting",
            "ArchiMate - E-Commerce Platform",
            "ArchiMate - Insurance (Policy & Claims)",
            "AWS - Cost Optimization",
            "AWS - Operational Excellence",
            "AWS - Performance Efficiency",
            "AWS - Reliability",
            "AWS - Security",
            "AWS - Sustainability",
            "AWS - Well-Architected Framework",
            "AWS Policy Evaluation",
            "Bakery & Coffee Shop",
            "Enterprise Architecture Overview",
            "ERD - Bakery & Coffee Shop",
            "OAuth 2.0 Login",
            "Online Order",
            "Samples",
            "Standard 3 -Tier Application",
            "Travel Agent",
            "Website Example - Active - Active"
        ]
    );
}

#[test]
fn the_samples_diagram_opens_every_other_sample_and_holds_them() {
    let mut store = Store::open_in_memory().unwrap();
    store.load_samples().unwrap();
    let all = store.list().unwrap();
    let samples = all.iter().find(|s| s.meta.name == "Samples").unwrap();
    assert_eq!(samples.parent, None);
    let record = store.get(&samples.meta.id).unwrap().unwrap();
    let opened: Vec<&str> = record
        .diagram
        .content
        .elements
        .iter()
        .filter_map(|e| e.props.get(SUB_DIAGRAM)?.as_str())
        .collect();
    // The AWS pillars and their sub diagrams are opened from the framework's tree, not from
    // Samples.
    let under_aws_framework = |name: &str| {
        (name.starts_with("AWS - ") && name != "AWS - Well-Architected Framework")
            || name == "AWS Policy Evaluation"
    };
    let shown: Vec<&Summary> = all
        .iter()
        .filter(|s| s.meta.id != samples.meta.id && !under_aws_framework(&s.meta.name))
        .collect();
    assert_eq!(opened.len(), shown.len());
    for other in shown {
        assert!(
            opened.contains(&other.meta.id.0.as_str()),
            "{}",
            other.meta.name
        );
        // Each is a sub diagram of Samples, but for the C4 diagrams below the context.
        let below_c4 = other.meta.name.starts_with("Arch Hiero - ")
            && other.meta.diagram_type == DiagramTypeId::C4
            && other.meta.name != "Arch Hiero - System Context";
        if !below_c4 {
            assert_eq!(
                other.parent.as_ref(),
                Some(&samples.meta.id),
                "{}",
                other.meta.name
            );
        }
    }
}

#[test]
fn the_aws_framework_sample_opens_a_diagram_for_each_pillar() {
    let mut store = Store::open_in_memory().unwrap();
    store.load_samples().unwrap();
    let all = store.list().unwrap();
    let framework = all
        .iter()
        .find(|s| s.meta.name == "AWS - Well-Architected Framework")
        .unwrap();
    let record = store.get(&framework.meta.id).unwrap().unwrap();
    let opened: Vec<(&str, &str)> = record
        .diagram
        .content
        .elements
        .iter()
        .filter_map(|e| Some((e.label.as_str(), e.props.get(SUB_DIAGRAM)?.as_str()?)))
        .collect();
    assert_eq!(opened.len(), 6);
    for (pillar, id) in opened {
        let diagram = all.iter().find(|s| s.meta.id.0 == id).unwrap();
        assert_eq!(diagram.meta.name, format!("AWS - {pillar}"));
        assert_eq!(diagram.parent.as_ref(), Some(&framework.meta.id));
        // Its design principles are grey blocks, set apart from the pillar's group.
        let content = store
            .get(&diagram.meta.id)
            .unwrap()
            .unwrap()
            .diagram
            .content;
        let blocks: Vec<_> = content
            .elements
            .iter()
            .filter(|e| e.kind == "block")
            .collect();
        assert!(!blocks.is_empty(), "{pillar}");
        assert!(
            blocks
                .iter()
                .all(|e| e.props.get("color").and_then(|c| c.as_str()) == Some("grey")),
            "{pillar}"
        );
    }
    // Security's identity principle opens the policy evaluation flowchart, under it.
    let security = all
        .iter()
        .find(|s| s.meta.name == "AWS - Security")
        .unwrap();
    let identity = store
        .get(&security.meta.id)
        .unwrap()
        .unwrap()
        .diagram
        .content
        .elements
        .into_iter()
        .find(|e| e.label == "Implement a strong identity foundation")
        .unwrap();
    let opened = identity.props.get(SUB_DIAGRAM).and_then(|v| v.as_str());
    let policy = all
        .iter()
        .find(|s| Some(s.meta.id.0.as_str()) == opened)
        .unwrap();
    assert_eq!(policy.meta.name, "AWS Policy Evaluation");
    assert_eq!(policy.meta.diagram_type, DiagramTypeId::Flowchart);
    assert_eq!(policy.parent.as_ref(), Some(&security.meta.id));
}

/// Each scene's name and the names of the tags it shows.
fn scenes_of(diagram: &StoredDiagram) -> Vec<(String, Vec<String>)> {
    let name = |id: &String| {
        diagram
            .tags
            .iter()
            .find(|t| t.id == *id)
            .map(|t| t.name.clone())
            .unwrap()
    };
    diagram
        .scenes
        .iter()
        .map(|s| (s.name.clone(), s.tags.iter().map(name).collect()))
        .collect()
}

fn sample(name: &str) -> StoredDiagram {
    seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == name)
        .unwrap()
}

#[test]
fn the_conceptual_sample_steps_through_its_phases_then_shows_them_all() {
    let mcp = sample("Arch Hiero - MCP Capabilities");
    let phases: Vec<String> = mcp.tags.iter().map(|t| t.name.clone()).collect();
    assert_eq!(phases, ["Phase I", "Phase II", "Phase III", "Phase IV"]);
    let mut expected: Vec<_> = phases
        .iter()
        .map(|p| (p.clone(), vec![p.clone()]))
        .collect();
    expected.push(("MCP Capabilities".into(), phases.clone()));
    assert_eq!(scenes_of(&mcp), expected);
    let tagged = |e: &StoredElement| hiero_core::tags::element_tags(e).len() == 1;
    assert!(mcp.content.elements.iter().all(tagged));
}

#[test]
fn the_online_order_and_oauth_samples_build_up_a_step_at_a_time() {
    use hiero_core::tags::{connection_tags, element_tags};
    for name in ["Online Order", "OAuth 2.0 Login"] {
        let diagram = sample(name);
        let steps: Vec<String> = diagram.tags.iter().map(|t| t.name.clone()).collect();
        // Each scene adds its step to those before it, so the last shows them all.
        let expected: Vec<_> = steps
            .iter()
            .enumerate()
            .map(|(i, step)| (step.clone(), steps[..=i].to_vec()))
            .collect();
        assert_eq!(scenes_of(&diagram), expected, "{name}");
    }
    // The flowchart's pool and lanes are in no tag, so show throughout; each step is in one.
    let order = sample("Online Order");
    for e in &order.content.elements {
        let lane = matches!(e.kind.as_str(), "pool" | "lane");
        assert_eq!(element_tags(e).len(), usize::from(!lane), "{}", e.label);
    }
    // The sequence diagram's messages are each in a tag, in time order, and its notes each
    // in one of them; its participants in none.
    let oauth = sample("OAuth 2.0 Login");
    let ids: Vec<Vec<String>> = oauth.tags.iter().map(|t| vec![t.id.clone()]).collect();
    let is_note = |c: &&hiero_core::stored::StoredConnection| {
        c.props.get("kind").and_then(|k| k.as_str()) == Some("note")
    };
    let tags: Vec<Vec<String>> = oauth
        .content
        .connections
        .iter()
        .filter(|c| !is_note(c))
        .map(connection_tags)
        .collect();
    assert_eq!(tags, ids);
    let notes: Vec<_> = oauth.content.connections.iter().filter(is_note).collect();
    assert!(notes.len() >= 3);
    assert!(notes.iter().all(|n| ids.contains(&connection_tags(n))));
    assert!(
        oauth
            .content
            .elements
            .iter()
            .all(|e| element_tags(e).is_empty())
    );
}

#[test]
fn the_travel_agent_sample_has_a_tag_scene_and_section_for_each_trip_stage() {
    use hiero_core::tags::{element_tags, hidden_element_ids, hidden_in_scene};
    let travel = seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == "Travel Agent")
        .unwrap();
    let stages = ["Explore", "Book", "Prepare", "Travel", "Feedback"];
    let tag_names: Vec<&str> = travel.tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(tag_names, stages);
    let tag_id = |name: &str| {
        travel
            .tags
            .iter()
            .find(|t| t.name == name)
            .unwrap()
            .id
            .clone()
    };
    // Each stage in the order a trip goes through them, then the whole diagram, last, which
    // viewing opens on and playing builds up to.
    let scenes: Vec<(&str, Vec<String>)> = travel
        .scenes
        .iter()
        .map(|s| (s.name.as_str(), s.tags.clone()))
        .collect();
    let mut expected: Vec<_> = stages.map(|stage| (stage, vec![tag_id(stage)])).to_vec();
    expected.push(("Travel Agent", stages.map(tag_id).to_vec()));
    assert_eq!(scenes, expected);
    // The stages head the diagram, left to right.
    let elements = &travel.content.elements;
    let mut sections: Vec<_> = elements.iter().filter(|e| e.kind == "section").collect();
    sections.sort_by(|a, b| a.x.total_cmp(&b.x));
    let labels: Vec<&str> = sections.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, stages);
    let tags: Vec<Vec<String>> = elements.iter().map(element_tags).collect();
    let shown_in = |name: &str| {
        let scene = travel.scenes.iter().find(|s| s.name == name).unwrap();
        let hidden = hidden_element_ids(
            elements.iter().zip(&tags).map(|(e, t)| {
                (
                    e.id.as_str(),
                    e.parent_id.as_ref().map(ElementId::as_str),
                    t.as_slice(),
                )
            }),
            &hidden_in_scene(&travel.tags, scene),
        );
        elements
            .iter()
            .filter(|e| !hidden.contains(e.id.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(shown_in("Travel Agent").len(), elements.len());
    // Each stage's scene shows its own header, and a traveller.
    for stage in stages {
        let shown = shown_in(stage);
        let headers: Vec<&str> = shown
            .iter()
            .filter(|e| e.kind == "section")
            .map(|e| e.label.as_str())
            .collect();
        assert_eq!(headers, [stage]);
        assert!(shown.iter().any(|e| e.kind == "actor"), "{stage}");
    }
    // Every process is in the Travel Agent application, where it's drawn.
    let app = elements.iter().find(|e| e.label == "Travel Agent").unwrap();
    let processes: Vec<_> = elements.iter().filter(|e| e.kind == "process").collect();
    assert!(!processes.is_empty());
    for process in processes {
        assert_eq!(
            process.parent_id.as_ref(),
            Some(&app.id),
            "{}",
            process.label
        );
    }
    // The Feedback stage gathers the traveller's feedback into reviews, which show in
    // that stage only.
    let feedback = |e: &&StoredElement| {
        matches!(
            (e.kind.as_str(), e.label.as_str()),
            ("process", "Feedback") | ("entity", "Reviews")
        )
    };
    for stage in stages {
        let count = shown_in(stage).into_iter().filter(feedback).count();
        assert_eq!(count, if stage == "Feedback" { 2 } else { 0 }, "{stage}");
    }
}

#[test]
fn the_c4_samples_are_a_diagram_with_sub_diagrams() {
    let mut store = Store::open_in_memory().unwrap();
    store.load_samples().unwrap();
    let named = |name: &str| {
        store
            .list()
            .unwrap()
            .into_iter()
            .find(|s| s.meta.name == name)
            .unwrap()
    };
    let context = named("Arch Hiero - System Context");
    let containers = named("Arch Hiero - Containers");
    let components = named("Arch Hiero - MCP Server Components");
    assert_eq!(context.parent, Some(named("Samples").meta.id));
    assert_eq!(containers.parent, Some(context.meta.id.clone()));
    assert_eq!(components.parent, Some(containers.meta.id.clone()));
    assert_eq!(
        store.sub_diagrams(&context.meta.id).unwrap(),
        [containers.meta.id, components.meta.id]
    );
}

#[test]
fn parents_come_first_and_loops_have_none() {
    let diagram = |id: &str, opens: &[&str]| {
        let mut d = diagram(id, DiagramTypeId::Conceptual);
        d.content.elements = opens
            .iter()
            .map(|o| {
                StoredElement::from_json(&json!({
                    "id": format!("{id}-{o}"), "kind": "domain", "label": "D", "x": 0, "y": 0,
                    "subDiagramId": o
                }))
                .unwrap()
            })
            .collect();
        d
    };
    let ordered = with_parents(vec![
        diagram("child", &[]),
        diagram("top", &["child", "gone"]),
        diagram("a", &["b"]),
        diagram("b", &["a"]),
    ]);
    let pairs: Vec<(&str, Option<&str>)> = ordered
        .iter()
        .map(|(d, p)| (d.meta.id.as_str(), p.as_ref().map(DiagramId::as_str)))
        .collect();
    assert_eq!(
        pairs,
        [
            ("top", None),
            ("child", Some("top")),
            ("a", None),
            ("b", Some("a"))
        ]
    );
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
