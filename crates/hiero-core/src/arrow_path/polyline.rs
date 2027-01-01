//! Vertex editing and polyline distance, sampling, and intersection utilities.

use crate::geometry::{Point, Rect, round2, snap_by};
use crate::routing::{Entry, Side};

use super::{ArrowGeometry, BaseRoute, Routing, rounded, same_x, same_y};

/// The grid a corner dragged with the pointer snaps to: half the grid.
pub const BEND_SNAP: f64 = 10.0;

/// How close a corner dropped on another one must be to be taken away.
pub const VERTEX_MERGE_DISTANCE: f64 = 6.0;

// Editing corners

/// `point` on the `step` grid.
pub fn snap_vertex(point: Point, step: f64) -> Point {
    let snap = |v: f64| {
        if step > 0.0 {
            let s = snap_by(v, step);
            if s == 0.0 { 0.0 } else { s }
        } else {
            round2(v)
        }
    };
    Point::new(snap(point.x), snap(point.y))
}

/// Where in `geometry`'s corners one added at `pointer` goes: by the piece of line nearest it.
pub fn vertex_insert_index(geometry: &ArrowGeometry, pointer: Point) -> usize {
    let ArrowGeometry {
        polyline,
        segment_spans,
        ..
    } = geometry;
    if polyline.len() < 2 || segment_spans.is_empty() {
        return 0;
    }
    let mut best = f64::INFINITY;
    let mut span = 0;
    for i in 0..polyline.len() - 1 {
        let (closest, _) = closest_on_segment(polyline[i], polyline[i + 1], pointer);
        let d = pointer.distance(closest);
        if d < best {
            best = d;
            span = segment_spans.get(i).copied().unwrap_or(0);
        }
    }
    span.min(geometry.vertices.len())
}

/// `vertices` with `point` added at `index`.
pub fn with_inserted_vertex(vertices: &[Point], index: usize, point: Point) -> Vec<Point> {
    let mut next = vertices.to_vec();
    next.insert(index.min(next.len()), point);
    next
}

/// `vertices` with the one at `index` moved to `point`.
pub fn with_moved_vertex(vertices: &[Point], index: usize, point: Point) -> Vec<Point> {
    let mut next = vertices.to_vec();
    if let Some(v) = next.get_mut(index) {
        *v = point;
    }
    next
}

/// `vertices` without the one at `index`.
pub fn without_vertex(vertices: &[Point], index: usize) -> Vec<Point> {
    vertices
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, v)| *v)
        .collect()
}

/// `vertices` without the one at `active` when it's dropped on another one, so corners don't
/// stack; and whether it was taken away.
pub fn drop_overlapping_vertex(vertices: &[Point], active: usize) -> (Vec<Point>, bool) {
    let Some(&dropped) = vertices.get(active) else {
        return (vertices.to_vec(), false);
    };
    let overlaps = vertices
        .iter()
        .enumerate()
        .any(|(i, other)| i != active && dropped.distance(*other) < VERTEX_MERGE_DISTANCE);
    if overlaps {
        (without_vertex(vertices, active), true)
    } else {
        (vertices.to_vec(), false)
    }
}

/// Where a corner dragged to `candidate` goes on an elbowed arrow: kept on the line as drawn,
/// and out of the elements it joins. `index` is the corner moved, or where a new one goes.
pub fn constrain_elbow_vertex(
    base: &BaseRoute,
    base_vertices: &[Point],
    index: usize,
    is_new: bool,
    candidate: Point,
    step: f64,
) -> Point {
    let inside_box = base.context.as_ref().is_some_and(|c| {
        strictly_inside(c.source, candidate) || strictly_inside(c.target, candidate)
    });
    if inside_box {
        let prior = base.geometry(Routing::Elbow, base_vertices);
        return snap_along_polyline(&corners_of(&prior), candidate, step);
    }
    let trial = if is_new {
        with_inserted_vertex(base_vertices, index, candidate)
    } else {
        with_moved_vertex(base_vertices, index, candidate)
    };
    let corners = corners_of(&base.geometry(Routing::Elbow, &trial));
    if distance_to_polyline(&corners, candidate).2 <= 1.0 {
        return candidate;
    }
    snap_along_polyline(&corners, candidate, step)
}

/// The corners an arrow changed to elbowed keeps: those on its elbowed line, apart from its
/// ends and from each other, and out of the elements it joins.
pub fn prune_invalid_elbow_vertices(base: &BaseRoute, vertices: &[Point]) -> Vec<Point> {
    let mut current: Vec<Point> = vertices
        .iter()
        .copied()
        .filter(|v| {
            base.context
                .as_ref()
                .is_none_or(|c| !strictly_inside(c.source, *v) && !strictly_inside(c.target, *v))
        })
        .collect();
    for _ in 0..=vertices.len() {
        if current.is_empty() {
            break;
        }
        let geom = base.geometry(Routing::Elbow, &current);
        let corners = corners_of(&geom);
        let mut kept: Vec<Point> = Vec::new();
        for v in &current {
            let on_line = distance_to_polyline(&corners, *v).2 <= 1.5;
            let clear = v.distance(geom.from) >= VERTEX_MERGE_DISTANCE
                && v.distance(geom.to) >= VERTEX_MERGE_DISTANCE;
            let distinct = !kept
                .iter()
                .any(|other| v.distance(*other) < VERTEX_MERGE_DISTANCE);
            if on_line && clear && distinct {
                kept.push(*v);
            }
        }
        if kept.len() == current.len() {
            break;
        }
        current = kept;
    }
    current
}

pub(super) fn corners_of(geom: &ArrowGeometry) -> Vec<Point> {
    let mut corners = vec![geom.from];
    corners.extend_from_slice(&geom.elbow_bends);
    corners.push(geom.to);
    corners
}

/// Whether `p` is inside `rect`, more than a pixel clear of its borders.
pub(super) fn strictly_inside(rect: Rect, p: Point) -> bool {
    p.x > rect.x + 1.0
        && p.x < rect.right() - 1.0
        && p.y > rect.y + 1.0
        && p.y < rect.bottom() - 1.0
}

/// The point on the segment from `a` to `b` nearest `target`, and how far along it is, from 0
/// to 1.
fn closest_on_segment(a: Point, b: Point, target: Point) -> (Point, f64) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq > 0.0 {
        (((target.x - a.x) * dx + (target.y - a.y) * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (Point::new(a.x + dx * t, a.y + dy * t), t)
}

/// How far `target` is from the line through `points`.
pub fn distance_from_polyline(points: &[Point], target: Point) -> f64 {
    distance_to_polyline(points, target).2
}

/// The point on `points` nearest `target`, the piece it's on, and how far it is.
fn distance_to_polyline(points: &[Point], target: Point) -> (Point, usize, f64) {
    match points {
        [] => (target, 0, f64::INFINITY),
        [only] => (*only, 0, target.distance(*only)),
        _ => {
            let mut best = (points[0], 0, f64::INFINITY);
            for i in 0..points.len() - 1 {
                let (p, _) = closest_on_segment(points[i], points[i + 1], target);
                let d = target.distance(p);
                if d < best.2 {
                    best = (rounded(p), i, d);
                }
            }
            best
        }
    }
}

/// `target` moved onto the nearest straight piece of `points` and snapped along it.
fn snap_along_polyline(points: &[Point], target: Point, step: f64) -> Point {
    let (point, i, _) = distance_to_polyline(points, target);
    if points.len() < 2 {
        return point;
    }
    let (a, b) = (points[i], points[i + 1]);
    let snap = |v: f64| {
        if step > 0.0 {
            snap_by(v, step)
        } else {
            round2(v)
        }
    };
    if same_x(a, b) {
        Point::new(
            round2(a.x),
            round2(snap(point.y).clamp(a.y.min(b.y), a.y.max(b.y))),
        )
    } else if same_y(a, b) {
        Point::new(
            round2(snap(point.x).clamp(a.x.min(b.x), a.x.max(b.x))),
            round2(a.y),
        )
    } else {
        point
    }
}

// Along a line

/// How long the line through `points` is.
pub fn polyline_length(points: &[Point]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The point `fraction` of the way along the line through `points`.
pub fn point_along_polyline(points: &[Point], fraction: f64) -> Point {
    match points {
        [] => Point::default(),
        [only] => *only,
        _ if fraction <= 0.0 => points[0],
        _ if fraction >= 1.0 => points[points.len() - 1],
        _ => {
            let total = polyline_length(points);
            if total == 0.0 {
                return points[0];
            }
            let target = total * fraction;
            let mut walked = 0.0;
            for w in points.windows(2) {
                let (a, b) = (w[0], w[1]);
                let seg = a.distance(b);
                if walked + seg >= target && seg > 0.0 {
                    let local = (target - walked) / seg;
                    return Point::new(
                        round2(a.x + (b.x - a.x) * local),
                        round2(a.y + (b.y - a.y) * local),
                    );
                }
                walked += seg;
            }
            points[points.len() - 1]
        }
    }
}

/// Which way the line through `points` runs `fraction` of the way along it, as a vector one
/// long: level to the right for a line with no length.
pub fn tangent_along_polyline(points: &[Point], fraction: f64) -> Point {
    let level = Point::new(1.0, 0.0);
    let total = polyline_length(points);
    if points.len() < 2 || total == 0.0 {
        return level;
    }
    let target = total * fraction.clamp(0.0, 1.0);
    let mut walked = 0.0;
    let mut last = level;
    for w in points.windows(2) {
        let seg = w[0].distance(w[1]);
        if seg > 0.0 {
            last = Point::new((w[1].x - w[0].x) / seg, (w[1].y - w[0].y) / seg);
            if walked + seg >= target {
                return last;
            }
            walked += seg;
        }
    }
    last
}

/// How far a label dragged to `target` is along the line through `points`, as a whole
/// percentage, kept from 5 to 95 so it stays clear of the arrow's ends.
pub fn position_along_polyline(points: &[Point], target: Point) -> u8 {
    let percent = (fraction_along_polyline(points, target) * 100.0)
        .round()
        .clamp(5.0, 95.0);
    // From 5 to 95, so it fits.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "5 to 95"
    )]
    let percent = percent as u8;
    percent
}

/// Where the line through `points` first crosses into `rect`; nothing when it starts inside or
/// never reaches it. `along` is how far along the whole line.
pub fn entry_into_polyline(points: &[Point], rect: Rect) -> Option<Entry> {
    if points.len() < 2 {
        return None;
    }
    let total = polyline_length(points);
    if total == 0.0 {
        return None;
    }
    let inside =
        |p: Point| p.x > rect.x && p.x < rect.right() && p.y > rect.y && p.y < rect.bottom();
    if inside(points[0]) {
        return None;
    }
    let mut walked = 0.0;
    for w in points.windows(2) {
        let seg = w[0].distance(w[1]);
        if let Some(entry) = segment_entry(w[0], w[1], rect) {
            return Some(Entry {
                along: (walked + seg * entry.along) / total,
                ..entry
            });
        }
        walked += seg;
    }
    None
}

fn segment_entry(from: Point, to: Point, rect: Rect) -> Option<Entry> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let (right, bottom) = (rect.right(), rect.bottom());
    let crossings = [
        (from.x < rect.x && dx > 0.0).then(|| (Side::Left, (rect.x - from.x) / dx)),
        (from.x > right && dx < 0.0).then(|| (Side::Right, (right - from.x) / dx)),
        (from.y < rect.y && dy > 0.0).then(|| (Side::Top, (rect.y - from.y) / dy)),
        (from.y > bottom && dy < 0.0).then(|| (Side::Bottom, (bottom - from.y) / dy)),
    ];
    let (side, along) = crossings
        .into_iter()
        .flatten()
        .reduce(|last, next| if next.1 > last.1 { next } else { last })?;
    let point = Point::new(round2(from.x + dx * along), round2(from.y + dy * along));
    let within = |v: f64, lo: f64, hi: f64| v >= lo - 0.5 && v <= hi + 0.5;
    (along <= 1.0 && within(point.x, rect.x, right) && within(point.y, rect.y, bottom))
        .then_some(Entry { point, side, along })
}

/// How far along the line through `points` the point on it nearest `target` is, from 0 to 1.
pub fn fraction_along_polyline(points: &[Point], target: Point) -> f64 {
    let total = polyline_length(points);
    if total == 0.0 || points.len() < 2 {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    let mut best_along = 0.0;
    let mut walked = 0.0;
    for w in points.windows(2) {
        let seg = w[0].distance(w[1]);
        let (p, t) = closest_on_segment(w[0], w[1], target);
        let d = target.distance(p);
        if d < best {
            best = d;
            best_along = (walked + seg * t) / total;
        }
        walked += seg;
    }
    best_along
}
