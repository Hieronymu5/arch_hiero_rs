//! Databases from before a change to the schema, brought up to date.

use super::*;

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
