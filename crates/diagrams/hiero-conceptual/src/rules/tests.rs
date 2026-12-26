use super::*;
use crate::model::NamePosition;
use hiero_core::geometry::GRID;
use hiero_core::geometry::Point;
use hiero_core::look::container_description;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

pub(crate) fn engine() -> Engine<Conceptual> {
    let mut n = 0;
    Engine::new(Vec::new(), Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE)
        .with_ids(move || {
            n += 1;
            format!("id{n}")
        })
}

fn id(s: &str) -> ElementId {
    s.into()
}

#[test]
fn a_database_or_storage_goes_into_a_component_but_a_plain_component_does_not() {
    let entry = |label: &str| {
        PALETTE
            .iter()
            .find(|k| k.palette_label == Some(label))
            .unwrap()
    };
    let mut e = engine();
    e.palette_drop(ConceptualKind::Component, Point::new(300.0, 300.0));
    let centre = e.laid(&id("id1")).unwrap().rect.center();
    // A database goes in, as a database, at its figure's size, named after its entry.
    e.palette_drop_entry(entry("Database"), centre);
    let database = e.laid(&id("id2")).unwrap().clone();
    assert_eq!(database.el.parent_id, Some(id("id1")));
    assert_eq!(
        database.el.props.component_type,
        Some(ComponentType::Database)
    );
    assert_eq!(database.el.label, "Database");
    assert_eq!(database.rect.size(), FIGURE_SIZE);
    // Another plain component dropped on it stays on the canvas.
    e.palette_drop(ConceptualKind::Component, centre);
    assert_eq!(e.element(&id("id3")).unwrap().parent_id, None);
    e.add_entry_at_free_position(entry("Storage"));
    let storage = e.element(&id("id4")).unwrap();
    assert_eq!(storage.props.component_type, Some(ComponentType::Storage));
    // The component offered as its container is the one holding it; a plain component is
    // offered none.
    e.select(&id("id2"));
    assert_eq!(
        e.parent_field_label().as_deref(),
        Some("Application or Component")
    );
    e.select(&id("id3"));
    assert_eq!(e.parent_field_label().as_deref(), Some("Application"));
    // Made plain again, as an agent could, it leaves the component it was in.
    let mut with = database.el.clone();
    with.props.component_type = None;
    <Conceptual as DiagramType>::apply_element(&mut e, &id("id2"), with, Some(id("id1")));
    assert_eq!(e.element(&id("id2")).unwrap().parent_id, None);
}

#[test]
fn figures_and_boxes_move_in_half_grid_steps() {
    use hiero_core::engine::Dir;
    let mut e = engine();
    e.palette_drop(ConceptualKind::Actor, Point::new(400.0, 400.0));
    e.palette_drop(ConceptualKind::Process, Point::new(800.0, 400.0));
    let x = |e: &Engine<Conceptual>, at: &str| e.element(&id(at)).unwrap().x;
    let (actor, process) = (x(&e, "id1"), x(&e, "id2"));
    e.arrow_key(&id("id1"), Dir::Right, false);
    e.arrow_key(&id("id2"), Dir::Right, false);
    assert_eq!(x(&e, "id1") - actor, GRID / 2.0);
    assert_eq!(x(&e, "id2") - process, GRID / 2.0);
    // Moved together, they keep to half steps too: 12 across is one half step.
    e.select(&id("id1"));
    e.toggle_selected(&id("id2"), None);
    let placements = e.group_placements(Point::new(GRID * 0.6, 0.0));
    let moved: Vec<f64> = placements.iter().map(|(_, p)| p.position.x).collect();
    let after_key = GRID / 2.0;
    let step = GRID / 2.0;
    assert_eq!(
        moved,
        [actor + after_key + step, process + after_key + step]
    );
}

#[test]
fn applications_go_into_domains_and_components_into_applications() {
    let mut e = engine();
    e.palette_drop(ConceptualKind::Domain, Point::new(300.0, 140.0));
    e.palette_drop(ConceptualKind::Application, Point::new(200.0, 140.0));
    assert_eq!(e.element(&id("id2")).unwrap().parent_id, Some(id("id1")));
    e.palette_drop(ConceptualKind::Component, Point::new(200.0, 160.0));
    assert_eq!(e.element(&id("id3")).unwrap().parent_id, Some(id("id2")));
    let app = e.laid(&id("id2")).unwrap();
    assert!(app.text_at_top);
    assert!(!app.is_region);
}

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
fn a_component_that_becomes_a_database_lets_go_of_its_children() {
    let mut e = engine();
    e.palette_drop(ConceptualKind::Component, Point::new(200.0, 200.0));
    e.palette_drop(ConceptualKind::Entity, Point::new(200.0, 230.0));
    assert_eq!(e.element(&id("id2")).unwrap().parent_id, Some(id("id1")));
    e.select(&id("id1"));
    let mut with = e.element(&id("id1")).unwrap().clone();
    with.props.component_type = Some(ComponentType::Database);
    <Conceptual as DiagramType>::apply_element(&mut e, &id("id1"), with, None);
    assert_eq!(e.element(&id("id2")).unwrap().parent_id, None);
    assert_eq!(e.laid(&id("id1")).unwrap().rect.size(), FIGURE_SIZE);
    assert_eq!(e.announcement, "Component set to database.");
}

#[test]
fn an_actor_marked_as_a_group_keeps_its_area_and_is_read_as_one() {
    let mut e = engine();
    e.add_at_free_position(ConceptualKind::Actor);
    let before = e.laid(&id("id1")).unwrap().rect;
    let mut with = e.element(&id("id1")).unwrap().clone();
    with.label = "Sales".into();
    with.props.group = true;
    <Conceptual as DiagramType>::apply_element(&mut e, &id("id1"), with, None);
    assert_eq!(e.announcement, "Sales marked as a group.");
    let actor = e.laid(&id("id1")).unwrap().clone();
    assert_eq!(actor.rect, before);
    assert_eq!(
        Conceptual::kind_description(&e, &actor),
        "Actor (group of people)"
    );
    // Stored as group: true, and left out for one.
    let json = serde_json::to_value(&actor.el.props).unwrap();
    assert_eq!(json, serde_json::json!({"group": true}));
    assert_eq!(
        serde_json::to_value(ConceptualProps::default()).unwrap(),
        serde_json::json!({})
    );
    let mut with = actor.el.clone();
    with.props.agent = true;
    <Conceptual as DiagramType>::apply_element(&mut e, &id("id1"), with, None);
    let actor = e.laid(&id("id1")).unwrap().clone();
    assert_eq!(
        Conceptual::kind_description(&e, &actor),
        "Actor (group of bots)"
    );
    // Only actors can be a group.
    e.add_at_free_position(ConceptualKind::Application);
    let mut with = e.element(&id("id2")).unwrap().clone();
    with.props.group = true;
    <Conceptual as DiagramType>::apply_element(&mut e, &id("id2"), with, None);
    assert!(!e.element(&id("id2")).unwrap().props.group);
}

#[test]
fn a_file_goes_into_an_application_or_component_as_an_entity_does() {
    let mut e = engine();
    e.palette_drop(ConceptualKind::Application, Point::new(200.0, 140.0));
    e.palette_drop(ConceptualKind::File, Point::new(200.0, 160.0));
    assert_eq!(e.element(&id("id2")).unwrap().parent_id, Some(id("id1")));
    e.palette_drop(ConceptualKind::Component, Point::new(800.0, 400.0));
    e.palette_drop(ConceptualKind::File, Point::new(800.0, 400.0));
    assert_eq!(e.element(&id("id4")).unwrap().parent_id, Some(id("id3")));
    let file = e.laid(&id("id4")).unwrap().clone();
    assert_eq!(file.rect.size(), FIGURE_SIZE);
    // Read as a file, not "File (file)", and takes arrows but doesn't start them.
    assert_eq!(Conceptual::kind_description(&e, &file), "File");
    assert!(!e.can_connect(&id("id4"), &id("id1")));
    assert!(e.can_connect(&id("id1"), &id("id4")));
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

#[test]
fn validation_limits_lengths() {
    let mut e = engine();
    e.add_at_free_position(ConceptualKind::Application);
    let mut el = e.elements()[0].clone();
    el.description = Some("x".repeat(501));
    assert!(Conceptual::validate_element(&el).is_err());
    let arrow = ConceptualArrow {
        connector: Some("x".repeat(21)),
        ..ConceptualArrow::default()
    };
    assert_eq!(
        Conceptual::validate_arrow(&arrow).unwrap_err(),
        "Connector must be 20 characters or fewer."
    );
}

fn change(e: &mut Engine<Conceptual>, of: &str, change: impl FnOnce(&mut El<Conceptual>)) {
    let mut with = e.element(&id(of)).unwrap().clone();
    change(&mut with);
    let parent = with.parent_id.clone();
    <Conceptual as DiagramType>::apply_element(e, &id(of), with, parent);
}

#[test]
fn a_domains_name_band_grows_for_a_larger_name_and_can_move_to_the_bottom() {
    let mut e = engine();
    e.palette_drop(ConceptualKind::Domain, Point::new(300.0, 200.0));
    let domain = e.laid(&id("id1")).unwrap();
    assert_eq!((domain.header, domain.footer), (40.0, 0.0));
    change(&mut e, "id1", |w| w.props.font_size = Some(32));
    assert_eq!(e.laid(&id("id1")).unwrap().header, 60.0);
    assert_eq!(e.announcement, "Domain's name set to 32 pixels.");
    change(&mut e, "id1", |w| {
        w.props.name_position = Some(NamePosition::Bottom);
    });
    let domain = e.laid(&id("id1")).unwrap();
    // The usual gap above what it holds, and the name's band below it.
    assert_eq!((domain.header, domain.footer), (20.0, 40.0));
    assert_eq!(e.announcement, "Domain's name moved to the bottom.");
}

#[test]
fn a_domains_name_band_grows_for_each_line_of_its_description() {
    let mut e = engine();
    e.palette_drop(ConceptualKind::Domain, Point::new(300.0, 200.0));
    let band = |e: &Engine<Conceptual>| {
        let domain = e.laid(&id("id1")).unwrap();
        (domain.header, domain.footer)
    };
    change(&mut e, "id1", |w| w.description = Some("Orders".into()));
    assert_eq!(
        e.element(&id("id1")).unwrap().description.as_deref(),
        Some("Orders")
    );
    // 8 px, the 26 px line of the 20 px name, 2 px, a 22 px line of 17 px description, and
    // 6 px: 64, so 80.
    assert_eq!(band(&e), (80.0, 0.0));
    change(&mut e, "id1", |w| {
        w.description = Some("Orders\nBilling\nSupport".into());
    });
    assert_eq!(band(&e), (120.0, 0.0));
    // A long one wraps across the 480 px domain to three lines in a smaller font, which
    // takes less room than three of 17 px.
    change(&mut e, "id1", |w| w.description = Some("word ".repeat(60)));
    assert!(band(&e).0 <= 100.0, "{:?}", band(&e));
    // At the smallest size it takes more lines, so nothing is cut: five 10 px lines of 8 px.
    change(&mut e, "id1", |w| w.description = Some("word ".repeat(100)));
    let fitted = container_description(
        e.element(&id("id1")).unwrap().description.as_deref(),
        480.0,
        e.measure(),
        Some(17.0),
    );
    assert_eq!((fitted.lines.len(), fitted.style.size), (5, 8.0));
    assert_eq!(band(&e), (100.0, 0.0));
    change(&mut e, "id1", |w| {
        w.description = Some("Orders".into());
        w.props.font_size = Some(32);
    });
    // A 32 px name and a line of 27 px description: 8 + 42 + 2 + 35 + 6 = 93, so 100.
    assert_eq!(band(&e), (100.0, 0.0));
    change(&mut e, "id1", |w| {
        w.props.font_size = None;
        w.props.name_position = Some(NamePosition::Bottom);
    });
    assert_eq!(band(&e), (20.0, 60.0));
}

#[test]
fn what_a_domain_holds_moves_down_when_its_band_grows() {
    let mut e = engine();
    e.palette_drop(ConceptualKind::Domain, Point::new(300.0, 200.0));
    let domain = e.laid(&id("id1")).unwrap().rect;
    e.palette_drop(
        ConceptualKind::Application,
        Point::new(domain.x + 120.0, domain.y + 80.0),
    );
    let app = e.laid(&id("id2")).unwrap().clone();
    assert_eq!(app.el.parent_id, Some(id("id1")));
    let below = |e: &Engine<Conceptual>| {
        let domain = e.laid(&id("id1")).unwrap();
        let app = e.laid(&id("id2")).unwrap();
        app.rect.y - (domain.rect.y + domain.header)
    };
    assert!(below(&e) >= 0.0);
    change(&mut e, "id1", |w| {
        w.description = Some("Orders\nBilling\nSupport".into());
    });
    let moved = e.laid(&id("id2")).unwrap().rect;
    assert!(below(&e) >= 0.0, "{}", below(&e));
    assert!(moved.y > app.rect.y);
    assert_eq!(moved.x, app.rect.x);
    // The domain grows to hold it.
    let domain = e.laid(&id("id1")).unwrap().rect;
    assert!(domain.bottom() >= moved.bottom());
}

#[test]
fn a_name_at_its_kinds_size_is_left_out() {
    let mut e = engine();
    e.palette_drop(ConceptualKind::Domain, Point::new(300.0, 200.0));
    e.add_at_free_position(ConceptualKind::Actor);
    change(&mut e, "id1", |w| w.props.font_size = Some(20));
    assert_eq!(e.element(&id("id1")).unwrap().props.font_size, None);
    // An actor's name keeps its usual size, and its name sits where it always does.
    change(&mut e, "id2", |w| {
        w.props.font_size = Some(24);
        w.props.name_position = Some(NamePosition::Bottom);
    });
    let actor = &e.element(&id("id2")).unwrap().props;
    assert_eq!((actor.font_size, actor.name_position), (None, None));
}

#[test]
fn a_component_box_or_process_grows_to_fit_its_description() {
    let mut e = engine_of(serde_json::json!([
        { "id": "p1", "kind": "process", "label": "Check", "x": 40, "y": 40 },
        { "id": "c1", "kind": "component", "label": "Billing", "x": 400, "y": 40 },
    ]));
    assert_eq!(e.laid(&id("p1")).unwrap().rect.height, 40.0);
    change(&mut e, "p1", |w| {
        w.description = Some("Checks each order".into());
    });
    let process = e.laid(&id("p1")).unwrap();
    // Its name, a line or two of description, and the padding, on the grid.
    assert!(process.rect.height >= 60.0, "{}", process.rect.height);
    assert_eq!(process.rect.height % 20.0, 0.0);
    assert_eq!(
        <Conceptual as DiagramType>::resize_limits(&e, process)
            .min_size
            .height,
        60.0
    );
    let usual = e.laid(&id("c1")).unwrap().rect.height;
    change(&mut e, "c1", |w| w.description = Some("word ".repeat(30)));
    let component = e.laid(&id("c1")).unwrap();
    assert!(component.rect.height > usual, "{}", component.rect.height);
    assert_eq!(component.header, 60.0);
}

#[test]
fn a_process_sized_by_hand_grows_when_given_a_description() {
    let mut e = engine_of(serde_json::json!([
        { "id": "p1", "kind": "process", "label": "Check", "x": 40, "y": 40,
          "width": 140, "height": 40 },
    ]));
    change(&mut e, "p1", |w| {
        w.description = Some("Checks each order".into());
    });
    let height = e.element(&id("p1")).unwrap().height.unwrap();
    assert!(height >= 60.0, "{height}");
    // Not again, once it has one: then the size set by hand is kept.
    change(&mut e, "p1", |w| w.height = Some(40.0));
    change(&mut e, "p1", |w| {
        w.description = Some("Checks orders".into());
    });
    assert_eq!(e.element(&id("p1")).unwrap().height, Some(40.0));
}

#[test]
fn a_database_keeps_its_description_unseen() {
    let mut e = engine_of(serde_json::json!([
        { "id": "d1", "kind": "component", "label": "Orders", "x": 40, "y": 40,
          "componentType": "database", "description": "Kept" },
    ]));
    change(&mut e, "d1", |w| w.description = Some("Changed".into()));
    let database = e.laid(&id("d1")).unwrap();
    assert_eq!(database.el.description.as_deref(), Some("Kept"));
    assert_eq!(database.rect.size(), FIGURE_SIZE);
}

#[test]
fn an_applications_header_grows_for_a_larger_name() {
    let mut e = engine();
    e.add_at_free_position(ConceptualKind::Application);
    change(&mut e, "id1", |w| w.description = Some("Sales".into()));
    // The 60 px header, with room for the description under the name.
    assert_eq!(e.laid(&id("id1")).unwrap().header, 60.0);
    change(&mut e, "id1", |w| w.props.font_size = Some(24));
    // A 36 px line rather than 24: 20 more, on the grid.
    assert_eq!(e.laid(&id("id1")).unwrap().header, 80.0);
    change(&mut e, "id1", |w| w.props.font_size = Some(12));
    assert_eq!(e.laid(&id("id1")).unwrap().header, 60.0);
}

fn engine_of(elements: serde_json::Value) -> Engine<Conceptual> {
    Engine::new(
        serde_json::from_value(elements).unwrap(),
        Vec::new(),
        DiagramColors::default(),
    )
    .with_measure(&ESTIMATE)
}

#[test]
fn putting_an_element_in_a_container_its_drawn_inside_keeps_it_there() {
    // Sales's name band runs from 100 to 140.
    for (y, kept) in [(300.0, 300.0), (120.0, 140.0)] {
        let mut e = engine_of(serde_json::json!([
            { "id": "d1", "kind": "domain", "label": "Sales", "x": 100, "y": 100, "width": 800, "height": 400 },
            { "id": "a1", "kind": "application", "label": "CRM", "x": 400, "y": y },
        ]));
        let with = e.element(&id("a1")).unwrap().clone();
        e.apply_changes(&id("a1"), with, Some(id("d1")));
        let a1 = e.laid(&id("a1")).unwrap();
        assert_eq!(a1.el.parent_id, Some(id("d1")));
        // Only moved down, below the name, when it was over it.
        assert_eq!((a1.rect.x, a1.rect.y), (400.0, kept), "{y}");
    }
}

#[test]
fn lists_what_an_element_in_nothing_is_drawn_inside_first_the_innermost_at_the_top() {
    // Beta holds Core, and a loose process is drawn inside both, and another inside
    // neither.
    let mut e = engine_of(serde_json::json!([
        { "id": "a1", "kind": "application", "label": "Alpha", "x": 0, "y": 0, "width": 300, "height": 200 },
        { "id": "a2", "kind": "application", "label": "Beta", "x": 400, "y": 0, "width": 600, "height": 400 },
        { "id": "k1", "kind": "component", "label": "Core", "x": 600, "y": 80, "width": 300, "height": 200, "parentId": "a2" },
        { "id": "p1", "kind": "process", "label": "Quote", "x": 640, "y": 160 },
        { "id": "p2", "kind": "process", "label": "Refund", "x": 40, "y": 500 },
        { "id": "p3", "kind": "process", "label": "Order", "x": 440, "y": 300, "parentId": "a2" },
    ]));
    let mut options = |of: &str| {
        e.select(&id(of));
        e.parent_options()
            .into_iter()
            .map(|(_, label)| label)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        options("p1"),
        [
            "Core (Component)",
            "Beta (Application)",
            "Alpha (Application)"
        ]
    );
    // The usual order for one drawn inside nothing, or already in an application.
    let usual = [
        "Alpha (Application)",
        "Beta (Application)",
        "Core (Component)",
    ];
    assert_eq!(options("p2"), usual);
    assert_eq!(options("p3"), usual);
}

#[test]
fn an_applications_header_is_just_tall_enough_for_its_name_without_a_description() {
    let mut e = engine();
    e.add_at_free_position(ConceptualKind::Application);
    change(&mut e, "id1", |w| w.description = Some(" ".into()));
    // The usual 40 px header, as a component's.
    assert_eq!(e.laid(&id("id1")).unwrap().header, 40.0);
    change(&mut e, "id1", |w| w.props.font_size = Some(24));
    assert_eq!(e.laid(&id("id1")).unwrap().header, 60.0);
}

#[test]
fn processes_jobs_and_entities_resize_down_to_their_starting_height() {
    let mut e = engine();
    for kind in [
        ConceptualKind::Process,
        ConceptualKind::Job,
        ConceptualKind::Entity,
    ] {
        e.add_at_free_position(kind);
    }
    for of in ["id1", "id2", "id3"] {
        let laid = e.laid(&id(of)).unwrap().clone();
        assert_eq!(laid.info.resizable, hiero_core::model::Resizable::Both);
        let limits = Conceptual::resize_limits(&e, &laid);
        assert_eq!(limits.min_size, Size::new(120.0, 40.0));
    }
}

#[test]
fn font_sizes_are_whole_pixels_in_range() {
    let mut with = engine_element(ConceptualKind::Process);
    with.props.font_size = Some(60);
    assert_eq!(
        Conceptual::validate_element(&with).unwrap_err(),
        "Font size must be from 8 to 48."
    );
    with.props.font_size = Some(8);
    assert!(Conceptual::validate_element(&with).is_ok());
}

fn engine_element(kind: ConceptualKind) -> El<Conceptual> {
    let mut e = engine();
    e.add_at_free_position(kind);
    e.element(&id("id1")).unwrap().clone()
}
