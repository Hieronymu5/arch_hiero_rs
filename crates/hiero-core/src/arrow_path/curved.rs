//! Curved (cubic spline) arrow geometry and Bezier splitting.

use crate::geometry::{Point, round2};
use crate::routing::Side;

use super::anchors::{AnchorContext, pinned_ends, ray_ends};
use super::polyline::{point_along_polyline, polyline_length};
use super::{
    ArrowGeometry, LinePieces, LineShape, Routing, bounds_of_points, num, plain_line, side_normal,
};

/// How many straight pieces each curve of a curved arrow is measured in, for hit-testing,
/// crossings, and bounds.
const CURVE_SAMPLES: usize = 18;

/// How long the cubic from `p0` through `c1` and `c2` to `p3` is, near enough.
fn cubic_length(p0: Point, c1: Point, c2: Point, p3: Point) -> f64 {
    let samples: Vec<Point> = (0..=CURVE_SAMPLES)
        .map(|s| cubic_at(p0, c1, c2, p3, s as f64 / CURVE_SAMPLES as f64))
        .collect();
    polyline_length(&samples)
}

/// Cubics from `start` with a straight piece `head` long split off the end to carry its head,
/// and off the start too with `both`.
pub(super) fn cubic_pieces(
    start: Point,
    spans: &[[Point; 3]],
    head: f64,
    both: bool,
) -> LinePieces {
    let mut spans = spans.to_vec();
    let mut start = start;
    let last = spans.len() - 1;
    let from = if last == 0 { start } else { spans[last - 1][2] };
    let [c1, c2, p3] = spans[last];
    let length = cubic_length(from, c1, c2, p3);
    let t = if length > 0.0 {
        (1.0 - head / length).clamp(0.5, 1.0)
    } else {
        1.0
    };
    let (first, _) = split_cubic(from, c1, c2, p3, t);
    spans[last] = first;
    let end_head = Some((first[2], p3));
    let mut start_head = None;
    if both {
        let [c1, c2, p3] = spans[0];
        let length = cubic_length(start, c1, c2, p3);
        let t = if length > 0.0 {
            (head / length).clamp(0.0, 0.5)
        } else {
            0.0
        };
        let (first, second) = split_cubic(start, c1, c2, p3, t);
        start_head = Some((first[2], start));
        start = first[2];
        spans[0] = second;
    }
    let mut d = format!("M{} {}", num(start.x), num(start.y));
    for [c1, c2, p3] in &spans {
        d.push_str(&format!(
            " C{} {} {} {} {} {}",
            num(c1.x),
            num(c1.y),
            num(c2.x),
            num(c2.y),
            num(p3.x),
            num(p3.y)
        ));
    }
    LinePieces {
        path: d,
        start_head,
        end_head,
    }
}

/// The control points of the smooth curve through every point of `pts` (at least three), as
/// Structurizr's curved routing draws it: one pair for each span `pts[i]` to `pts[i + 1]`.
fn natural_cubic_controls(pts: &[Point]) -> Vec<(Point, Point)> {
    let n = pts.len() - 1;
    let solve = |values: &[f64]| -> (Vec<f64>, Vec<f64>) {
        let mut a = vec![0.0; n];
        let mut b = vec![0.0; n];
        let mut c = vec![0.0; n];
        let mut r = vec![0.0; n];
        b[0] = 2.0;
        c[0] = 1.0;
        r[0] = values[0] + 2.0 * values[1];
        for i in 1..n - 1 {
            a[i] = 1.0;
            b[i] = 4.0;
            c[i] = 1.0;
            r[i] = 4.0 * values[i] + 2.0 * values[i + 1];
        }
        a[n - 1] = 2.0;
        b[n - 1] = 7.0;
        r[n - 1] = 8.0 * values[n - 1] + values[n];
        for i in 1..n {
            let m = a[i] / b[i - 1];
            b[i] -= m * c[i - 1];
            r[i] -= m * r[i - 1];
        }
        let mut p1 = vec![0.0; n];
        p1[n - 1] = r[n - 1] / b[n - 1];
        for i in (0..n - 1).rev() {
            p1[i] = (r[i] - c[i] * p1[i + 1]) / b[i];
        }
        let mut p2 = vec![0.0; n];
        for i in 0..n - 1 {
            p2[i] = 2.0 * values[i + 1] - p1[i + 1];
        }
        p2[n - 1] = f64::midpoint(values[n], p1[n - 1]);
        (p1, p2)
    };
    let xs: Vec<f64> = pts.iter().map(|p| p.x).collect();
    let ys: Vec<f64> = pts.iter().map(|p| p.y).collect();
    let (p1x, p2x) = solve(&xs);
    let (p1y, p2y) = solve(&ys);
    (0..n)
        .map(|i| {
            (
                Point::new(round2(p1x[i]), round2(p1y[i])),
                Point::new(round2(p2x[i]), round2(p2y[i])),
            )
        })
        .collect()
}

pub(super) fn curved_geometry(
    from: Point,
    from_side: Side,
    to: Point,
    to_side: Side,
    vertices: &[Point],
    ctx: Option<&AnchorContext>,
) -> ArrowGeometry {
    if vertices.is_empty() {
        if let Some(c) = ctx.filter(|c| c.is_pinned()) {
            let (start, end) = pinned_ends((from, from_side), (to, to_side), c, false);
            return default_curve(start.point, start.side, end.point, end.side);
        }
        return default_curve(from, from_side, to, to_side);
    }
    let (start, end) = ray_ends(from, from_side, to, to_side, vertices, ctx);
    let mut knots = vec![start.point];
    knots.extend_from_slice(vertices);
    knots.push(end.point);
    let controls = natural_cubic_controls(&knots);
    let mut path = format!("M{} {}", num(knots[0].x), num(knots[0].y));
    let mut polyline = vec![knots[0]];
    let mut segment_spans = Vec::new();
    let mut spans = Vec::new();
    for (i, (c1, c2)) in controls.iter().enumerate() {
        let (p0, p3) = (knots[i], knots[i + 1]);
        path.push_str(&format!(
            " C{} {} {} {} {} {}",
            num(c1.x),
            num(c1.y),
            num(c2.x),
            num(c2.y),
            num(p3.x),
            num(p3.y)
        ));
        for s in 1..=CURVE_SAMPLES {
            polyline.push(cubic_at(p0, *c1, *c2, p3, s as f64 / CURVE_SAMPLES as f64));
            segment_spans.push(i);
        }
        spans.push([*c1, *c2, p3]);
    }
    let first = controls[0].0;
    let start_toward = if first.distance(start.point) >= 0.5 {
        first
    } else {
        vertices[0]
    };
    ArrowGeometry {
        pinned: false,
        routing: Routing::Curved,
        from: start.point,
        to: end.point,
        from_side: start.side,
        to_side: end.side,
        path,
        shape: LineShape::Cubics {
            start: start.point,
            spans,
        },
        midpoint: point_along_polyline(&polyline, 0.5),
        start_toward,
        bounds: bounds_of_points(&polyline),
        polyline,
        segment_spans,
        vertices: vertices.to_vec(),
        elbow_bends: Vec::new(),
    }
}

/// A curved arrow with no corners: an S out of one side and into the other, or a straight line
/// when its ends are level.
fn default_curve(from: Point, from_side: Side, to: Point, to_side: Side) -> ArrowGeometry {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    if dx.abs() < 1.0 || dy.abs() < 1.0 {
        return plain_line(Routing::Curved, from, from_side, to, to_side);
    }
    let (n1, n2) = (side_normal(from_side), side_normal(to_side));
    let handle = (dx.hypot(dy) * 0.4).clamp(30.0, 140.0);
    let c1 = Point::new(
        round2(from.x + n1.x * handle),
        round2(from.y + n1.y * handle),
    );
    let c2 = Point::new(round2(to.x + n2.x * handle), round2(to.y + n2.y * handle));
    let path = format!(
        "M{} {} C{} {} {} {} {} {}",
        num(from.x),
        num(from.y),
        num(c1.x),
        num(c1.y),
        num(c2.x),
        num(c2.y),
        num(to.x),
        num(to.y)
    );
    let mut polyline = vec![from];
    polyline.extend(
        (1..=CURVE_SAMPLES).map(|s| cubic_at(from, c1, c2, to, s as f64 / CURVE_SAMPLES as f64)),
    );
    ArrowGeometry {
        pinned: false,
        routing: Routing::Curved,
        from,
        to,
        from_side,
        to_side,
        path,
        shape: LineShape::Cubics {
            start: from,
            spans: vec![[c1, c2, to]],
        },
        segment_spans: vec![0; CURVE_SAMPLES],
        midpoint: cubic_at(from, c1, c2, to, 0.5),
        start_toward: c1,
        bounds: bounds_of_points(&polyline),
        polyline,
        vertices: Vec::new(),
        elbow_bends: Vec::new(),
    }
}

fn cubic_at(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point::new(
        round2(a * p0.x + b * p1.x + c * p2.x + d * p3.x),
        round2(a * p0.y + b * p1.y + c * p2.y + d * p3.y),
    )
}

/// The cubic from `p0` through `c1` and `c2` to `p3` split at `t`: the controls and end of its
/// first part, and those of its second.
pub fn split_cubic(p0: Point, c1: Point, c2: Point, p3: Point, t: f64) -> ([Point; 3], [Point; 3]) {
    let lerp = |a: Point, b: Point| Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
    let (ab, bc, cd) = (lerp(p0, c1), lerp(c1, c2), lerp(c2, p3));
    let (abc, bcd) = (lerp(ab, bc), lerp(bc, cd));
    let mid = lerp(abc, bcd);
    ([ab, abc, mid], [bcd, cd, p3])
}
