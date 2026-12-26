use super::*;

#[test]
fn connector_box_sits_before_the_target() {
    let p = connector_placement(Point::new(300.0, 50.0), Side::Left, 20.0);
    assert_eq!(p.rect, Rect::new(268.0, 40.0, 32.0, 20.0));
    assert_eq!(p.arrow_end, Point::new(268.0, 50.0));
    assert_eq!(p.text, Point::new(284.0, 54.2));
}

#[test]
fn labels_sit_left_of_travel() {
    let p = label_placement(Point::new(0.0, 0.0), Point::new(100.0, 0.0));
    assert_eq!(p.anchor, Point::new(3.0, -6.0));
    assert_eq!(p.vertical, Vertical::Bottom);
    assert!(return_arrow_placement(Point::new(0.0, 0.0), Point::new(10.0, 0.0)).is_none());
    let (a, b) = return_arrow_placement(Point::new(0.0, 0.0), Point::new(100.0, 0.0)).unwrap();
    assert_eq!((a, b), (Point::new(15.0, 7.0), Point::new(3.0, 7.0)));
}

#[test]
fn payload_icons_go_beside_the_start_opposite_the_text() {
    let start = Point::new(100.0, 100.0);
    let at = |to: (f64, f64), payload, both| {
        payload_icon_placement(start, Point::new(to.0, to.1), payload, both)
    };
    // An envelope 3px along a line going right, and 5px below it.
    assert_eq!(
        at((300.0, 100.0), ArrowPayload::Email, false),
        Some(Rect::new(103.0, 105.0, 16.0, 11.0))
    );
    // Above a line going left.
    assert_eq!(
        at((-100.0, 100.0), ArrowPayload::Email, false),
        Some(Rect::new(81.0, 84.0, 16.0, 11.0))
    );
    // A page left of a line going down.
    assert_eq!(
        at((100.0, 300.0), ArrowPayload::File, false),
        Some(Rect::new(83.0, 103.0, 12.0, 15.0))
    );
    // Past a bi-directional arrow's return arrow, which runs from 3px to 15px along.
    assert_eq!(
        at((300.0, 100.0), ArrowPayload::Email, true).unwrap().x,
        119.0
    );
    // At the start on a line too short for a return arrow.
    assert_eq!(
        at((120.0, 100.0), ArrowPayload::Email, true).unwrap().x,
        103.0
    );
    // None on a line with no length, or for no payload.
    assert_eq!(at((100.0, 100.0), ArrowPayload::File, false), None);
    assert_eq!(at((300.0, 100.0), ArrowPayload::None, false), None);
}

#[test]
fn payload_icons_are_an_envelope_or_a_page() {
    assert_eq!(
        payload_icon_paths(ArrowPayload::Email, Rect::new(0.0, 0.0, 16.0, 11.0)),
        ("M0 0H16V11H0Z".to_owned(), "M0 0L8 6.6L16 0".to_owned())
    );
    assert_eq!(
        payload_icon_paths(ArrowPayload::File, Rect::new(0.0, 0.0, 12.0, 15.0)),
        (
            "M0 0H8L12 4V15H0Z".to_owned(),
            "M8 0V4H12M2.5 7.5H9.5M2.5 10.5H9.5M2.5 12.75H9.5".to_owned()
        )
    );
}
