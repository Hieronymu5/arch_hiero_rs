//! What arrows can join, and what they keep as their ends move.

use super::*;

#[test]
fn actors_connect_to_applications_processes_and_actors_but_not_sections() {
    let mut e = engine();
    e.add_at_free_position(ConceptualKind::Actor);
    e.add_at_free_position(ConceptualKind::Application);
    e.add_at_free_position(ConceptualKind::Process);
    e.add_at_free_position(ConceptualKind::Section);
    e.add_at_free_position(ConceptualKind::Actor);
    e.add_at_free_position(ConceptualKind::Job);
    e.add_at_free_position(ConceptualKind::Entity);
    assert!(e.can_connect(&id("id1"), &id("id2")));
    assert!(e.can_connect(&id("id1"), &id("id3")));
    assert!(!e.can_connect(&id("id1"), &id("id4")));
    // A person who hands work to an assistant.
    assert!(e.can_connect(&id("id1"), &id("id5")));
    // A process starts arrows too, and applications, processes, and jobs point to actors,
    // such as a system that sends someone a report.
    assert!(e.can_connect(&id("id3"), &id("id2")));
    assert!(e.can_connect(&id("id2"), &id("id1")));
    assert!(e.can_connect(&id("id3"), &id("id1")));
    assert!(e.can_connect(&id("id6"), &id("id1")));
    // Data and sections don't.
    assert!(!e.can_connect(&id("id7"), &id("id1")));
    assert!(!e.can_connect(&id("id4"), &id("id1")));
}

#[test]
fn systems_point_to_a_domain_but_not_one_they_are_in() {
    let mut e = engine();
    e.palette_drop(ConceptualKind::Domain, Point::new(300.0, 140.0));
    e.palette_drop(ConceptualKind::Application, Point::new(200.0, 140.0));
    e.palette_drop(ConceptualKind::Component, Point::new(200.0, 160.0));
    assert_eq!(e.element(&id("id3")).unwrap().parent_id, Some(id("id2")));
    e.add_at_free_position(ConceptualKind::Domain);
    e.add_at_free_position(ConceptualKind::Job);
    // Another domain, from an application, a component, or a job.
    assert!(e.can_connect(&id("id2"), &id("id4")));
    assert!(e.can_connect(&id("id3"), &id("id4")));
    assert!(e.can_connect(&id("id5"), &id("id1")));
    // Not the domain they're in, as the arrow would run inside it.
    assert!(!e.can_connect(&id("id2"), &id("id1")));
    assert!(!e.can_connect(&id("id3"), &id("id1")));
    // A domain starts no arrows.
    assert!(!e.can_connect(&id("id1"), &id("id4")));
    e.select(&id("id2"));
    let targets: Vec<_> = e.arrow_target_options().into_iter().map(|o| o.0).collect();
    assert!(targets.contains(&id("id4")) && !targets.contains(&id("id1")));
}

#[test]
fn a_persons_arrows_start_manual_and_a_bots_automated() {
    let mut e = engine();
    e.add_at_free_position(ConceptualKind::Actor);
    e.add_at_free_position(ConceptualKind::Application);
    e.add_at_free_position(ConceptualKind::Actor);
    let mut bot = e.element(&id("id3")).unwrap().clone();
    bot.props.agent = true;
    <Conceptual as DiagramType>::apply_element(&mut e, &id("id3"), bot, None);
    let person = e.add_connection(&id("id1"), &id("id2")).unwrap();
    assert!(e.connection(&person).unwrap().props.is_manual());
    assert!(e.announcement.ends_with("added, as manual."));
    let from_bot = e.add_connection(&id("id3"), &id("id2")).unwrap();
    assert!(!e.connection(&from_bot).unwrap().props.is_manual());
    let from_app = e.add_connection(&id("id2"), &id("id1")).unwrap();
    assert!(!e.connection(&from_app).unwrap().props.is_manual());
    assert_eq!(e.announcement, "Arrow from Application to Actor added.");
}

#[test]
fn an_arrows_end_moved_along_a_border_stays_there_until_its_route_is_reset() {
    use hiero_core::arrow_path::{ArrowRoute, ConnectionAnchor, Routing};
    use hiero_core::engine::ArrowEnd;
    use hiero_core::routing::Side;
    let mut e = engine();
    for _ in 0..3 {
        e.add_at_free_position(ConceptualKind::Application);
    }
    let arrow = e.add_connection(&id("id1"), &id("id2")).unwrap();
    let mut props = e.connection(&arrow).unwrap().props.clone();
    props.manual_offset = Some(10.0);
    e.set_connection_props(&arrow, props);
    let top = ConnectionAnchor {
        side: Side::Top,
        offset: 0.25,
    };
    e.set_arrow_anchor(&arrow, ArrowEnd::Source, top);
    let pinned = &e.connection(&arrow).unwrap().props;
    assert_eq!(pinned.source_anchor, Some(top));
    assert_eq!(pinned.manual_offset, None, "no longer slid along its sides");
    assert_eq!(
        e.announcement,
        "Arrow from Application to Application start moved to the top edge of Application."
    );
    // It's drawn there: a quarter along the top of the first.
    let first = e.laid(&id("id1")).unwrap().rect;
    let drawn = crate::scene::drawn_arrows(&e, e.layout(), None);
    let look = &drawn.iter().find(|a| a.id == arrow).unwrap().look;
    assert_eq!(look.from, Point::new(first.x + first.width / 4.0, first.y));

    // Bent through a corner, it keeps it.
    e.set_arrow_corners(
        &arrow,
        Routing::Elbow,
        vec![Point::new(300.0, 20.0)],
        "bent",
    );
    assert_eq!(e.connection(&arrow).unwrap().props.source_anchor, Some(top));
    // Its end moved onto the third, its start stays where it was put.
    assert!(e.reconnect(&arrow, ArrowEnd::Target, &id("id3")));
    let moved = &e.connection(&arrow).unwrap().props;
    assert_eq!(moved.source_anchor, Some(top));
    assert!(moved.vertices.is_empty());
    let bottom = ConnectionAnchor {
        side: Side::Bottom,
        offset: 0.5,
    };
    e.set_arrow_anchor(&arrow, ArrowEnd::Target, bottom);
    // Its start moved, its end stays.
    assert!(e.reconnect(&arrow, ArrowEnd::Source, &id("id2")));
    let moved = &e.connection(&arrow).unwrap().props;
    assert_eq!(
        (moved.source_anchor, moved.target_anchor),
        (None, Some(bottom))
    );
    // Reset, it goes where it's routed.
    e.set_arrow_route(&arrow, ArrowRoute::default(), "route reset");
    let reset = &e.connection(&arrow).unwrap().props;
    assert_eq!((reset.source_anchor, reset.target_anchor), (None, None));
    // In a file, by side and offset.
    e.set_arrow_anchor(&arrow, ArrowEnd::Target, bottom);
    let json = serde_json::to_value(&e.connection(&arrow).unwrap().props).unwrap();
    assert_eq!(
        json["targetAnchor"],
        serde_json::json!({"side": "bottom", "offset": 0.5})
    );
    assert!(json.get("sourceAnchor").is_none());
}

#[test]
fn an_arrow_moved_onto_another_element_keeps_what_it_is_but_not_its_corners() {
    use hiero_core::arrow_path::Routing;
    use hiero_core::engine::ArrowEnd;
    let mut e = engine();
    for _ in 0..3 {
        e.add_at_free_position(ConceptualKind::Application);
    }
    let arrow = e.add_connection(&id("id1"), &id("id2")).unwrap();
    let mut props = e.connection(&arrow).unwrap().props.clone();
    props.label = Some("Reads".into());
    props.routing = Routing::Curved;
    props.vertices = vec![Point::new(100.0, 300.0)];
    props.manual_offset = Some(10.0);
    e.set_connection_props(&arrow, props);

    // Its end onto the third, which it keeps its text and line style for.
    assert!(e.reconnect(&arrow, ArrowEnd::Target, &id("id3")));
    let moved = e.connection(&arrow).unwrap();
    assert_eq!(
        (moved.source_id.0.as_str(), moved.target_id.0.as_str()),
        ("id1", "id3")
    );
    assert_eq!(moved.props.label.as_deref(), Some("Reads"));
    assert_eq!(moved.props.routing, Routing::Curved);
    assert!(moved.props.vertices.is_empty());
    assert_eq!(moved.props.manual_offset, None);
    assert_eq!(
        e.announcement,
        "Arrow from Application to Application reconnected."
    );
    assert_eq!(e.selected_connection, Some(arrow.clone()));

    // Not onto its own start, nor where there's one like it already.
    e.add_connection(&id("id1"), &id("id2")).unwrap();
    assert!(!e.can_reconnect(&arrow, ArrowEnd::Target, &id("id1")));
    assert!(!e.can_reconnect(&arrow, ArrowEnd::Target, &id("id2")));
    assert!(!e.reconnect(&arrow, ArrowEnd::Target, &id("id2")));
    // Its start can go onto the second, as nothing goes from there to the third.
    assert_eq!(
        e.next_reconnect_target(&arrow, ArrowEnd::Source, 1),
        Some(id("id2"))
    );
    assert_eq!(
        e.reconnect_target_at(
            &arrow,
            ArrowEnd::Source,
            e.laid(&id("id2")).unwrap().rect.center()
        ),
        Some(id("id2"))
    );
    assert_eq!(
        e.reconnect_target_at(
            &arrow,
            ArrowEnd::Target,
            e.laid(&id("id2")).unwrap().rect.center()
        ),
        None
    );
}

#[test]
fn entities_relate_only_to_entities_and_keep_only_what_relationships_have() {
    use crate::model::EntityRelation;
    use hiero_core::engine::ArrowEnd;
    let mut e = engine_of(serde_json::json!([
        { "id": "c", "kind": "entity", "label": "Customer", "x": 40, "y": 40 },
        { "id": "o", "kind": "entity", "label": "Order", "x": 400, "y": 40 },
        { "id": "p", "kind": "process", "label": "Bill", "x": 40, "y": 300 },
        { "id": "q", "kind": "process", "label": "Ship", "x": 400, "y": 300 },
    ]));
    let laid = |e: &Engine<Conceptual>, i: &str| e.laid(&id(i)).unwrap().clone();
    assert!(Conceptual::can_connect(&e, &laid(&e, "c"), &laid(&e, "o")));
    assert!(!Conceptual::can_connect(&e, &laid(&e, "c"), &laid(&e, "p")));
    assert!(Conceptual::can_connect(&e, &laid(&e, "p"), &laid(&e, "c")));

    let relation = e.add_connection(&id("c"), &id("o")).unwrap();
    let conn = e.connection(&relation).unwrap().clone();
    assert_eq!(
        Conceptual::connection_name(&e, &conn),
        "Relationship from Customer to Order"
    );
    let mut props = conn.props.clone();
    props.entity_relation = EntityRelation::ManyToMany;
    e.set_connection_props(&relation, props);
    let conn = e.connection(&relation).unwrap().clone();
    assert_eq!(
        arrow_title(&conn.props, true, true, "Order"),
        "To Order (many to many)"
    );

    // An arrow from a process to an entity keeps its type and payload, and has no
    // cardinality once moved off the entity onto a process, or onto an entity from one.
    let arrow = e.add_connection(&id("p"), &id("c")).unwrap();
    let mut props = e.connection(&arrow).unwrap().props.clone();
    props.mode = Some(ArrowMode::Manual);
    props.connector = Some("API".into());
    e.set_connection_props(&arrow, props);
    assert!(e.reconnect(&arrow, ArrowEnd::Target, &id("q")));
    let moved = &e.connection(&arrow).unwrap().props;
    assert!(moved.is_manual());
    assert_eq!(moved.connector.as_deref(), Some("API"));
    // The relationship moved onto a process's arrow end isn't allowed: entities only start
    // relationships; moved between entities it keeps its cardinality.
    assert!(!e.can_reconnect(&relation, ArrowEnd::Target, &id("p")));
    let swapped = e.add_connection(&id("o"), &id("c")).unwrap();
    let mut props = e.connection(&swapped).unwrap().props.clone();
    props.mode = Some(ArrowMode::Manual);
    props.entity_relation = EntityRelation::OneToMany;
    let props = props.for_ends(true);
    assert_eq!(
        (props.mode, props.entity_relation),
        (None, EntityRelation::OneToMany)
    );
    let other = props.for_ends(false);
    assert_eq!(other.entity_relation, EntityRelation::OneToOne);
}

#[test]
fn hidden_details_describe_arrows() {
    let mut e = engine();
    e.add_at_free_position(ConceptualKind::Application);
    e.add_at_free_position(ConceptualKind::Application);
    e.add_connection(&id("id1"), &id("id2"));
    let mut conn = e.connections()[0].props.clone();
    conn.connector = Some("API".into());
    conn.mode = Some(ArrowMode::Manual);
    conn.payload = crate::model::ArrowPayload::Email;
    let cid = e.connections()[0].id.clone();
    e.set_connection_props(&cid, conn.clone());
    let laid = e.laid(&id("id1")).unwrap().clone();
    assert!(
        e.accessible_label(&laid)
            .contains("manual arrow to Application via API carrying an e-mail")
    );
    assert_eq!(
        arrow_title(&conn, false, true, "CRM"),
        "To CRM via API (manual, carries an e-mail)"
    );
}
