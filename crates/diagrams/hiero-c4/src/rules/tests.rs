use super::*;
use crate::model::{Color, QUEUE_SIZE, SERVICE_SIZE};
use hiero_core::geometry::Point;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

pub(crate) fn engine() -> Engine<C4> {
    let mut n = 0;
    Engine::new(Vec::new(), Vec::new(), NoColors {})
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
fn elements_move_in_half_grid_steps_and_keep_whole_grid_sizes() {
    use hiero_core::engine::{Corner, Dir};
    use hiero_core::geometry::Rect;
    let mut e = engine();
    e.add_at_free_position(C4Kind::System);
    let at = id("id1");
    e.replace(&at, |el| hiero_core::model::Element {
        x: 80.0,
        y: 80.0,
        ..el
    });
    e.arrow_key(&at, Dir::Right, false);
    e.arrow_key(&at, Dir::Down, false);
    let rect = |e: &Engine<_>| e.laid(&at).unwrap().rect;
    assert_eq!(rect(&e), Rect::new(90.0, 90.0, 240.0, 160.0));
    // Resized from either corner, it keeps whole grid sizes.
    e.resize_key(&at, Corner::BottomRight, Dir::Right, false);
    assert_eq!(rect(&e), Rect::new(90.0, 90.0, 240.0 + 20.0, 160.0));
    e.resize_key(&at, Corner::TopLeft, Dir::Left, false);
    assert_eq!(rect(&e), Rect::new(70.0, 90.0, 240.0 + 40.0, 160.0));
}

/// Applies `change` to element `of`, as its properties panel does.
fn change(e: &mut Engine<C4>, of: &str, change: impl FnOnce(&mut El<C4>)) {
    let mut with = e.element(&id(of)).unwrap().clone();
    change(&mut with);
    e.select(&id(of));
    C4::apply_element(
        e,
        &id(of),
        with,
        e.element(&id(of)).unwrap().parent_id.clone(),
    );
}

#[test]
fn a_systems_or_containers_diagram_starts_with_a_boundary_round_it() {
    let mut e = engine();
    e.add_at_free_position(C4Kind::System);
    e.add_entry_at_free_position(PALETTE.iter().find(|k| k.label == "Service").unwrap());
    e.add_at_free_position(C4Kind::Person);
    change(&mut e, "id1", |w| w.label = "Internet Banking".into());
    change(&mut e, "id2", |w| w.label = "Orders API".into());
    let el = |of: &str| e.element(&id(of)).unwrap().clone();
    let (subtype, boundary) = sub_diagram(&el("id1")).unwrap();
    assert_eq!(subtype, "container");
    assert_eq!(boundary.kind, C4Kind::Boundary);
    assert_eq!(boundary.label, "Internet Banking");
    assert_eq!(type_line(&boundary), "[Software System]");
    let (subtype, boundary) = sub_diagram(&el("id2")).unwrap();
    assert_eq!(subtype, "component");
    assert_eq!(boundary.label, "Orders API");
    assert_eq!(type_line(&boundary), "[Container]");
    assert!(sub_diagram(&el("id3")).is_none());
}

#[test]
fn rehoming_moves_an_element_into_the_node_its_dropped_on() {
    use hiero_core::engine::Placement;
    let mut e = engine();
    e.add_at_free_position(C4Kind::Boundary);
    e.add_at_free_position(C4Kind::Boundary);
    e.add_at_free_position(C4Kind::Container);
    let place = |x: f64, y: f64, parent: Option<&str>| Placement {
        position: Point::new(x, y),
        parent_id: parent.map(id),
    };
    e.commit_move(&id("id1"), place(0.0, 0.0, None));
    e.commit_move(&id("id2"), place(800.0, 0.0, None));
    e.commit_move(&id("id3"), place(40.0, 60.0, Some("id1")));
    e.set_rehoming(true);
    let moved = |e: &Engine<C4>, x: f64, y: f64| {
        let laid = e.laid(&id("id3")).unwrap();
        e.move_placement(laid, Point::new(x, y)).parent_id
    };
    let own = e.laid(&id("id1")).unwrap().rect;
    let other = e.laid(&id("id2")).unwrap().rect;
    let size = e.laid(&id("id3")).unwrap().rect.size();
    // Its centre on the other node: it goes into it.
    let over = other.center();
    assert_eq!(
        moved(&e, over.x - size.width / 2.0, over.y - size.height / 2.0),
        Some(id("id2"))
    );
    // Partly out of its own, onto nothing: it stays in its own, which grows to hold it.
    assert_eq!(
        moved(&e, own.right() - size.width / 2.0, own.y + 60.0),
        Some(id("id1"))
    );
    // Clear of its own, onto nothing: it's in none.
    assert_eq!(moved(&e, own.right() + 20.0, own.y), None);
}

#[test]
fn boundaries_take_no_arrows() {
    let mut e = engine();
    e.add_at_free_position(C4Kind::Person);
    e.add_at_free_position(C4Kind::System);
    e.add_at_free_position(C4Kind::Boundary);
    assert!(e.can_connect(&id("id1"), &id("id2")));
    assert!(e.can_connect(&id("id2"), &id("id1")));
    assert!(!e.can_connect(&id("id1"), &id("id3")));
    assert!(!e.can_connect(&id("id3"), &id("id1")));
}

#[test]
fn the_palette_offers_container_then_each_kind_of_container() {
    let labels: Vec<&str> = PALETTE.iter().map(KindInfo::entry_label).collect();
    assert_eq!(
        labels,
        [
            "Person",
            "System",
            "Container",
            "Component",
            "Element",
            "System",
            "Container",
            "Group",
            "Website",
            "Static Content",
            "Backend",
            "Service",
            "Queue",
            "Topic",
            "Store",
            "Database",
            "Deployment Node",
            "Infrastructure Node"
        ]
    );
    // Only a deployment diagram offers the last two, after the rest, so theirs keep their
    // shortcuts.
    let hidden: Vec<&str> = PALETTE
        .iter()
        .filter(|k| k.palette_hidden)
        .map(KindInfo::entry_label)
        .collect();
    assert_eq!(hidden, ["Deployment Node", "Infrastructure Node"]);
    // The boundaries, the kinds of container, and the deployment's each come under a
    // heading of their own.
    let headings: Vec<(&str, &str)> = PALETTE
        .iter()
        .filter_map(|k| Some((k.palette_heading?, k.entry_label())))
        .collect();
    assert_eq!(
        headings,
        [
            ("Boundaries", "System"),
            ("Containers", "Website"),
            ("Deployment", "Deployment Node")
        ]
    );
    // The kinds themselves are seven, a boundary still called one.
    let kinds: Vec<(C4Kind, &str)> = C4::kinds().iter().map(|k| (k.kind, k.label)).collect();
    assert_eq!(
        kinds,
        [
            (C4Kind::Person, "Person"),
            (C4Kind::System, "System"),
            (C4Kind::Container, "Container"),
            (C4Kind::Component, "Component"),
            (C4Kind::Element, "Element"),
            (C4Kind::Boundary, "Boundary"),
            (C4Kind::InfrastructureNode, "Infrastructure Node")
        ]
    );
    // Each boundary entry adds a boundary of its type, named after it.
    let mut b = engine();
    let boundary = |label: &str| {
        PALETTE
            .iter()
            .find(|k| k.kind == C4Kind::Boundary && k.entry_label() == label)
            .unwrap()
    };
    b.add_entry_at_free_position(boundary("System"));
    b.add_entry_at_free_position(boundary("Container"));
    let made = |of: &str| b.element(&id(of)).unwrap().clone();
    assert_eq!(
        (made("id1").label.as_str(), made("id1").props.boundary_type),
        ("System", None)
    );
    assert_eq!(
        (made("id2").label.as_str(), made("id2").props.boundary_type),
        ("Container", Some(BoundaryType::Container))
    );
    assert_eq!(type_line(&made("id2")), "[Container]");
    let laid = b.laid(&id("id2")).unwrap().clone();
    assert_eq!(C4::kind_description(&b, &laid), "Boundary (Container)");
    // Each container entry adds a container of its type, named after it; the generic one,
    // a plain box. Its type can be changed afterwards.
    let mut e = engine();
    let entry = |label: &str| {
        PALETTE
            .iter()
            .find(|k| k.kind == C4Kind::Container && k.entry_label() == label)
            .unwrap()
    };
    e.add_entry_at_free_position(entry("Database"));
    e.palette_drop_entry(entry("Queue"), Point::new(800.0, 600.0));
    e.add_entry_at_free_position(entry("Container"));
    let el = |e: &Engine<C4>, of: &str| e.element(&id(of)).unwrap().clone();
    assert_eq!(
        el(&e, "id1").props.container_type,
        Some(ContainerType::Database)
    );
    assert_eq!(el(&e, "id1").label, "Database");
    assert_eq!(el(&e, "id1").kind, C4Kind::Container);
    assert_eq!(
        el(&e, "id2").props.container_type,
        Some(ContainerType::Queue)
    );
    assert_eq!(e.laid(&id("id2")).unwrap().rect.size(), QUEUE_SIZE);
    assert_eq!(el(&e, "id3").props.container_type, None);
    assert_eq!(el(&e, "id3").label, "Container");
    let laid = e.laid(&id("id1")).unwrap().clone();
    assert_eq!(C4::kind_description(&e, &laid), "Container (Database)");
    change(&mut e, "id1", |w| {
        w.props.container_type = Some(ContainerType::Store);
    });
    assert_eq!(
        el(&e, "id1").props.container_type,
        Some(ContainerType::Store)
    );
}

#[test]
fn whatever_is_drawn_as_a_person_or_robot_is_a_persons_size_on_the_grid() {
    use crate::model::{CONTAINER_SIZE, PERSON_SIZE, SYSTEM_SIZE};
    let mut e = engine();
    e.add_at_free_position(C4Kind::Person);
    e.add_at_free_position(C4Kind::System);
    e.add_at_free_position(C4Kind::Container);
    let size = |e: &Engine<C4>, of: &str| e.laid(&id(of)).unwrap().rect.size();
    // A person's box is as large as a system's or a container's: its circle stands on top.
    assert_eq!(size(&e, "id1"), PERSON_SIZE);
    assert_eq!(PERSON_SIZE, SYSTEM_SIZE);
    assert_eq!(PERSON_SIZE, CONTAINER_SIZE);
    change(&mut e, "id2", |w| {
        w.props.c4_shape = Some(ExtraShape::Person);
    });
    assert_eq!(size(&e, "id2"), PERSON_SIZE);
    // Even a service, whose hexagon is narrower, is a person's size drawn as a robot.
    change(&mut e, "id3", |w| {
        w.props.container_type = Some(ContainerType::Service);
        w.props.c4_shape = Some(ExtraShape::Robot);
    });
    assert_eq!(size(&e, "id3"), PERSON_SIZE);
    change(&mut e, "id1", |w| {
        w.props.c4_shape = Some(ExtraShape::Robot);
    });
    assert_eq!(size(&e, "id1"), PERSON_SIZE);
}

#[test]
fn a_containers_type_sets_its_shape_size_and_reading() {
    let mut e = engine();
    e.add_at_free_position(C4Kind::Container);
    let el = |e: &Engine<C4>| e.element(&id("id1")).unwrap().clone();
    assert_eq!(shape_of(&el(&e)), C4Shape::Box);
    assert_eq!(type_line(&el(&e)), "[Container]");
    change(&mut e, "id1", |w| {
        w.props.container_type = Some(ContainerType::Queue);
        w.props.technology = Some(" Kafka ".into());
        w.props.type_name = Some("Bus".into());
    });
    assert_eq!(e.announcement, "Container set to queue.");
    assert_eq!(shape_of(&el(&e)), C4Shape::Pipe);
    assert_eq!(type_line(&el(&e)), "[Container: Kafka]");
    // A container can't rename its type.
    assert_eq!(el(&e).props.type_name, None);
    assert_eq!(e.laid(&id("id1")).unwrap().rect.size(), QUEUE_SIZE);
    change(&mut e, "id1", |w| {
        w.props.container_type = Some(ContainerType::Service);
    });
    assert_eq!(e.laid(&id("id1")).unwrap().rect.size(), SERVICE_SIZE);
    change(&mut e, "id1", |w| w.props.color = Some(Color::Red));
    let laid = e.laid(&id("id1")).unwrap().clone();
    assert_eq!(
        C4::kind_description(&e, &laid),
        "Container (Service, Kafka, red)"
    );
}

#[test]
fn boundaries_are_round_a_system_or_a_container_and_nest() {
    let mut e = engine();
    e.palette_drop(C4Kind::Boundary, Point::new(600.0, 400.0));
    e.palette_drop(C4Kind::Boundary, Point::new(500.0, 350.0));
    assert_eq!(e.element(&id("id2")).unwrap().parent_id, Some(id("id1")));
    change(&mut e, "id2", |w| {
        w.props.boundary_type = Some(BoundaryType::Container);
    });
    assert_eq!(e.announcement, "System set to a container boundary.");
    assert_eq!(
        type_line(e.element(&id("id1")).unwrap()),
        "[Software System]"
    );
    assert_eq!(type_line(e.element(&id("id2")).unwrap()), "[Container]");
    e.palette_drop(C4Kind::Component, Point::new(400.0, 300.0));
    assert_eq!(e.element(&id("id3")).unwrap().parent_id, Some(id("id2")));
    let outer = e.laid(&id("id1")).unwrap().clone();
    assert!(e.accessible_label(&outer).contains("around System"));
    // The outer boundary can't be put inside the one it holds: it stays where it is.
    e.select(&id("id1"));
    assert!(e.parent_options().is_empty());
    let with = e.element(&id("id1")).unwrap().clone();
    C4::apply_element(&mut e, &id("id1"), with, Some(id("id2")));
    assert_eq!(e.element(&id("id1")).unwrap().parent_id, None);
    assert_eq!(e.element(&id("id2")).unwrap().parent_id, Some(id("id1")));
}

#[test]
fn people_and_systems_can_name_their_own_type() {
    let mut e = engine();
    e.add_at_free_position(C4Kind::Person);
    e.add_at_free_position(C4Kind::System);
    let type_of = |e: &Engine<C4>, of: &str| type_line(e.element(&id(of)).unwrap());
    assert_eq!(type_of(&e, "id1"), "[Person]");
    assert_eq!(type_of(&e, "id2"), "[Software System]");
    change(&mut e, "id1", |w| {
        w.props.type_name = Some(" Customer ".into());
    });
    change(&mut e, "id2", |w| {
        w.props.type_name = Some("External System".into());
        w.props.technology = Some("Java".into());
    });
    assert_eq!(type_of(&e, "id1"), "[Customer]");
    assert_eq!(type_of(&e, "id2"), "[External System]");
    // A system has no technology.
    assert_eq!(e.element(&id("id2")).unwrap().props.technology, None);
    change(&mut e, "id1", |w| w.props.type_name = Some("  ".into()));
    assert_eq!(type_of(&e, "id1"), "[Person]");
    let mut long = e.element(&id("id2")).unwrap().clone();
    long.props.type_name = Some("x".repeat(41));
    assert_eq!(
        C4::validate_element(&long).unwrap_err(),
        "Type must be 40 characters or fewer."
    );
}

#[test]
fn relationships_are_trimmed_and_described() {
    let arrow = normalized_arrow(C4Arrow {
        description: Some(" Uses ".into()),
        technology: Some(" ".into()),
        ..C4Arrow::default()
    });
    assert_eq!(arrow.description.as_deref(), Some("Uses"));
    assert_eq!(arrow.technology, None);
    assert_eq!(
        arrow_title(
            &C4Arrow {
                description: Some("Reads from".into()),
                technology: Some("SQL".into()),
                ..C4Arrow::default()
            },
            true,
            "Database"
        ),
        "To Database [SQL]: Reads from"
    );
    let long = C4Arrow {
        description: Some("x".repeat(151)),
        ..C4Arrow::default()
    };
    assert!(C4::validate_arrow(&long).is_err());
}

#[test]
fn arrows_are_called_relationships() {
    let mut e = engine();
    e.add_at_free_position(C4Kind::Person);
    e.add_at_free_position(C4Kind::System);
    change(&mut e, "id1", |w| w.label = "Customer".into());
    change(&mut e, "id2", |w| w.label = "Banking".into());
    e.add_connection(&id("id1"), &id("id2")).unwrap();
    assert_eq!(
        e.announcement,
        "Relationship from Customer to Banking added."
    );
}

#[test]
fn one_added_from_the_palette_has_room_for_a_persons_head() {
    let mut e = engine();
    e.add_at_free_position(C4Kind::Person);
    let first = e.laid(&id("id1")).unwrap().rect;
    assert_eq!((first.x, first.y), (20.0, 40.0));
    // The next goes beside it, not over it.
    e.add_at_free_position(C4Kind::Person);
    let next = e.laid(&id("id2")).unwrap().rect;
    assert!(!next.overlaps(&first));
    assert_eq!(next.y, 40.0);
}
