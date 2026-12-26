use super::*;
use crate::model::NamePosition;
use hiero_core::figures::component::FIGURE_SIZE;
use hiero_core::geometry::GRID;
use hiero_core::geometry::Point;
use hiero_core::look::container_description;
use hiero_core::text::EstimateText;

mod arrows;
mod sizes;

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
