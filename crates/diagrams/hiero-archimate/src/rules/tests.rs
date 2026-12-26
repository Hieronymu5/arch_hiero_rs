use super::*;
use hiero_core::geometry::Point;
use hiero_core::model::Element;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

pub(crate) fn engine() -> Engine<Archimate> {
    let mut n = 0;
    Engine::new(Vec::new(), Vec::new(), NoColors {})
        .with_measure(&ESTIMATE)
        .with_ids(move || {
            n += 1;
            format!("id{n}")
        })
}

pub(crate) fn add(e: &mut Engine<Archimate>, kind: ArchimateKind, at: (f64, f64)) -> ElementId {
    // Free-standing, not in what's selected.
    e.clear_selection();
    e.add_at_free_position(kind);
    let id = e.elements().last().unwrap().id.clone();
    e.replace(&id, |el| Element {
        x: at.0,
        y: at.1,
        ..el
    });
    id
}

#[test]
fn a_new_relationship_is_the_one_archimate_means_between_its_kinds() {
    let mut e = engine();
    let node = add(&mut e, ArchimateKind::Node, (40.0, 40.0));
    let app = add(&mut e, ArchimateKind::ApplicationComponent, (400.0, 40.0));
    assert!(e.add_connection(&node, &app).is_some());
    let made = e.connections().last().unwrap();
    assert_eq!(made.props.relation_type, Relation::Serving);
    assert_eq!(
        Archimate::connection_name(&e, made),
        "Serving relationship from Node to Application Component"
    );
}

#[test]
fn an_element_holds_others_but_not_a_grouping() {
    let mut e = engine();
    let node = add(&mut e, ArchimateKind::Node, (40.0, 40.0));
    let grouping = add(&mut e, ArchimateKind::Grouping, (600.0, 40.0));
    let software = add(&mut e, ArchimateKind::SystemSoftware, (900.0, 40.0));
    for (child, parent) in [(&software, &node), (&grouping, &node)] {
        e.replace(child, |el| el.with_parent(Some(parent.clone())));
    }
    assert_eq!(
        e.element(&software).unwrap().parent_id.as_ref(),
        Some(&node)
    );
    assert_eq!(e.element(&grouping).unwrap().parent_id, None);
    // The node's grown to hold it, below its name.
    let node_rect = e.laid(&node).unwrap().rect;
    let soft_rect = e.laid(&software).unwrap().rect;
    assert!(
        node_rect.contains_rect(&soft_rect),
        "{node_rect:?} {soft_rect:?}"
    );
    let _ = Point::default();
}

#[test]
fn a_relationship_can_end_on_another_and_goes_with_it() {
    let mut e = engine();
    let a = add(&mut e, ArchimateKind::Process, (40.0, 40.0));
    let b = add(&mut e, ArchimateKind::Process, (400.0, 40.0));
    let data = add(&mut e, ArchimateKind::BusinessObject, (220.0, 300.0));
    let flow = e.add_connection(&a, &b).unwrap();
    let on_flow = ElementId(flow.0.clone());
    // Offered in the panel after the elements, and dropped onto its line.
    e.select(&data);
    let options = e.arrow_target_options();
    assert!(
        options
            .iter()
            .any(|(id, label)| *id == on_flow && label == "Relationship: Process → Process")
    );
    assert_eq!(
        e.connect_target_at(&data, Point::new(280.0, 80.0)),
        Some(on_flow.clone())
    );
    let association = e.add_connection(&data, &on_flow).unwrap();
    let made = e.connection(&association).unwrap();
    assert_eq!(made.props.relation_type, Relation::Association);
    assert_eq!(
        Archimate::connection_name(&e, made),
        "Association relationship from Business Object to Relationship: Process → Process"
    );
    // Not to a relationship it's already on, nor from one end of it to itself.
    assert!(!e.can_connect(&a, &on_flow));
    // Removing the flow removes what's on it.
    e.remove_connection(&flow);
    assert!(e.connections().is_empty());
}

#[test]
fn corners_move_with_relationships_whose_ends_move_together() {
    use hiero_core::arrow_path::{ArrowRoute, Routing};
    let mut e = engine();
    let a = add(&mut e, ArchimateKind::Process, (40.0, 40.0));
    let b = add(&mut e, ArchimateKind::Process, (400.0, 40.0));
    let data = add(&mut e, ArchimateKind::BusinessObject, (220.0, 300.0));
    let flow = e.add_connection(&a, &b).unwrap();
    let on_flow = e.add_connection(&data, &ElementId(flow.0.clone())).unwrap();
    let bend = |e: &mut Engine<Archimate>, id: &ConnectionId, at: (f64, f64)| {
        let route = ArrowRoute {
            routing: Routing::Elbow,
            vertices: vec![Point::new(at.0, at.1)],
            ..ArrowRoute::default()
        };
        e.set_arrow_route(id, route, "bend");
    };
    bend(&mut e, &flow, (300.0, 10.0));
    bend(&mut e, &on_flow, (260.0, 200.0));
    let corner = |e: &Engine<Archimate>, id: &ConnectionId| {
        e.route_of(e.connection(id).unwrap()).vertices[0]
    };
    // All three moved together: both relationships' corners go with them, the one on the
    // flow too.
    e.select(&a);
    e.toggle_selected(&b, None);
    e.toggle_selected(&data, None);
    let placements = e.group_placements(Point::new(40.0, 60.0));
    // While dragged, as drawn.
    let after = e.preview_placements(&placements);
    let shifts = e.moved_arrow_shifts(e.layout(), &after);
    assert_eq!(shifts.get(&flow), Some(&Point::new(40.0, 60.0)));
    assert_eq!(shifts.get(&on_flow), Some(&Point::new(40.0, 60.0)));
    e.commit_group_move(&placements);
    assert_eq!(corner(&e, &flow), Point::new(340.0, 70.0));
    assert_eq!(corner(&e, &on_flow), Point::new(300.0, 260.0));
    // One end alone: the corners stay where they were set.
    e.clear_selection();
    e.replace(&a, |el| Element {
        x: el.x + 100.0,
        ..el
    });
    assert_eq!(corner(&e, &flow), Point::new(340.0, 70.0));
    assert_eq!(corner(&e, &on_flow), Point::new(300.0, 260.0));
}

#[test]
fn corners_move_with_a_relationship_inside_a_moved_grouping() {
    use hiero_core::arrow_path::{ArrowRoute, Routing};
    let mut e = engine();
    let group = add(&mut e, ArchimateKind::Grouping, (0.0, 0.0));
    e.commit_resize(
        &group,
        hiero_core::geometry::Rect::new(0.0, 0.0, 600.0, 300.0),
    );
    let a = add(&mut e, ArchimateKind::Process, (40.0, 60.0));
    let b = add(&mut e, ArchimateKind::Process, (400.0, 60.0));
    for id in [&a, &b] {
        e.replace(id, |el| Element {
            parent_id: Some(group.clone()),
            ..el
        });
    }
    let flow = e.add_connection(&a, &b).unwrap();
    let route = ArrowRoute {
        routing: Routing::Elbow,
        vertices: vec![Point::new(300.0, 200.0)],
        ..ArrowRoute::default()
    };
    e.set_arrow_route(&flow, route, "bend");
    let laid = e.laid(&group).unwrap().clone();
    let placement = e.move_placement(&laid, Point::new(100.0, 40.0));
    e.commit_move(&group, placement);
    assert_eq!(
        e.laid(&a).unwrap().rect.position(),
        Point::new(140.0, 100.0)
    );
    let corner = e.route_of(e.connection(&flow).unwrap()).vertices[0];
    assert_eq!(corner, Point::new(400.0, 240.0));
}

#[test]
fn removing_an_element_removes_what_is_on_its_relationships() {
    let mut e = engine();
    let a = add(&mut e, ArchimateKind::Process, (40.0, 40.0));
    let b = add(&mut e, ArchimateKind::Process, (400.0, 40.0));
    let data = add(&mut e, ArchimateKind::BusinessObject, (220.0, 300.0));
    let flow = e.add_connection(&a, &b).unwrap();
    e.add_connection(&data, &ElementId(flow.0)).unwrap();
    e.base_remove(&a);
    assert!(e.connections().is_empty());
}

#[test]
fn a_relationship_keeps_only_the_fields_its_kind_has() {
    let stored = normalized_arrow(ArchimateArrow {
        relation_type: Relation::Serving,
        access_type: AccessType::Read,
        influence_strength: Some("+".into()),
        directed: true,
        label: Some("  ".into()),
        source_multiplicity: Some(" 1 ".into()),
        ..ArchimateArrow::default()
    });
    assert_eq!(
        stored,
        ArchimateArrow {
            relation_type: Relation::Serving,
            source_multiplicity: Some("1".into()),
            ..ArchimateArrow::default()
        }
    );
}
