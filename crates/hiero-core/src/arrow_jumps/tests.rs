use super::*;
use crate::arrow_path::build_arrow_geometry;
use crate::routing::Side;

fn arrow(from: (f64, f64), to: (f64, f64), routing: Routing, vertices: &[Point]) -> ArrowGeometry {
    let (from, to) = (Point::new(from.0, from.1), Point::new(to.0, to.1));
    let (from_side, to_side) = if (to.x - from.x).abs() >= (to.y - from.y).abs() {
        (Side::Right, Side::Left)
    } else {
        (Side::Bottom, Side::Top)
    };
    build_arrow_geometry(from, from_side, to, to_side, routing, vertices, None)
}

fn jumped(geometries: &[&ArrowGeometry], head: f64) -> Vec<Option<LinePieces>> {
    crossings(geometries, |_, _| true)
        .iter()
        .zip(geometries)
        .map(|(hits, g)| jumped_pieces(g, hits, head, false))
        .collect()
}

#[test]
fn a_horizontal_line_jumps_over_a_vertical_one_wherever_it_is_drawn() {
    let across = arrow((0.0, 100.0), (200.0, 100.0), Routing::Straight, &[]);
    let down = arrow((100.0, 0.0), (100.0, 200.0), Routing::Straight, &[]);
    for across_first in [true, false] {
        let order = if across_first {
            [&across, &down]
        } else {
            [&down, &across]
        };
        let lines = jumped(&order, 0.0);
        let (h, v) = if across_first {
            (&lines[0], &lines[1])
        } else {
            (&lines[1], &lines[0])
        };
        assert_eq!(
            h.as_ref().unwrap().path,
            "M0 100 L94 100 A6 6 0 0 1 106 100 L200 100"
        );
        assert!(v.is_none());
    }
}

#[test]
fn the_head_stays_straight_after_the_bridge() {
    let across = arrow((0.0, 100.0), (200.0, 100.0), Routing::Straight, &[]);
    let down = arrow((100.0, 0.0), (100.0, 200.0), Routing::Straight, &[]);
    let lines = jumped(&[&across, &down], 12.0);
    let pieces = lines[0].as_ref().unwrap();
    assert_eq!(pieces.path, "M0 100 L94 100 A6 6 0 0 1 106 100");
    assert_eq!(
        pieces.end_head,
        Some((Point::new(106.0, 100.0), Point::new(200.0, 100.0)))
    );
}

#[test]
fn crossings_near_the_ends_or_nearly_parallel_dont_jump() {
    let across = arrow((0.0, 100.0), (200.0, 100.0), Routing::Straight, &[]);
    let near_start = arrow((8.0, 0.0), (8.0, 200.0), Routing::Straight, &[]);
    let shallow = arrow((0.0, 95.0), (200.0, 105.0), Routing::Straight, &[]);
    assert!(
        jumped(&[&across, &near_start], 0.0)
            .iter()
            .all(Option::is_none)
    );
    assert!(
        jumped(&[&across, &shallow], 0.0)
            .iter()
            .all(Option::is_none)
    );
}

#[test]
fn lines_leaving_a_trunk_they_share_dont_jump_where_they_part() {
    // Both leave the left of a box, run left together, and turn down to boxes below: the
    // nearer one turns on the farther one's line, which goes on.
    let from = Point::new(300.0, 100.0);
    let far = build_arrow_geometry(
        from,
        Side::Left,
        Point::new(0.0, 300.0),
        Side::Top,
        Routing::Elbow,
        &[],
        None,
    );
    let near = build_arrow_geometry(
        from,
        Side::Left,
        Point::new(150.0, 300.0),
        Side::Top,
        Routing::Elbow,
        &[],
        None,
    );
    assert!(jumped(&[&far, &near], 0.0).iter().all(Option::is_none));
    // A line crossing that trunk still jumps.
    let down = arrow((220.0, 0.0), (220.0, 300.0), Routing::Straight, &[]);
    assert!(jumped(&[&far, &down], 0.0)[0].is_some());
}

#[test]
fn close_crossings_share_one_flat_topped_bridge() {
    let across = arrow((0.0, 100.0), (200.0, 100.0), Routing::Straight, &[]);
    let one = arrow((100.0, 0.0), (100.0, 200.0), Routing::Straight, &[]);
    let two = arrow((108.0, 0.0), (108.0, 200.0), Routing::Straight, &[]);
    let lines = jumped(&[&across, &one, &two], 0.0);
    assert_eq!(
        lines[0].as_ref().unwrap().path,
        "M0 100 L94 100 A6 6 0 0 1 100 94 L108 94 A6 6 0 0 1 114 100 L200 100"
    );
}

#[test]
fn elbowed_and_curved_lines_jump_too() {
    let left = arrow((50.0, 0.0), (50.0, 300.0), Routing::Straight, &[]);
    let elbow = arrow((0.0, 50.0), (200.0, 250.0), Routing::Elbow, &[]);
    let lines = jumped(&[&left, &elbow], 0.0);
    assert!(lines[1].as_ref().unwrap().path.contains("A6 6 0 0 1"));
    let down = arrow((100.0, 0.0), (100.0, 300.0), Routing::Straight, &[]);
    let curve = arrow((0.0, 100.0), (200.0, 140.0), Routing::Curved, &[]);
    let lines = jumped(&[&down, &curve], 0.0);
    let path = &lines[1].as_ref().unwrap().path;
    assert!(
        path.starts_with("M0 100 C") && path.contains(" A"),
        "{path}"
    );
}
