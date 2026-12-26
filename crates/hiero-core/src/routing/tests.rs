use super::*;

fn ends(id: &str, source: &str, target: &str) -> ConnectionEnds {
    ConnectionEnds {
        id: id.into(),
        source_id: source.into(),
        target_id: target.into(),
        manual_offset: None,
    }
}

#[test]
fn facing_sides() {
    let a = Rect::new(0.0, 0.0, 100.0, 50.0);
    assert_eq!(
        facing_side(&a, &Rect::new(300.0, 0.0, 100.0, 50.0)),
        Side::Right
    );
    assert_eq!(
        facing_side(&a, &Rect::new(0.0, 300.0, 100.0, 50.0)),
        Side::Bottom
    );
    assert_eq!(
        facing_side(&a, &Rect::new(-300.0, 10.0, 100.0, 50.0)),
        Side::Left
    );
    assert_eq!(
        facing_side(&a, &Rect::new(10.0, -300.0, 100.0, 50.0)),
        Side::Top
    );
}

#[test]
fn arrows_meet_a_centred_element_in_the_middle_of_its_side() {
    let centred: HashSet<ElementId> = ["a".into()].into();
    let route = |b: Rect| {
        let rects: HashMap<ElementId, Rect> = [
            ("a".into(), Rect::new(0.0, 0.0, 120.0, 80.0)),
            ("b".into(), b),
        ]
        .into();
        route_connections_centred(&rects, &[ends("1", "a", "b")], &centred)
            [&ConnectionId::from("1")]
    };
    // Below and reaching across its middle: straight down from the middle, wherever the
    // other element is.
    for x in [-40.0, 0.0, 30.0] {
        let r = route(Rect::new(x, 300.0, 140.0, 40.0));
        assert_eq!(r.from, Point::new(60.0, 80.0), "x: {x}");
        assert_eq!(r.to, Point::new(60.0, 300.0), "x: {x}");
    }
    // Off to one side, but still facing its bottom: from the middle, at a slant.
    let r = route(Rect::new(100.0, 300.0, 140.0, 40.0));
    assert_eq!(r.from, Point::new(60.0, 80.0));
    assert_eq!(r.to, Point::new(170.0, 300.0));
    // A centred end ignores being moved by hand.
    let rects: HashMap<ElementId, Rect> = [
        ("a".into(), Rect::new(0.0, 0.0, 120.0, 80.0)),
        ("b".into(), Rect::new(0.0, 300.0, 140.0, 40.0)),
    ]
    .into();
    let moved = ConnectionEnds {
        manual_offset: Some(100.0),
        ..ends("1", "b", "a")
    };
    let r = route_connections_centred(&rects, &[moved], &centred)[&ConnectionId::from("1")];
    assert_eq!(
        (r.from, r.to),
        (Point::new(60.0, 300.0), Point::new(60.0, 80.0))
    );
}

#[test]
fn spreads_arrows_on_a_side() {
    let rects: HashMap<ElementId, Rect> = [
        ("a".into(), Rect::new(0.0, 0.0, 100.0, 90.0)),
        ("b".into(), Rect::new(300.0, -100.0, 100.0, 90.0)),
        ("c".into(), Rect::new(300.0, 100.0, 100.0, 90.0)),
    ]
    .into();
    let routes = route_connections(&rects, &[ends("1", "a", "b"), ends("2", "a", "c")]);
    assert_eq!(
        routes[&ConnectionId::from("1")].from,
        Point::new(100.0, 30.0)
    );
    assert_eq!(
        routes[&ConnectionId::from("2")].from,
        Point::new(100.0, 60.0)
    );
    assert_eq!(
        routes[&ConnectionId::from("1")].to,
        Point::new(300.0, -55.0)
    );
}

#[test]
fn manual_offsets_run_straight() {
    let rects: HashMap<ElementId, Rect> = [
        ("a".into(), Rect::new(0.0, 0.0, 100.0, 100.0)),
        ("b".into(), Rect::new(300.0, 40.0, 100.0, 100.0)),
    ]
    .into();
    let mut c = ends("1", "a", "b");
    c.manual_offset = Some(70.0);
    let route = route_connections(&rects, &[c])[&ConnectionId::from("1")];
    assert!(route.placed_by_hand);
    assert_eq!(route.from, Point::new(100.0, 70.0));
    assert_eq!(route.to, Point::new(300.0, 70.0));
    let range = straight_range(&rects[&"a".into()], &rects[&"b".into()]).unwrap();
    assert_eq!((range.start, range.end), (50.0, 90.0));
}

fn boxes(list: &[(&str, Rect)]) -> HashMap<ElementId, Rect> {
    list.iter().map(|(id, r)| ((*id).into(), *r)).collect()
}

fn box_at(x: f64, y: f64) -> Rect {
    Rect::new(x, y, 200.0, 100.0)
}

#[test]
fn runs_automatic_arrows_straight_in_the_middle_of_the_overlap() {
    // Side by side, the target 40 lower: their sides overlap from y 40 to 100.
    let rects = boxes(&[
        ("s", box_at(0.0, 0.0)),
        ("t", box_at(400.0, 40.0)),
        ("far", box_at(400.0, 600.0)),
    ]);
    let routes = route_connections(&rects, &[ends("a", "s", "t"), ends("b", "s", "far")]);
    let a = routes[&ConnectionId::from("a")];
    assert_eq!(
        (a.from, a.to),
        (Point::new(200.0, 70.0), Point::new(400.0, 70.0))
    );
    assert!(!a.placed_by_hand);
    // No overlap: direct, between the middles of the sides.
    let b = routes[&ConnectionId::from("b")];
    assert_eq!(
        (b.from, b.to),
        (Point::new(100.0, 100.0), Point::new(500.0, 600.0))
    );
}

#[test]
fn runs_each_arrow_to_a_wide_element_straight_from_the_element_above_it() {
    let rects = boxes(&[
        ("wide", Rect::new(0.0, 300.0, 500.0, 100.0)),
        ("left", Rect::new(40.0, 0.0, 120.0, 100.0)),
        ("right", Rect::new(260.0, 0.0, 200.0, 100.0)),
    ]);
    let routes = route_connections(
        &rects,
        &[ends("a", "left", "wide"), ends("b", "wide", "right")],
    );
    let a = routes[&ConnectionId::from("a")];
    assert_eq!(
        (a.from, a.to),
        (Point::new(100.0, 100.0), Point::new(100.0, 300.0))
    );
    let b = routes[&ConnectionId::from("b")];
    assert_eq!(
        (b.from, b.to),
        (Point::new(360.0, 300.0), Point::new(360.0, 100.0))
    );
}

#[test]
fn goes_direct_when_there_is_no_room_to_run_straight() {
    // Two arrows between the same elements, whose overlap (50–90) only fits one.
    let rects = boxes(&[("s", box_at(0.0, 0.0)), ("t", box_at(400.0, 40.0))]);
    let routes = route_connections(&rects, &[ends("a", "s", "t"), ends("b", "s", "t")]);
    let a = routes[&ConnectionId::from("a")];
    assert_eq!((a.from.y, a.to.y), (70.0, 70.0));
    let b = routes[&ConnectionId::from("b")];
    assert_ne!(b.from.y, b.to.y);
}

#[test]
fn keeps_automatic_arrows_clear_of_moved_ones() {
    let rects = boxes(&[
        ("s", box_at(0.0, 0.0)),
        ("t", box_at(400.0, 40.0)),
        ("t2", box_at(400.0, 0.0)),
    ]);
    let mut moved = ends("moved", "s", "t");
    moved.manual_offset = Some(70.0);
    let routes = route_connections(&rects, &[moved, ends("auto", "s", "t2")]);
    // As near the middle (50) as keeps it 40 from the moved one.
    let auto = routes[&ConnectionId::from("auto")];
    assert_eq!((auto.from.y, auto.to.y), (30.0, 30.0));
}

#[test]
fn self_arrows_are_not_routed() {
    let rects: HashMap<ElementId, Rect> = [("a".into(), Rect::new(0.0, 0.0, 10.0, 10.0))].into();
    assert!(route_connections(&rects, &[ends("1", "a", "a")]).is_empty());
}

#[test]
fn connector_box_sits_before_the_target() {
    let p = connector_placement(Point::new(300.0, 50.0), Side::Left, 20.0);
    assert_eq!(p.rect, Rect::new(268.0, 40.0, 32.0, 20.0));
    assert_eq!(p.arrow_end, Point::new(268.0, 50.0));
    assert_eq!(p.text, Point::new(284.0, 54.2));
}

#[test]
fn finds_where_a_line_from_outside_crosses_into_a_box() {
    let rect = Rect::new(100.0, 100.0, 200.0, 100.0);
    let p = Point::new;
    assert_eq!(
        entry_into(p(0.0, 150.0), p(200.0, 150.0), rect),
        Some(Entry {
            point: p(100.0, 150.0),
            side: Side::Left,
            along: 0.5
        })
    );
    assert_eq!(
        entry_into(p(200.0, 0.0), p(200.0, 150.0), rect),
        Some(Entry {
            point: p(200.0, 100.0),
            side: Side::Top,
            along: 100.0 / 150.0
        })
    );
    let right = entry_into(p(400.0, 160.0), p(200.0, 150.0), rect).unwrap();
    assert_eq!(right.side, Side::Right);
    // A slanted line from above and left crosses the top's line before the box starts,
    // so it enters through the left.
    let slanted = entry_into(p(0.0, 80.0), p(200.0, 160.0), rect).unwrap();
    assert_eq!((slanted.side, slanted.point), (Side::Left, p(100.0, 120.0)));
    // Nothing for a line from inside, or one that misses or stops short.
    assert_eq!(entry_into(p(150.0, 150.0), p(400.0, 150.0), rect), None);
    assert_eq!(entry_into(p(0.0, 0.0), p(400.0, 0.0), rect), None);
    assert_eq!(entry_into(p(0.0, 150.0), p(50.0, 150.0), rect), None);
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

/// An element's id, and its x, y, width, and height.
type Placed<'a> = (&'a str, (f64, f64, f64, f64));

fn rect_map(rects: &[Placed<'_>]) -> HashMap<ElementId, Rect> {
    rects
        .iter()
        .map(|(id, (x, y, w, h))| ((*id).into(), Rect::new(*x, *y, *w, *h)))
        .collect()
}

/// Whether two routes cross, away from their ends.
fn crosses(p: &Route, q: &Route) -> bool {
    let d = (p.to.x - p.from.x) * (q.to.y - q.from.y) - (p.to.y - p.from.y) * (q.to.x - q.from.x);
    if d == 0.0 {
        return false;
    }
    let t = ((q.from.x - p.from.x) * (q.to.y - q.from.y)
        - (q.from.y - p.from.y) * (q.to.x - q.from.x))
        / d;
    let u = ((q.from.x - p.from.x) * (p.to.y - p.from.y)
        - (q.from.y - p.from.y) * (p.to.x - p.from.x))
        / d;
    t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0
}

fn route<'a>(routes: &'a HashMap<ConnectionId, Route>, id: &str) -> &'a Route {
    &routes[&ConnectionId::from(id)]
}

#[test]
fn an_arrow_arriving_at_a_side_goes_between_a_straight_one_and_the_sides_end() {
    let rects = rect_map(&[
        ("hub", (0.0, 200.0, 200.0, 100.0)),
        ("t1", (600.0, 0.0, 200.0, 100.0)),
        ("t2", (600.0, 200.0, 200.0, 100.0)),
    ]);
    let routes = route_connections(&rects, &[ends("out", "hub", "t2"), ends("in", "t1", "hub")]);
    // Level with the hub, straight across its middle; from higher up, halfway to the top.
    assert_eq!(route(&routes, "out").from.y, 250.0);
    assert_eq!(route(&routes, "in").to.y, 225.0);
}

/// A person above a row of five, as Auto Arrange leaves a person using each of them.
fn person_over_a_row() -> HashMap<ElementId, Rect> {
    let mut rects = rect_map(&[("p", (640.0, 0.0, 200.0, 160.0))]);
    for i in 0..5 {
        rects.insert(
            format!("c{i}").as_str().into(),
            Rect::new(f64::from(i) * 300.0, 300.0, 240.0, 140.0),
        );
    }
    rects
}

#[test]
fn a_slanted_arrow_leaves_from_the_bottom_where_the_side_would_run_it_through_others() {
    let rects = person_over_a_row();
    let arrows: Vec<ConnectionEnds> = (0..5)
        .map(|i| ends(&format!("c{i}"), "p", &format!("c{i}")))
        .collect();
    for r in route_connections(&rects, &arrows).values() {
        assert_eq!((r.from_side, r.to_side), (Side::Bottom, Side::Top));
    }
    // Alone, or with only a boundary holding an end in the way, it keeps the facing side.
    let mut alone = rect_map(&[
        ("p", (640.0, 0.0, 200.0, 160.0)),
        ("c0", (0.0, 300.0, 240.0, 140.0)),
    ]);
    let r = route_connections(&alone, &[ends("c0", "p", "c0")])[&ConnectionId::from("c0")];
    assert_eq!((r.from_side, r.to_side), (Side::Left, Side::Right));
    alone.insert("b".into(), Rect::new(-20.0, 260.0, 1500.0, 240.0));
    let r = route_connections(&alone, &[ends("c0", "p", "c0")])[&ConnectionId::from("c0")];
    assert_eq!((r.from_side, r.to_side), (Side::Left, Side::Right));
}

#[test]
fn arrows_beside_a_straight_arrow_go_on_their_side_of_it() {
    let ids = ["a", "b", "c", "d", "e"];
    let mut rects = rect_map(&[("person", (80.0, 140.0, 200.0, 120.0))]);
    for (i, id) in ids.iter().enumerate() {
        rects.insert(
            (*id).into(),
            Rect::new(60.0 + i as f64 * 280.0, 380.0, 240.0, 140.0),
        );
    }
    let arrows: Vec<ConnectionEnds> = ids.iter().map(|id| ends(id, "person", id)).collect();
    let routes = route_connections(&rects, &arrows);
    let all: Vec<&Route> = ids.iter().map(|id| route(&routes, id)).collect();
    let straight = all[0];
    assert_eq!(straight.from.x, straight.to.x);
    for other in &all[1..] {
        assert_eq!(other.from_side, Side::Bottom);
        assert!(other.from.x > straight.from.x);
    }
    for (i, p) in all.iter().enumerate() {
        for q in &all[i + 1..] {
            assert!(!crosses(p, q));
        }
    }
}

#[test]
fn arrows_on_a_side_are_ordered_by_which_way_they_run() {
    let rects = rect_map(&[
        ("x", (1000.0, 400.0, 240.0, 140.0)),
        ("far", (0.0, 230.0, 240.0, 140.0)),
        ("near", (600.0, 260.0, 240.0, 140.0)),
    ]);
    let routes = route_connections(
        &rects,
        &[ends("far", "far", "x"), ends("near", "near", "x")],
    );
    let (far, near) = (route(&routes, "far"), route(&routes, "near"));
    assert_eq!((far.to_side, near.to_side), (Side::Left, Side::Left));
    assert!(!crosses(far, near));
}

#[test]
fn arrows_meeting_different_sides_trade_them_where_they_would_cross() {
    let rects = rect_map(&[
        ("x", (1000.0, 0.0, 240.0, 140.0)),
        ("near", (400.0, 420.0, 240.0, 140.0)),
        ("far", (260.0, 740.0, 240.0, 140.0)),
    ]);
    let routes = route_connections(
        &rects,
        &[ends("near", "near", "x"), ends("far", "far", "x")],
    );
    let (near, far) = (route(&routes, "near"), route(&routes, "far"));
    assert_eq!((near.to_side, far.to_side), (Side::Left, Side::Bottom));
    assert!(!crosses(near, far));
}

#[test]
fn an_arrow_starts_past_a_straight_one_on_its_side_rather_than_across_it() {
    let rects = rect_map(&[
        ("x", (1000.0, 1200.0, 240.0, 140.0)),
        ("below", (840.0, 1460.0, 240.0, 140.0)),
        ("far", (660.0, 2160.0, 240.0, 140.0)),
    ]);
    let routes = route_connections(
        &rects,
        &[ends("below", "x", "below"), ends("far", "x", "far")],
    );
    let (below, far) = (route(&routes, "below"), route(&routes, "far"));
    assert_eq!(below.from.x, below.to.x);
    assert_eq!(far.from_side, Side::Bottom);
    assert!(!crosses(below, far));
}
