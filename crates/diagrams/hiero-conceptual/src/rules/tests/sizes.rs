//! How big elements are for their names, descriptions, and font sizes.

use super::*;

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
