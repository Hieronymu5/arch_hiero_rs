//! Bridge jumps where arrow lines cross: at each crossing of two arrows, one of them hops over
//! the other on a small semicircle. A horizontal leg jumps over a vertical one, so grids of
//! elbowed arrows all arch the same way; otherwise the arrow drawn later jumps.

use crate::arrow_path::{ArrowGeometry, LinePieces, LineShape, Routing, split_cubic};
use crate::geometry::{Point, Rect, fmt_num, round2};

/// The radius of each bridge's semicircle, in pixels.
pub const JUMP_RADIUS: f64 = 6.0;

/// How near an arrow's own ends a jump may come, in pixels.
const MIN_SELF_END_MARGIN: f64 = 14.0;
/// How near the crossed arrow's ends a crossing may be and still count, in pixels.
const MIN_OTHER_END_MARGIN: f64 = 4.0;
/// The least sine of the angle between crossing pieces (about 14.5°), so nearly parallel lines
/// don't jump.
const MIN_CROSSING_SIN: f64 = 0.25;
/// How near a corner two lines may meet and be taken as touching there, not crossing, in
/// pixels: such as where one leaves a trunk it shares with another.
const CORNER_TOUCH: f64 = 1.0;
/// How near two crossings on one piece are taken as the same one, in pixels.
const DEDUPE_DISTANCE: f64 = 1.5;
/// How many straight pieces each curve is taken as, to find where it crosses.
const CURVE_SAMPLES: usize = 18;

/// Where an arrow jumps: a piece of its line, as [`crossings`] splits it, and how far along it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    pub segment: usize,
    pub along: f64,
}

#[derive(Debug, Clone, Copy)]
enum Origin {
    /// The piece between the corners `i` and `i + 1`.
    Corner,
    /// Part of a curve, from `t0` to `t1` along it.
    Span { span: usize, t0: f64, t1: f64 },
}

#[derive(Debug, Clone, Copy)]
struct Segment {
    a: Point,
    dx: f64,
    dy: f64,
    len: f64,
    start: f64,
    origin: Origin,
}

struct Prepared {
    segments: Vec<Segment>,
    total: f64,
    bounds: Rect,
    /// An arrow with corners: its corners, leaving out any on a straight run.
    corners: Vec<Point>,
}

fn prepare(geometry: &ArrowGeometry) -> Prepared {
    let mut pieces: Vec<(Point, Point, Origin)> = Vec::new();
    let mut corners = Vec::new();
    match &geometry.shape {
        LineShape::Corners { points, .. } => {
            corners = if geometry.routing == Routing::Elbow {
                strip_collinear(points)
            } else {
                points.clone()
            };
            for pair in corners.windows(2) {
                pieces.push((pair[0], pair[1], Origin::Corner));
            }
        }
        LineShape::Cubics { start, spans } => {
            let mut from = *start;
            for (span, &[c1, c2, p3]) in spans.iter().enumerate() {
                let mut previous = from;
                for s in 1..=CURVE_SAMPLES {
                    let t1 = s as f64 / CURVE_SAMPLES as f64;
                    let t0 = (s - 1) as f64 / CURVE_SAMPLES as f64;
                    let point = cubic_point(from, c1, c2, p3, t1);
                    pieces.push((previous, point, Origin::Span { span, t0, t1 }));
                    previous = point;
                }
                from = p3;
            }
        }
    }
    let mut total = 0.0;
    let segments = pieces
        .into_iter()
        .map(|(a, b, origin)| {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len = dx.hypot(dy);
            let segment = Segment {
                a,
                dx,
                dy,
                len,
                start: total,
                origin,
            };
            total += len;
            segment
        })
        .collect();
    Prepared {
        segments,
        total,
        bounds: geometry.bounds,
        corners,
    }
}

/// Where each of `geometries`, in drawing order, jumps over the others, leaving out the pairs
/// `i < j` for which `bridged(i, j)` is false, such as arrows of one kind branching from one
/// element.
pub fn crossings(
    geometries: &[&ArrowGeometry],
    bridged: impl Fn(usize, usize) -> bool,
) -> Vec<Vec<Crossing>> {
    let mut hits = vec![Vec::new(); geometries.len()];
    if geometries.len() < 2 {
        return hits;
    }
    let prepared: Vec<Prepared> = geometries.iter().map(|g| prepare(g)).collect();
    for i in 0..prepared.len() {
        let a = &prepared[i];
        for (j, b) in prepared.iter().enumerate().skip(i + 1) {
            if !bounds_overlap(a.bounds, b.bounds) || !bridged(i, j) {
                continue;
            }
            for (sa, seg_a) in a.segments.iter().enumerate() {
                for (sb, seg_b) in b.segments.iter().enumerate() {
                    let Some((t, u)) = intersect(seg_a, seg_b) else {
                        continue;
                    };
                    // Where one turns on the other, as when it leaves a trunk they share, they
                    // touch without crossing.
                    if at_corner(seg_a, t) || at_corner(seg_b, u) {
                        continue;
                    }
                    let at_a = seg_a.start + t * seg_a.len;
                    let at_b = seg_b.start + u * seg_b.len;
                    let clear = |own: f64, own_total: f64, other: f64, other_total: f64| {
                        own >= MIN_SELF_END_MARGIN
                            && own_total - own >= MIN_SELF_END_MARGIN
                            && other >= MIN_OTHER_END_MARGIN
                            && other_total - other >= MIN_OTHER_END_MARGIN
                    };
                    if jumps_over(i, seg_a, j, seg_b) {
                        if clear(at_a, a.total, at_b, b.total) {
                            hits[i].push(Crossing {
                                segment: sa,
                                along: t * seg_a.len,
                            });
                        }
                    } else if clear(at_b, b.total, at_a, a.total) {
                        hits[j].push(Crossing {
                            segment: sb,
                            along: u * seg_b.len,
                        });
                    }
                }
            }
        }
    }
    hits
}

/// Whether `t` along `seg` is at one of its corners: an end of a piece between corners.
fn at_corner(seg: &Segment, t: f64) -> bool {
    matches!(seg.origin, Origin::Corner)
        && (t * seg.len < CORNER_TOUCH || (1.0 - t) * seg.len < CORNER_TOUCH)
}

fn bounds_overlap(a: Rect, b: Rect) -> bool {
    a.x <= b.x + b.width + 1.0
        && a.x + a.width + 1.0 >= b.x
        && a.y <= b.y + b.height + 1.0
        && a.y + a.height + 1.0 >= b.y
}

fn intersect(s1: &Segment, s2: &Segment) -> Option<(f64, f64)> {
    if s1.len < 1e-3 || s2.len < 1e-3 {
        return None;
    }
    let denom = s1.dx * s2.dy - s1.dy * s2.dx;
    if denom.abs() / (s1.len * s2.len) < MIN_CROSSING_SIN {
        return None;
    }
    let (rx, ry) = (s2.a.x - s1.a.x, s2.a.y - s1.a.y);
    let t = (rx * s2.dy - ry * s2.dx) / denom;
    let u = (rx * s1.dy - ry * s1.dx) / denom;
    let within = |v: f64| (-1e-6..=1.0 + 1e-6).contains(&v);
    (within(t) && within(u)).then(|| (t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)))
}

/// Whether arrow `i` jumps over arrow `j` where these pieces of them cross: a horizontal piece
/// over a vertical one, else the later arrow over the earlier.
fn jumps_over(i: usize, seg_i: &Segment, j: usize, seg_j: &Segment) -> bool {
    let horizontal = |s: &Segment| s.dx.abs() > s.dy.abs() * 1.15;
    let vertical = |s: &Segment| s.dy.abs() > s.dx.abs() * 1.15;
    if horizontal(seg_i) && vertical(seg_j) {
        return true;
    }
    if vertical(seg_i) && horizontal(seg_j) {
        return false;
    }
    i > j
}

// Drawing the line with its jumps

#[derive(Debug, Clone, Copy)]
enum Piece {
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Arc { r: f64, sweep: bool, to: Point },
}

impl Piece {
    const fn end(self) -> Point {
        match self {
            Self::Line(to) | Self::Quad(_, to) | Self::Cubic(_, _, to) | Self::Arc { to, .. } => to,
        }
    }
}

/// The unit normal a bridge rises along, up the screen (or left, for an upright line), and the
/// SVG sweep that bends it that way.
fn normal_and_sweep(ux: f64, uy: f64) -> (f64, f64, bool) {
    let (mut nx, mut ny) = (uy, -ux);
    if ny > 1e-6 || (ny.abs() <= 1e-6 && nx > 0.0) {
        nx = -nx;
        ny = -ny;
    }
    (nx, ny, ux * ny - uy * nx < 0.0)
}

/// Sorted crossing places merged into bridges: each the first and last centre it spans, close
/// crossings sharing one flat-topped bridge.
fn clusters(mut places: Vec<f64>, radius: f64) -> Vec<(f64, f64)> {
    places.sort_by(f64::total_cmp);
    places.dedup_by(|b, a| *b - *a <= DEDUPE_DISTANCE);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for place in places {
        match out.last_mut() {
            Some(last) if place - last.1 < radius * 2.0 + 2.0 => last.1 = place,
            _ => out.push((place, place)),
        }
    }
    out
}

/// A bridge from `enter` to `exit`, rising along `(nx, ny)` by `radius`: one semicircle, or
/// two quarter turns joined by a flat top when `top` holds the top's two ends.
fn push_bridge(
    pieces: &mut Vec<Piece>,
    radius: f64,
    sweep: bool,
    top: Option<(Point, Point)>,
    exit: Point,
) {
    match top {
        None => pieces.push(Piece::Arc {
            r: radius,
            sweep,
            to: exit,
        }),
        Some((a, b)) => {
            pieces.push(Piece::Arc {
                r: radius,
                sweep,
                to: a,
            });
            pieces.push(Piece::Line(b));
            pieces.push(Piece::Arc {
                r: radius,
                sweep,
                to: exit,
            });
        }
    }
}

fn corner_line(
    prepared: &Prepared,
    by_segment: &[Vec<f64>],
    corner_radius: f64,
    radius: f64,
) -> (Point, Vec<Piece>, bool) {
    let points = &prepared.corners;
    let segs = &prepared.segments;
    let n = points.len();
    let mut rounding = vec![0.0; n];
    if corner_radius > 0.0 && n > 2 {
        for i in 1..n - 1 {
            let r = corner_radius
                .min(segs[i - 1].len / 2.0)
                .min(segs[i].len / 2.0);
            rounding[i] = if r >= 0.5 { r } else { 0.0 };
        }
    }
    let mut pieces = Vec::new();
    let mut jumped = false;
    for (s, seg) in segs.iter().enumerate() {
        let start_off = if s > 0 { rounding[s] } else { 0.0 };
        let end_off = seg.len
            - if s + 1 < segs.len() {
                rounding[s + 1]
            } else {
                0.0
            };
        if seg.len >= 1e-3 && !by_segment[s].is_empty() {
            let low = start_off + radius + 1.0;
            let high = end_off - radius - 1.0;
            let places = by_segment[s]
                .iter()
                .copied()
                .filter(|d| (low..=high).contains(d))
                .collect();
            let (ux, uy) = (seg.dx / seg.len, seg.dy / seg.len);
            let (nx, ny, sweep) = normal_and_sweep(ux, uy);
            let at = |d: f64, rise: f64| {
                Point::new(seg.a.x + ux * d + nx * rise, seg.a.y + uy * d + ny * rise)
            };
            for (first, last) in clusters(places, radius) {
                pieces.push(Piece::Line(at(first - radius, 0.0)));
                let top = (last - first >= 0.5).then(|| (at(first, radius), at(last, radius)));
                push_bridge(&mut pieces, radius, sweep, top, at(last + radius, 0.0));
                jumped = true;
            }
        }
        if s + 1 < segs.len() && rounding[s + 1] > 0.0 {
            let r = rounding[s + 1];
            let corner = points[s + 1];
            let next = &segs[s + 1];
            pieces.push(Piece::Line(Point::new(
                corner.x - seg.dx / seg.len * r,
                corner.y - seg.dy / seg.len * r,
            )));
            pieces.push(Piece::Quad(
                corner,
                Point::new(
                    corner.x + next.dx / next.len * r,
                    corner.y + next.dy / next.len * r,
                ),
            ));
        } else {
            pieces.push(Piece::Line(points[s + 1]));
        }
    }
    (points[0], pieces, jumped)
}

fn curved_line(
    start: Point,
    spans: &[[Point; 3]],
    by_span: &[Vec<f64>],
    radius: f64,
) -> (Point, Vec<Piece>, bool) {
    let mut pieces = Vec::new();
    let mut jumped = false;
    let mut from = start;
    for (i, &[c1, c2, p3]) in spans.iter().enumerate() {
        let mut places = by_span[i].clone();
        places.sort_by(f64::total_cmp);
        // Each crossing as a stretch of the curve as long as the bridge, by its speed there.
        let mut stretches: Vec<(f64, f64)> = Vec::new();
        for u in places {
            let (dx, dy) = cubic_derivative(from, c1, c2, p3, u);
            let speed = dx.hypot(dy);
            if speed < 1e-3 {
                continue;
            }
            let du = radius / speed;
            let (start, end) = (u - du, u + du);
            if start <= 0.01 || end >= 0.99 {
                continue;
            }
            match stretches.last_mut() {
                Some(last) if start <= last.1 + 0.005 => last.1 = last.1.max(end),
                _ => stretches.push((start, end)),
            }
        }
        let mut cursor = 0.0;
        for (t0, t1) in stretches {
            let [a, b, enter] = subcurve(from, c1, c2, p3, cursor, t0);
            pieces.push(Piece::Cubic(a, b, enter));
            let exit = cubic_point(from, c1, c2, p3, t1);
            let (dx, dy) = (exit.x - enter.x, exit.y - enter.y);
            let chord = dx.hypot(dy);
            if chord >= 1.0 {
                let (ux, uy) = (dx / chord, dy / chord);
                let (nx, ny, sweep) = normal_and_sweep(ux, uy);
                if chord <= radius * 2.0 + 2.0 {
                    pieces.push(Piece::Arc {
                        r: round2(radius.max(chord / 2.0)),
                        sweep,
                        to: exit,
                    });
                } else {
                    let top = (
                        Point::new(
                            enter.x + ux * radius + nx * radius,
                            enter.y + uy * radius + ny * radius,
                        ),
                        Point::new(
                            exit.x - ux * radius + nx * radius,
                            exit.y - uy * radius + ny * radius,
                        ),
                    );
                    push_bridge(&mut pieces, radius, sweep, Some(top), exit);
                }
                jumped = true;
            } else {
                pieces.push(Piece::Line(exit));
            }
            cursor = t1;
        }
        let [a, b, end] = subcurve(from, c1, c2, p3, cursor, 1.0);
        pieces.push(Piece::Cubic(a, b, end));
        from = p3;
    }
    (start, pieces, jumped)
}

/// `geometry`'s line split for drawing as [`ArrowGeometry::pieces`] splits it, with bridges
/// where it jumps at `crossings` (from [`crossings`]); none when it doesn't jump. The heads'
/// pieces stay straight and clear of the bridges.
pub fn jumped_pieces(
    geometry: &ArrowGeometry,
    crossings: &[Crossing],
    head: f64,
    both: bool,
) -> Option<LinePieces> {
    if crossings.is_empty() {
        return None;
    }
    let radius = JUMP_RADIUS;
    let prepared = prepare(geometry);
    // A jump keeps clear of the heads, which are straight.
    let end_margin = MIN_SELF_END_MARGIN.max(head + radius + 1.0);
    let start_margin = if both {
        end_margin
    } else {
        MIN_SELF_END_MARGIN
    };
    let kept = crossings.iter().filter(|c| {
        prepared.segments.get(c.segment).is_some_and(|s| {
            let at = s.start + c.along;
            at >= start_margin && prepared.total - at >= end_margin
        })
    });
    let (start, mut pieces, jumped) = match &geometry.shape {
        LineShape::Corners { radius: corner, .. } => {
            let mut by_segment = vec![Vec::new(); prepared.segments.len()];
            for c in kept {
                by_segment[c.segment].push(c.along);
            }
            corner_line(&prepared, &by_segment, *corner, radius)
        }
        LineShape::Cubics { start, spans } => {
            let mut by_span = vec![Vec::new(); spans.len()];
            for c in kept {
                let s = &prepared.segments[c.segment];
                if let Origin::Span { span, t0, t1 } = s.origin {
                    let fraction = if s.len > 1e-6 { c.along / s.len } else { 0.0 };
                    by_span[span].push((t0 + fraction * (t1 - t0)).clamp(0.001, 0.999));
                }
            }
            curved_line(*start, spans, &by_span, radius)
        }
    };
    if !jumped {
        return None;
    }
    let mut start = start;
    let (mut start_head, mut end_head) = (None, None);
    if head > 0.0 {
        let last = pieces.len() - 1;
        let before = if last == 0 {
            start
        } else {
            pieces[last - 1].end()
        };
        match pieces[last] {
            Piece::Cubic(c1, c2, p3) => {
                let t = (1.0 - head / cubic_length(before, c1, c2, p3)).clamp(0.5, 1.0);
                let (first, _) = split_cubic(before, c1, c2, p3, t);
                pieces[last] = Piece::Cubic(first[0], first[1], first[2]);
                end_head = Some((first[2], p3));
            }
            other => {
                pieces.pop();
                end_head = Some((before, other.end()));
            }
        }
        if both {
            match pieces[0] {
                Piece::Cubic(c1, c2, p3) => {
                    let t = (head / cubic_length(start, c1, c2, p3)).clamp(0.0, 0.5);
                    let (first, second) = split_cubic(start, c1, c2, p3, t);
                    start_head = Some((first[2], start));
                    start = first[2];
                    pieces[0] = Piece::Cubic(second[0], second[1], second[2]);
                }
                other => {
                    pieces.remove(0);
                    start_head = Some((other.end(), start));
                    start = other.end();
                }
            }
        }
    }
    Some(LinePieces {
        path: path_of(start, &pieces),
        start_head,
        end_head,
    })
}

fn path_of(start: Point, pieces: &[Piece]) -> String {
    let n = |v: f64| fmt_num(round2(v));
    let mut d = format!("M{} {}", n(start.x), n(start.y));
    for piece in pieces {
        d.push_str(&match *piece {
            Piece::Line(to) => format!(" L{} {}", n(to.x), n(to.y)),
            Piece::Quad(c, to) => format!(" Q{} {} {} {}", n(c.x), n(c.y), n(to.x), n(to.y)),
            Piece::Cubic(a, b, to) => format!(
                " C{} {} {} {} {} {}",
                n(a.x),
                n(a.y),
                n(b.x),
                n(b.y),
                n(to.x),
                n(to.y)
            ),
            Piece::Arc { r, sweep, to } => format!(
                " A{} {} 0 0 {} {} {}",
                n(r),
                n(r),
                u8::from(sweep),
                n(to.x),
                n(to.y)
            ),
        });
    }
    d
}

// Curves and corners

fn cubic_point(p0: Point, c1: Point, c2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point::new(
        a * p0.x + b * c1.x + c * c2.x + d * p3.x,
        a * p0.y + b * c1.y + c * c2.y + d * p3.y,
    )
}

fn cubic_derivative(p0: Point, c1: Point, c2: Point, p3: Point, t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let along = |a: f64, b: f64, c: f64, d: f64| {
        3.0 * u * u * (b - a) + 6.0 * u * t * (c - b) + 3.0 * t * t * (d - c)
    };
    (along(p0.x, c1.x, c2.x, p3.x), along(p0.y, c1.y, c2.y, p3.y))
}

fn cubic_length(p0: Point, c1: Point, c2: Point, p3: Point) -> f64 {
    let mut length = 0.0;
    let mut previous = p0;
    for s in 1..=CURVE_SAMPLES {
        let point = cubic_point(p0, c1, c2, p3, s as f64 / CURVE_SAMPLES as f64);
        length += (point.x - previous.x).hypot(point.y - previous.y);
        previous = point;
    }
    length.max(1e-6)
}

/// The part of a cubic from `t0` to `t1`: its controls and end.
fn subcurve(p0: Point, c1: Point, c2: Point, p3: Point, t0: f64, t1: f64) -> [Point; 3] {
    let (left, _) = split_cubic(p0, c1, c2, p3, t1);
    if t0 <= 0.0 {
        return left;
    }
    let (_, part) = split_cubic(p0, left[0], left[1], left[2], t0 / t1);
    part
}

fn strip_collinear(points: &[Point]) -> Vec<Point> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut out = vec![points[0]];
    for i in 1..points.len() - 1 {
        let a = out[out.len() - 1];
        let (b, c) = (points[i], points[i + 1]);
        let same_x = (a.x - b.x).abs() < 0.5 && (b.x - c.x).abs() < 0.5;
        let same_y = (a.y - b.y).abs() < 0.5 && (b.y - c.y).abs() < 0.5;
        if !same_x && !same_y {
            out.push(b);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrow_path::build_arrow_geometry;
    use crate::routing::Side;

    fn arrow(
        from: (f64, f64),
        to: (f64, f64),
        routing: Routing,
        vertices: &[Point],
    ) -> ArrowGeometry {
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
}
