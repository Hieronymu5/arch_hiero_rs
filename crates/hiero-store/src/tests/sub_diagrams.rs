//! Sub diagrams: deleted, imported, and exported with their parents.

use super::*;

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
