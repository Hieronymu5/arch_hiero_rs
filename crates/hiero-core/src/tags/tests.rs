use super::*;

#[test]
fn a_line_moving_down_reaches_each_item_and_goes_faster_on_a_tall_scene() {
    let pace = SweepPace {
        start: 0.5,
        speed: 500.0,
        longest: 2.0,
    };
    let sweep = Sweep::over(&[(100.0, 200.0), (200.0, 250.0), (400.0, 460.0)], pace).unwrap();
    // At 500 px a second, from the topmost top at 100.
    assert_eq!(
        (sweep.top, sweep.bottom, sweep.speed),
        (100.0, 460.0, 500.0)
    );
    assert_eq!(sweep.line_at(0.2), 100.0);
    assert!((sweep.line_at(0.7) - 200.0).abs() < 1e-9);
    assert!((sweep.end(0.0) - (0.5 + 0.72)).abs() < 1e-9);
    // 4000 px in 2 s: 2000 px a second.
    let tall = Sweep::over(&[(0.0, 100.0), (4000.0, 4100.0)], pace).unwrap();
    assert_eq!(tall.speed, 2000.0);
    assert!((tall.line_at(2.5) - 4000.0).abs() < 1e-9);
    assert_eq!(Sweep::over(&[], pace), None);
}

#[test]
fn a_scene_frames_what_it_shows_of_its_own() {
    let a = Rect::new(100.0, 50.0, 40.0, 40.0);
    let b = Rect::new(20.0, 200.0, 60.0, 30.0);
    assert_eq!(bounds_of([a, b]), Some(Rect::new(20.0, 50.0, 120.0, 180.0)));
    assert_eq!(bounds_of([]), None);
    // Only what another scene hides, when there is any; otherwise all it shows.
    assert_eq!(scene_frame(&[(a, true), (b, false)]), Some(a));
    assert_eq!(scene_frame(&[(a, false), (b, false)]), bounds_of([a, b]));
    assert_eq!(scene_frame(&[]), None);
}

#[test]
fn css_ease_starts_quickly_and_slows_to_a_stop() {
    assert!(ease(0.0).abs() < 1e-9 && (ease(1.0) - 1.0).abs() < 1e-9);
    // As browsers draw it: about 0.8 of the way at half the time.
    assert!((ease(0.5) - 0.8024).abs() < 1e-3, "{}", ease(0.5));
    assert!(ease(0.25) > 0.25 && ease(0.75) > 0.75);
}

#[test]
fn easing_starts_and_stops_slowly() {
    assert_eq!(ease_in_out(0.0), 0.0);
    assert_eq!(ease_in_out(0.5), 0.5);
    assert_eq!(ease_in_out(1.0), 1.0);
    assert!(ease_in_out(0.1) < 0.1 && ease_in_out(0.9) > 0.9);
}

#[test]
fn the_leftmost_section_over_what_a_scene_shows_of_its_tags_is_found() {
    let at = |x: f64, width: f64, section: bool, tagged: bool| ShownElement {
        rect: Rect::new(x, 0.0, width, 40.0),
        section,
        tagged,
    };
    // Book, Explore, and Travel, out of order.
    let sections = [
        at(1000.0, 400.0, true, false),
        at(0.0, 400.0, true, false),
        at(2000.0, 400.0, true, false),
    ];
    let with = |more: &[ShownElement]| {
        let mut all = sections.to_vec();
        all.extend_from_slice(more);
        leftmost_active_section(&all)
    };
    // Elements in no tag show in every scene, so they don't count.
    assert_eq!(
        with(&[
            at(100.0, 100.0, false, false),
            at(1950.0, 200.0, false, true)
        ]),
        Some(2)
    );
    // An element under one section makes it active; one across several, none of them.
    assert_eq!(with(&[at(1300.0, 100.0, false, true)]), Some(0));
    assert_eq!(
        with(&[at(0.0, 2400.0, false, true), at(2100.0, 100.0, false, true)]),
        Some(2)
    );
    assert_eq!(with(&[at(300.0, 900.0, false, true)]), None);
    // A section in a tag is active itself.
    assert_eq!(
        leftmost_active_section(&[at(0.0, 400.0, true, true), at(1000.0, 400.0, true, false)]),
        Some(0)
    );
    assert_eq!(leftmost_active_section(&sections), None);
}

fn tag(id: &str, name: &str) -> DiagramTag {
    DiagramTag {
        id: id.into(),
        name: name.into(),
    }
}

fn tags() -> Vec<DiagramTag> {
    vec![
        tag("core", "Core"),
        tag("pay", "Payments"),
        tag("mail", "Notifications"),
    ]
}

fn scene(id: &str, shown: &[&str]) -> DiagramScene {
    DiagramScene {
        id: id.into(),
        name: id.into(),
        tags: shown.iter().map(|s| (*s).to_owned()).collect(),
    }
}

#[test]
fn a_tag_is_named_with_something_not_too_long_and_not_taken() {
    let tags = tags();
    assert_eq!(
        tag_name_problem("  ", &tags, None).as_deref(),
        Some("Enter a name.")
    );
    assert_eq!(
        tag_name_problem(&"x".repeat(41), &tags, None).as_deref(),
        Some("A tag's name must be 40 characters or fewer.")
    );
    assert_eq!(tag_name_problem(&"x".repeat(40), &tags, None), None);
    assert_eq!(
        tag_name_problem(" payments ", &tags, None).as_deref(),
        Some("There's already a tag called payments.")
    );
    // Renaming a tag can keep its own name, or change its case.
    assert_eq!(tag_name_problem("PAYMENTS", &tags, Some("pay")), None);
}

#[test]
fn moves_an_item_keeping_the_others_in_order() {
    let ids = |t: Vec<DiagramTag>| t.into_iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(ids(moved(&tags(), 2, 0)), ["mail", "core", "pay"]);
    assert_eq!(ids(moved(&tags(), 0, 1)), ["pay", "core", "mail"]);
    assert_eq!(ids(moved(&tags(), 0, 3)), ["core", "pay", "mail"]);
}

#[test]
fn hides_an_element_whose_every_tag_is_hidden_and_what_it_holds() {
    let s = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
    let (core, pay, both, none) = (s(&["core"]), s(&["pay"]), s(&["core", "pay"]), s(&[]));
    let elements = [
        ("free", None, none.as_slice()),
        ("box", None, core.as_slice()),
        ("inside", Some("box"), none.as_slice()),
        ("deeper", Some("inside"), pay.as_slice()),
        ("both", None, both.as_slice()),
    ];
    let hidden = |h: &[&str]| {
        let h = h.iter().map(|s| (*s).to_owned()).collect();
        hidden_element_ids(elements.iter().copied(), &h)
            .into_iter()
            .collect::<Vec<_>>()
    };
    assert!(hidden(&[]).is_empty());
    assert_eq!(hidden(&["core"]), ["box", "deeper", "inside"]);
    assert_eq!(hidden(&["pay"]), ["deeper"]);
    assert_eq!(
        hidden(&["core", "pay"]),
        ["both", "box", "deeper", "inside"]
    );
}

#[test]
fn a_scene_needs_a_free_name_and_a_tag() {
    let scenes = [scene("Phase 1", &["core"])];
    assert_eq!(
        scene_problem("phase 1", &[], &scenes, None),
        Some((
            Some("There's already a scene called phase 1.".into()),
            Some("Choose at least one tag.".into())
        ))
    );
    assert_eq!(
        scene_problem("Phase 1", &["core".into()], &scenes, Some("Phase 1")),
        None
    );
}

#[test]
fn a_scene_shows_its_tags_in_the_tags_order_and_hides_the_rest() {
    let tags = tags();
    let made = scene_of(
        "s".into(),
        " Both ",
        &["mail".into(), "core".into(), "gone".into()],
        &tags,
    );
    assert_eq!(made.name, "Both");
    assert_eq!(made.tags, ["core", "mail"]);
    assert_eq!(
        hidden_in_scene(&tags, &made)
            .into_iter()
            .collect::<Vec<_>>(),
        ["pay"]
    );
    let replaced = with_scene(std::slice::from_ref(&made), scene("s", &["pay"]));
    assert_eq!(replaced, [scene("s", &["pay"])]);
    assert_eq!(with_scene(&[], made.clone()), [made]);
}

#[test]
fn deleting_a_tag_drops_the_scenes_that_showed_only_it() {
    let scenes = [scene("a", &["core"]), scene("b", &["core", "pay"])];
    assert_eq!(scenes_without_tag(&scenes, "core"), [scene("b", &["pay"])]);
    assert_eq!(scenes_only_of(&scenes, "core"), [&scenes[0]]);
}

#[test]
fn replacing_tags_untags_elements_and_drops_scenes_of_tags_gone() {
    use crate::model::{DiagramMeta, DiagramTypeId};
    use crate::stored::StoredContent;
    let element = StoredElement::from_json(&serde_json::json!({
        "id": "e", "kind": "actor", "label": "E", "x": 0, "y": 0, "tags": ["pay", "core"]
    }))
    .unwrap();
    let mut diagram = StoredDiagram {
        meta: DiagramMeta {
            id: "d".into(),
            diagram_type: DiagramTypeId::Conceptual,
            name: "D".into(),
            description: None,
            created_at: String::new(),
            updated_at: String::new(),
        },
        colors: BTreeMap::new(),
        line_weight: None,
        subtype: None,
        tags: tags(),
        scenes: vec![scene("a", &["core"]), scene("b", &["core", "pay"])],
        fields: std::collections::BTreeMap::new(),
        content: StoredContent {
            elements: vec![element],
            connections: Vec::new(),
        },
    };
    let given = [
        (Some("pay".to_owned()), "Billing".to_owned()),
        (None, "New".to_owned()),
    ];
    replace_tags(&mut diagram, &given).unwrap();
    assert_eq!(diagram.tags[0], tag("pay", "Billing"));
    assert_eq!(diagram.tags[1].name, "New");
    assert_eq!(element_tags(&diagram.content.elements[0]), ["pay"]);
    assert_eq!(diagram.scenes, [scene("b", &["pay"])]);
    let twice = [(None, "x".to_owned()), (None, "X".to_owned())];
    assert_eq!(
        replace_tags(&mut diagram, &twice),
        Err("Tag “X”: There's already a tag called X.".into())
    );
    replace_scenes(
        &mut diagram,
        &[(None, "Only".into(), vec!["billing".into()])],
    )
    .unwrap();
    assert_eq!(diagram.scenes[0].tags, ["pay"]);
    assert!(replace_scenes(&mut diagram, &[(None, "S".into(), vec!["nope".into()])]).is_err());
}

#[test]
fn a_scene_without_tags_shows_a_tag_of_its_own() {
    // The tag of its name, ignoring case, when there is one.
    let (same, id) = tag_for_scene(" payments ", &tags());
    assert_eq!((same, id.as_str()), (tags(), "pay"));
    // Otherwise a new one, named as the scene, at the end.
    let (added, id) = tag_for_scene(" Step 1 ", &tags());
    assert_eq!(added.len(), 4);
    assert_eq!(added[3], tag(&id, "Step 1"));
}

#[test]
fn hides_an_arrow_whose_every_tag_is_hidden() {
    let s = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
    let (core, both, none) = (s(&["core"]), s(&["core", "pay"]), s(&[]));
    let arrows = [
        ("a", core.as_slice()),
        ("b", both.as_slice()),
        ("c", none.as_slice()),
    ];
    let hidden = |h: &[&str]| {
        let h = h.iter().map(|s| (*s).to_owned()).collect();
        hidden_arrow_ids(arrows.iter().copied(), &h)
            .into_iter()
            .collect::<Vec<_>>()
    };
    assert_eq!(hidden(&["core"]), ["a"]);
    assert_eq!(hidden(&["core", "pay"]), ["a", "b"]);
    assert!(hidden(&[]).is_empty());
}

fn sequence_diagram() -> StoredDiagram {
    use crate::model::{DiagramMeta, DiagramTypeId};
    let connection = StoredConnection::from_json(&serde_json::json!({
        "id": "m", "sourceId": "a", "targetId": "b", "tags": ["pay", "core"]
    }))
    .unwrap();
    StoredDiagram {
        meta: DiagramMeta {
            id: "d".into(),
            diagram_type: DiagramTypeId::Sequence,
            name: "D".into(),
            description: None,
            created_at: String::new(),
            updated_at: String::new(),
        },
        colors: BTreeMap::new(),
        line_weight: None,
        subtype: None,
        tags: tags(),
        scenes: vec![scene("a", &["core"])],
        fields: std::collections::BTreeMap::new(),
        content: StoredContent {
            elements: Vec::new(),
            connections: vec![connection],
        },
    }
}

#[test]
fn a_sequence_diagrams_messages_are_counted_and_untagged() {
    let mut diagram = sequence_diagram();
    let counts = tag_counts(&diagram.content, true);
    assert_eq!(counts.get("pay"), Some(&1));
    assert!(tag_counts(&diagram.content, false).is_empty());
    let given = [(Some("pay".to_owned()), "Payments".to_owned())];
    replace_tags(&mut diagram, &given).unwrap();
    assert_eq!(connection_tags(&diagram.content.connections[0]), ["pay"]);
    assert!(diagram.scenes.is_empty());
    untag_connections(&mut diagram.content.connections, "pay");
    assert!(!diagram.content.connections[0].props.contains_key("tags"));
}

#[test]
fn replacing_scenes_gives_one_without_tags_a_tag_of_its_own() {
    let mut diagram = sequence_diagram();
    replace_scenes(
        &mut diagram,
        &[
            (None, "Core".into(), Vec::new()),
            (None, "Sign in".into(), Vec::new()),
            (None, "All".into(), vec!["core".into(), "sign in".into()]),
        ],
    )
    .unwrap();
    assert_eq!(diagram.tags.len(), 4);
    let own = diagram.tags[3].id.clone();
    assert_eq!(diagram.tags[3].name, "Sign in");
    let shown: Vec<Vec<String>> = diagram.scenes.iter().map(|s| s.tags.clone()).collect();
    assert_eq!(
        shown,
        [
            vec!["core".to_owned()],
            vec![own.clone()],
            vec!["core".to_owned(), own]
        ]
    );
    // Nothing is kept when one is wrong, its own tag included.
    let before = diagram.clone();
    assert!(
        replace_scenes(
            &mut diagram,
            &[
                (None, "New".into(), Vec::new()),
                (None, "Bad".into(), vec!["nope".into()])
            ]
        )
        .is_err()
    );
    assert_eq!(diagram, before);
}
