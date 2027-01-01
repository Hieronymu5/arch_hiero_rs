//! Elbowed (orthogonal) arrow geometry and rounded corners.

use crate::geometry::{Point, Rect, round2};
use crate::routing::Side;

use super::anchors::{AnchorContext, Anchored, orthogonal_anchored_end, pinned_end, pinned_ends};
use super::polyline::{point_along_polyline, strictly_inside};
use super::{
    ArrowGeometry, End, LinePieces, LineShape, Routing, bounds_of_points, collinear, num,
    polyline_path, rounded, same_x, same_y,
};

/// The corner radius of an elbowed arrow.
pub const ELBOW_RADIUS: f64 = 6.0;

/// The shortest straight stretch an elbowed arrow runs out of or into an element.
pub const ELBOW_STUB: f64 = 20.0;

const fn is_horizontal(side: Side) -> bool {
    side.is_vertical()
}

/// The SVG path of straight pieces between `points`, with their corners rounded by up to
/// `radius`, though never by more than half of either piece.
pub fn rounded_orthogonal_path(points: &[Point], radius: f64) -> String {
    match points {
        [] => String::new(),
        [only] => format!("M{} {}", num(only.x), num(only.y)),
        _ if points.len() == 2 || radius <= 0.0 => polyline_path(points),
        _ => {
            let mut parts = vec![format!("M{} {}", num(points[0].x), num(points[0].y))];
            for i in 1..points.len() - 1 {
                match rounded_corner(points[i - 1], points[i], points[i + 1], radius) {
                    Some((a, b)) => {
                        let c = points[i];
                        parts.push(format!(
                            "L{} {} Q{} {} {} {}",
                            num(a.x),
                            num(a.y),
                            num(c.x),
                            num(c.y),
                            num(b.x),
                            num(b.y)
                        ));
                    }
                    None => parts.push(format!("L{} {}", num(points[i].x), num(points[i].y))),
                }
            }
            let last = points[points.len() - 1];
            parts.push(format!("L{} {}", num(last.x), num(last.y)));
            parts.join(" ")
        }
    }
}

/// Where the rounding of the corner at `curr` starts and ends, coming from `prev` and going to
/// `next`; none when it's too small to round.
pub fn rounded_corner(
    prev: Point,
    curr: Point,
    next: Point,
    radius: f64,
) -> Option<(Point, Point)> {
    let (v1x, v1y) = (curr.x - prev.x, curr.y - prev.y);
    let (v2x, v2y) = (next.x - curr.x, next.y - curr.y);
    let (l1, l2) = (v1x.hypot(v1y), v2x.hypot(v2y));
    let r = radius.min(l1 / 2.0).min(l2 / 2.0);
    (r >= 0.5).then(|| {
        (
            Point::new(curr.x - v1x / l1 * r, curr.y - v1y / l1 * r),
            Point::new(curr.x + v2x / l2 * r, curr.y + v2y / l2 * r),
        )
    })
}

/// Straight pieces between `points` (three or more), their corners rounded by up to `radius`,
/// with the first and last pieces split off to carry heads: the last always, and the first
/// with `both`.
pub(super) fn corner_pieces(points: &[Point], radius: f64, both: bool) -> LinePieces {
    let n = points.len();
    let corners: Vec<Option<(Point, Point)>> = (1..n - 1)
        .map(|i| {
            (radius > 0.0)
                .then(|| rounded_corner(points[i - 1], points[i], points[i + 1], radius))
                .flatten()
        })
        .collect();
    let first_in = corners[0].map_or(points[1], |c| c.0);
    let last_out = corners[n - 3].map_or(points[n - 2], |c| c.1);
    let start = if both { first_in } else { points[0] };
    let mut d = format!("M{} {}", num(start.x), num(start.y));
    for (i, corner) in corners.iter().enumerate() {
        let c = points[i + 1];
        match corner {
            Some((a, b)) => {
                if !(i == 0 && both) {
                    d.push_str(&format!(" L{} {}", num(a.x), num(a.y)));
                }
                d.push_str(&format!(
                    " Q{} {} {} {}",
                    num(c.x),
                    num(c.y),
                    num(b.x),
                    num(b.y)
                ));
            }
            None => d.push_str(&format!(" L{} {}", num(c.x), num(c.y))),
        }
    }
    LinePieces {
        path: d,
        start_head: both.then_some((first_in, points[0])),
        end_head: Some((last_out, points[n - 1])),
    }
}

/// `points` without pieces of no length, nor corners in a straight run, unless they part one
/// span of corners from the next, so a click there still knows which side of a corner it's on.
fn simplify_orthogonal_with_spans(points: &[Point], spans: &[usize]) -> (Vec<Point>, Vec<usize>) {
    let mut pts: Vec<Point> = Vec::new();
    let mut segs: Vec<usize> = Vec::new();
    for (i, p) in points.iter().enumerate() {
        let pt = rounded(*p);
        match pts.last() {
            None => pts.push(pt),
            Some(prev) if pt.distance(*prev) >= 0.5 => {
                pts.push(pt);
                segs.push(spans.get(i.wrapping_sub(1)).copied().unwrap_or(0));
            }
            Some(_) => {}
        }
    }
    if pts.len() <= 2 {
        return (pts, segs);
    }
    let mut out = vec![pts[0]];
    let mut out_spans = Vec::new();
    for i in 1..pts.len() - 1 {
        let a = out[out.len() - 1];
        if !collinear(a, pts[i], pts[i + 1]) || segs[i - 1] != segs[i] {
            out.push(pts[i]);
            out_spans.push(segs[i - 1]);
        }
    }
    out.push(pts[pts.len() - 1]);
    out_spans.push(segs.last().copied().unwrap_or(0));
    (out, out_spans)
}

/// `points` without repeated ones, corners in a straight run, or stretches that turn straight
/// back on themselves, so neither the rounded path nor its jumps have a hairpin in them.
pub(crate) fn strip_collinear(points: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    for &point in points {
        if out.last().is_some_and(|last| point.distance(*last) < 0.5) {
            continue;
        }
        while let [.., a, b] = out[..]
            && collinear(a, b, point)
        {
            out.pop();
        }
        if out.last().is_none_or(|last| point.distance(*last) >= 0.5) {
            out.push(point);
        }
    }
    // A line always has two ends.
    if let (1, Some(last)) = (out.len(), points.last().filter(|_| points.len() > 1)) {
        out.push(*last);
    }
    out
}

/// Whether `other` is behind an end at `anchor` on `side`: on its element's side of it.
fn behind_side(side: Side, anchor: Point, other: Point) -> bool {
    match side {
        Side::Left => other.x > anchor.x + 0.5,
        Side::Right => other.x < anchor.x - 0.5,
        Side::Top => other.y > anchor.y + 0.5,
        Side::Bottom => other.y < anchor.y - 0.5,
    }
}

/// The corners between an arrow's end at `at`, on `side` of `rect`, and a corner set by hand
/// at `vertex` behind it, from the end: out of the element first, then to the corner, round
/// the element by its nearer edge when the corner is straight behind the end.
fn detour(side: Side, at: Point, vertex: Point, rect: Option<Rect>) -> [Option<Point>; 3] {
    let out = match side {
        Side::Right | Side::Bottom => ELBOW_STUB,
        Side::Left | Side::Top => -ELBOW_STUB,
    };
    if is_horizontal(side) {
        let x = at.x + out;
        let stub = Point::new(x, at.y);
        match rect.filter(|_| same_y(at, vertex)) {
            Some(r) => {
                let clear = if at.y <= r.center().y {
                    r.y - ELBOW_STUB
                } else {
                    r.bottom() + ELBOW_STUB
                };
                let over = [Point::new(x, clear), Point::new(vertex.x, clear)];
                [Some(stub), Some(over[0]), Some(over[1])]
            }
            None => [Some(stub), Some(Point::new(x, vertex.y)), None],
        }
    } else {
        let y = at.y + out;
        let stub = Point::new(at.x, y);
        match rect.filter(|_| same_x(at, vertex)) {
            Some(r) => {
                let clear = if at.x <= r.center().x {
                    r.x - ELBOW_STUB
                } else {
                    r.right() + ELBOW_STUB
                };
                let over = [Point::new(clear, y), Point::new(clear, vertex.y)];
                [Some(stub), Some(over[0]), Some(over[1])]
            }
            None => [Some(stub), Some(Point::new(vertex.x, y)), None],
        }
    }
}

fn elbow_from_corners(
    from: Point,
    from_side: Side,
    to: Point,
    to_side: Side,
    polyline: Vec<Point>,
    segment_spans: Vec<usize>,
    vertices: &[Point],
) -> ArrowGeometry {
    let corners = strip_collinear(&polyline);
    ArrowGeometry {
        pinned: false,
        routing: Routing::Elbow,
        from,
        to,
        from_side,
        to_side,
        path: rounded_orthogonal_path(&corners, ELBOW_RADIUS),
        midpoint: point_along_polyline(&corners, 0.5),
        start_toward: corners.get(1).copied().unwrap_or(to),
        bounds: bounds_of_points(&corners),
        elbow_bends: corners[1..corners.len().saturating_sub(1).max(1)].to_vec(),
        shape: LineShape::Corners {
            points: corners,
            radius: ELBOW_RADIUS,
        },
        polyline,
        segment_spans,
        vertices: vertices.to_vec(),
    }
}

/// An elbowed arrow through the corners set by hand, but for those inside either element, such
/// as after it was moved onto one: the line would dive into it and turn its head round.
pub(super) fn elbow_geometry(
    from: Point,
    from_side: Side,
    to: Point,
    to_side: Side,
    vertices: &[Point],
    ctx: Option<&AnchorContext>,
) -> ArrowGeometry {
    let clear: Vec<Point> = vertices
        .iter()
        .copied()
        .filter(|v| {
            ctx.is_none_or(|c| !strictly_inside(c.source, *v) && !strictly_inside(c.target, *v))
        })
        .collect();
    let mut geometry = elbow_through((from, from_side), (to, to_side), &clear, ctx);
    if clear.is_empty() {
        // They're still the arrow's, for when the element moves away again.
        geometry.vertices = vertices.to_vec();
    }
    geometry
}

fn elbow_through(
    (from, from_side): (Point, Side),
    (to, to_side): (Point, Side),
    vertices: &[Point],
    ctx: Option<&AnchorContext>,
) -> ArrowGeometry {
    if vertices.is_empty() {
        if let Some(c) = ctx.filter(|c| c.is_pinned()) {
            let (start, end) = pinned_ends((from, from_side), (to, to_side), c, false);
            return auto_elbow_geometry(start.point, start.side, end.point, end.side, ctx);
        }
        return auto_elbow_geometry(from, from_side, to, to_side, ctx);
    }
    let (mut start, mut end) = match ctx {
        Some(c) => (
            match c.source_anchor {
                Some(a) => pinned_end(c.source, a, c, End::From),
                None => {
                    orthogonal_anchored_end(c.source, vertices[0], (from, from_side), c, End::From)
                }
            },
            match c.target_anchor {
                Some(a) => pinned_end(c.target, a, c, End::To),
                None => orthogonal_anchored_end(
                    c.target,
                    vertices[vertices.len() - 1],
                    (to, to_side),
                    c,
                    End::To,
                ),
            },
        ),
        None => (
            Anchored {
                point: from,
                side: from_side,
            },
            Anchored {
                point: to,
                side: to_side,
            },
        ),
    };
    // With one corner above or below both elements, leaving them across, leave by their tops
    // or bottoms instead, so the line runs across through the corner rather than doubling back.
    if let (&[v], Some(c)) = (vertices, ctx.filter(|c| !c.is_pinned())) {
        let (s, t) = (c.source, c.target);
        let above = v.y < s.y.min(t.y);
        let below = v.y > s.bottom().max(t.bottom());
        let left = v.x < s.x.min(t.x);
        let right = v.x > s.right().max(t.right());
        if is_horizontal(start.side) && is_horizontal(end.side) && (above || below) {
            let side = if above { Side::Top } else { Side::Bottom };
            let edge = |r: Rect| if above { r.y } else { r.bottom() };
            start = Anchored {
                side,
                point: c.resolve(End::From, side, Point::new(round2(s.center().x), edge(s))),
            };
            end = Anchored {
                side,
                point: c.resolve(End::To, side, Point::new(round2(t.center().x), edge(t))),
            };
        } else if !is_horizontal(start.side) && !is_horizontal(end.side) && (left || right) {
            let side = if left { Side::Left } else { Side::Right };
            let edge = |r: Rect| if left { r.x } else { r.right() };
            start = Anchored {
                side,
                point: c.resolve(End::From, side, Point::new(edge(s), round2(s.center().y))),
            };
            end = Anchored {
                side,
                point: c.resolve(End::To, side, Point::new(edge(t), round2(t.center().y))),
            };
        }
    }

    let mut anchors = vec![start.point];
    anchors.extend_from_slice(vertices);
    anchors.push(end.point);
    let mut raw = vec![anchors[0]];
    let mut raw_spans: Vec<usize> = Vec::new();
    // Whether the last piece ran across, so each corner set by hand turns at a right angle.
    let mut last_across: Option<bool> = None;
    let pieces = anchors.len() - 1;
    for i in 0..pieces {
        let (a, b) = (anchors[i], anchors[i + 1]);
        let points: Vec<Point> = if i == 0 && behind_side(start.side, a, b) {
            let corners = detour(start.side, a, b, ctx.map(|c| c.source));
            corners.into_iter().flatten().chain([b]).collect()
        } else if i == pieces - 1 && behind_side(end.side, b, a) {
            let corners = detour(end.side, b, a, ctx.map(|c| c.target));
            corners.into_iter().rev().flatten().chain([b]).collect()
        } else if same_x(a, b) || same_y(a, b) {
            vec![b]
        } else {
            let across_first = if i == 0 {
                is_horizontal(start.side)
            } else if i == pieces - 1 {
                // To enter a side across, end across, so go up or down first.
                !is_horizontal(end.side)
            } else {
                last_across == Some(false)
            };
            let corner = if across_first {
                Point::new(b.x, a.y)
            } else {
                Point::new(a.x, b.y)
            };
            vec![corner, b]
        };
        for pt in points {
            let prev = raw[raw.len() - 1];
            if pt.distance(prev) >= 0.5 {
                last_across = Some((pt.x - prev.x).abs() >= (pt.y - prev.y).abs());
                raw.push(pt);
                raw_spans.push(i);
            }
        }
    }
    let (polyline, segment_spans) = simplify_orthogonal_with_spans(&raw, &raw_spans);
    elbow_from_corners(
        start.point,
        start.side,
        end.point,
        end.side,
        polyline,
        segment_spans,
        vertices,
    )
}

/// An elbowed arrow with no corners set by hand, bending where it needs to.
fn auto_elbow_geometry(
    from: Point,
    from_side: Side,
    to: Point,
    to_side: Side,
    ctx: Option<&AnchorContext>,
) -> ArrowGeometry {
    let (h1, h2) = (is_horizontal(from_side), is_horizontal(to_side));
    let aligned_h = h1 && h2 && from_side != to_side && same_y(from, to);
    let aligned_v = !h1 && !h2 && from_side != to_side && same_x(from, to);
    let raw: Vec<Point> = if aligned_h || aligned_v {
        vec![from, to]
    } else if h1 && h2 {
        let mid_x = round2(f64::midpoint(from.x, to.x));
        if from_side == to_side {
            let edge = if from_side == Side::Right {
                from.x.max(to.x) + ELBOW_STUB
            } else {
                from.x.min(to.x) - ELBOW_STUB
            };
            vec![from, Point::new(edge, from.y), Point::new(edge, to.y), to]
        } else if (from_side == Side::Right && to.x >= from.x)
            || (from_side == Side::Left && to.x <= from.x)
        {
            vec![from, Point::new(mid_x, from.y), Point::new(mid_x, to.y), to]
        } else {
            let mid_y = match ctx {
                Some(c) => round2(f64::midpoint(c.source.center().y, c.target.center().y)),
                None => round2(f64::midpoint(from.y, to.y)),
            };
            let d1 = if from_side == Side::Right { 1.0 } else { -1.0 };
            let d2 = if to_side == Side::Right { 1.0 } else { -1.0 };
            vec![
                from,
                Point::new(from.x + d1 * ELBOW_STUB, from.y),
                Point::new(from.x + d1 * ELBOW_STUB, mid_y),
                Point::new(to.x + d2 * ELBOW_STUB, mid_y),
                Point::new(to.x + d2 * ELBOW_STUB, to.y),
                to,
            ]
        }
    } else if !h1 && !h2 {
        let mid_y = round2(f64::midpoint(from.y, to.y));
        if from_side == to_side {
            let edge = if from_side == Side::Bottom {
                from.y.max(to.y) + ELBOW_STUB
            } else {
                from.y.min(to.y) - ELBOW_STUB
            };
            vec![from, Point::new(from.x, edge), Point::new(to.x, edge), to]
        } else if (from_side == Side::Bottom && to.y >= from.y)
            || (from_side == Side::Top && to.y <= from.y)
        {
            vec![from, Point::new(from.x, mid_y), Point::new(to.x, mid_y), to]
        } else {
            let mid_x = match ctx {
                Some(c) => round2(f64::midpoint(c.source.center().x, c.target.center().x)),
                None => round2(f64::midpoint(from.x, to.x)),
            };
            let d1 = if from_side == Side::Bottom { 1.0 } else { -1.0 };
            let d2 = if to_side == Side::Bottom { 1.0 } else { -1.0 };
            vec![
                from,
                Point::new(from.x, from.y + d1 * ELBOW_STUB),
                Point::new(mid_x, from.y + d1 * ELBOW_STUB),
                Point::new(mid_x, to.y + d2 * ELBOW_STUB),
                Point::new(to.x, to.y + d2 * ELBOW_STUB),
                to,
            ]
        }
    } else {
        // One side across and one up and down: an L when the corner is ahead of both ends,
        // else out a little first.
        let corner = if h1 {
            Point::new(to.x, from.y)
        } else {
            Point::new(from.x, to.y)
        };
        let clean = if h1 {
            (if from_side == Side::Right {
                corner.x >= from.x
            } else {
                corner.x <= from.x
            }) && (if to_side == Side::Top {
                corner.y <= to.y
            } else {
                corner.y >= to.y
            })
        } else {
            (if from_side == Side::Bottom {
                corner.y >= from.y
            } else {
                corner.y <= from.y
            }) && (if to_side == Side::Left {
                corner.x <= to.x
            } else {
                corner.x >= to.x
            })
        };
        if clean {
            vec![from, corner, to]
        } else if h1 {
            let stub_x = from.x
                + if from_side == Side::Right {
                    ELBOW_STUB
                } else {
                    -ELBOW_STUB
                };
            let stub_y = to.y
                + if to_side == Side::Bottom {
                    ELBOW_STUB
                } else {
                    -ELBOW_STUB
                };
            vec![
                from,
                Point::new(stub_x, from.y),
                Point::new(stub_x, stub_y),
                Point::new(to.x, stub_y),
                to,
            ]
        } else {
            let stub_y = from.y
                + if from_side == Side::Bottom {
                    ELBOW_STUB
                } else {
                    -ELBOW_STUB
                };
            let stub_x = to.x
                + if to_side == Side::Right {
                    ELBOW_STUB
                } else {
                    -ELBOW_STUB
                };
            vec![
                from,
                Point::new(from.x, stub_y),
                Point::new(stub_x, stub_y),
                Point::new(stub_x, to.y),
                to,
            ]
        }
    };
    let corners = strip_collinear(&raw);
    let spans = vec![0; corners.len().saturating_sub(1)];
    elbow_from_corners(from, from_side, to, to_side, corners, spans, &[])
}
