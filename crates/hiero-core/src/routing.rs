//! Where arrows run and where their text and boxes go. A port of the prototype's
//! `utils/diagram-connections.ts`.

use std::collections::{HashMap, HashSet};

use crate::geometry::{Point, Rect, fmt_num, round2};
use crate::model::{ArrowPayload, ConnectionId, ElementId};

/// A side of an element's box: as files name it, such as `top`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    /// Such as "top", as files name it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
            Self::Left => "left",
        }
    }

    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// Whether the side runs up and down, so arrows meeting it run across.
    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// The ends of an arrow, by element id, and where it was moved to by hand, if it was.
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionEnds {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    pub manual_offset: Option<f64>,
}

/// Where an arrow is drawn: from a point on the source's side to a point on the target's side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Route {
    pub from: Point,
    pub to: Point,
    pub from_side: Side,
    pub to_side: Side,
    /// Whether the arrow runs straight at a position set by hand.
    pub placed_by_hand: bool,
}

/// How far a straight arrow stays from the corners of the sides it joins.
pub const STRAIGHT_MARGIN: f64 = 10.0;

/// How close two straight arrows on one side may run, so their connector boxes don't overlap.
pub const STRAIGHT_GAP: f64 = 40.0;

/// How far an automatic straight arrow is shifted at a time to clear another one.
const STRAIGHT_STEP: f64 = 10.0;

/// Where a straight arrow can run between two elements, along their facing sides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StraightRange {
    pub side: Side,
    pub start: f64,
    pub end: f64,
    pub source_start: f64,
}

/// The stretch, along two elements' facing sides, where the sides overlap, less a margin at
/// each corner. Coordinates are y for arrows between left and right sides, and x for arrows
/// between top and bottom sides.
pub fn straight_range(source: &Rect, target: &Rect) -> Option<StraightRange> {
    let side = facing_side(source, target);
    let (a, a_size, b, b_size) = if side.is_vertical() {
        (source.y, source.height, target.y, target.height)
    } else {
        (source.x, source.width, target.x, target.width)
    };
    let start = a.max(b) + STRAIGHT_MARGIN;
    let end = (a + a_size).min(b + b_size) - STRAIGHT_MARGIN;
    (end >= start).then_some(StraightRange {
        side,
        start,
        end,
        source_start: a,
    })
}

/// The side of `source` that faces `target`. Offsets are compared relative to the two boxes'
/// combined size, so wide boxes side by side still connect left to right.
pub fn facing_side(source: &Rect, target: &Rect) -> Side {
    let a = source.center();
    let b = target.center();
    let dx = (b.x - a.x) / (source.width + target.width);
    let dy = (b.y - a.y) / (source.height + target.height);
    if dx.abs() >= dy.abs() {
        if dx >= 0.0 { Side::Right } else { Side::Left }
    } else if dy >= 0.0 {
        Side::Bottom
    } else {
        Side::Top
    }
}

fn point_on_side(rect: &Rect, side: Side, fraction: f64) -> Point {
    match side {
        Side::Top => Point::new(rect.x + rect.width * fraction, rect.y),
        Side::Bottom => Point::new(rect.x + rect.width * fraction, rect.bottom()),
        Side::Left => Point::new(rect.x, rect.y + rect.height * fraction),
        Side::Right => Point::new(rect.right(), rect.y + rect.height * fraction),
    }
}

/// How many times the arrows meeting each side are put in order: once by where their other
/// elements are, then again by which way they run, as their other ends settle.
const SPREAD_ROUNDS: usize = 4;

/// The least room each arrow spread between a straight arrow and a side's end has, in pixels.
const SPREAD_MIN: f64 = 12.0;

/// The side of `source` an arrow to `target` leaves from, among `rects`, every element: the
/// facing side, unless the two are apart both across and down, the arrow running at a slant,
/// and it would run through fewer other elements from the other way's facing side, such as
/// out of a person's bottom into the top of an element below and to the side of it, past the
/// elements beside that one. Elements that hold either end don't count.
fn side_among(
    (source_id, source): (&ElementId, &Rect),
    (target_id, target): (&ElementId, &Rect),
    rects: &HashMap<ElementId, Rect>,
) -> Side {
    let side = facing_side(source, target);
    let apart_across = source.right() < target.x || target.right() < source.x;
    let apart_down = source.bottom() < target.y || target.bottom() < source.y;
    if !apart_across || !apart_down {
        return side;
    }
    let (a, b) = (source.center(), target.center());
    let other = if side.is_vertical() {
        if b.y > a.y { Side::Bottom } else { Side::Top }
    } else if b.x > a.x {
        Side::Right
    } else {
        Side::Left
    };
    let holds = |outer: &Rect, inner: &Rect| {
        outer.x <= inner.x
            && outer.y <= inner.y
            && outer.right() >= inner.right()
            && outer.bottom() >= inner.bottom()
    };
    let through = |side: Side| {
        let from = point_on_side(source, side, 0.5);
        let to = point_on_side(target, side.opposite(), 0.5);
        rects
            .iter()
            .filter(|(id, rect)| {
                *id != source_id
                    && *id != target_id
                    && !holds(rect, source)
                    && !holds(rect, target)
                    && segment_crosses_rect(from, to, rect)
            })
            .count()
    };
    if through(other) < through(side) {
        other
    } else {
        side
    }
}

/// Whether the segments from `a` to `b` and from `c` to `d` cross, away from their ends.
fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let denominator = (b.x - a.x) * (d.y - c.y) - (b.y - a.y) * (d.x - c.x);
    if denominator == 0.0 {
        return false;
    }
    let t = ((c.x - a.x) * (d.y - c.y) - (c.y - a.y) * (d.x - c.x)) / denominator;
    let u = ((c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)) / denominator;
    t > 0.001 && t < 0.999 && u > 0.001 && u < 0.999
}

/// Whether the segment from `a` to `b` runs through the inside of `rect`, by Liang–Barsky.
fn segment_crosses_rect(a: Point, b: Point, rect: &Rect) -> bool {
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    for (p, q) in [
        (-dx, a.x - rect.x),
        (dx, rect.right() - a.x),
        (-dy, a.y - rect.y),
        (dy, rect.bottom() - a.y),
    ] {
        if p == 0.0 {
            if q <= 0.0 {
                return false;
            }
        } else if p < 0.0 {
            low = low.max(q / p);
        } else {
            high = high.min(q / p);
        }
    }
    high - low > 0.001
}

/// Where one end of an automatic arrow meets its element: which element, and which side.
#[derive(Clone)]
struct Attachment {
    connection: ConnectionId,
    from: bool,
    element: ElementId,
    side: Side,
    /// Where the arrow's other element is, along this side's direction.
    sort_key: f64,
}

impl Attachment {
    fn key(&self) -> (ConnectionId, bool) {
        (self.connection.clone(), self.from)
    }
}

/// Where along their side each of `group`'s attachments goes, as a fraction of the side, in
/// `group`'s order. Evenly along the side, unless straight arrows run from it: then each
/// straight one keeps where it runs, and the others go evenly into the stretches between them
/// and the side's ends, each into the stretch on the way to its other end, keeping their order.
/// Evenly along the side after all where that would crowd them closer than `SPREAD_MIN`.
fn spread_around(
    group: &[Attachment],
    rect: &Rect,
    routes: &HashMap<ConnectionId, Route>,
    other_end: &dyn Fn(&Attachment) -> Option<Point>,
) -> Vec<f64> {
    let count = group.len() as f64;
    let even: Vec<f64> = (0..group.len())
        .map(|i| (i as f64 + 1.0) / (count + 1.0))
        .collect();
    let side = group[0].side;
    let horizontal = !side.is_vertical();
    let (start, length) = if horizontal {
        (rect.x, rect.width)
    } else {
        (rect.y, rect.height)
    };
    let along = |p: Point| if horizontal { p.x } else { p.y };
    let straight_at = |a: &Attachment| {
        routes
            .get(&a.connection)
            .map(|r| along(if a.from { r.from } else { r.to }))
    };
    // Where the straight arrows run along the side, in order.
    let mut anchors: Vec<f64> = group.iter().filter_map(straight_at).collect();
    anchors.sort_by(f64::total_cmp);
    if anchors.is_empty() || length <= 0.0 {
        return even;
    }
    // Each other arrow's stretch: the number of straight arrows before where its other end is.
    let mut stretches: Vec<Vec<usize>> = vec![Vec::new(); anchors.len() + 1];
    for (index, attachment) in group.iter().enumerate() {
        if straight_at(attachment).is_none() {
            let to = other_end(attachment).map_or(attachment.sort_key, along);
            stretches[anchors.iter().filter(|at| **at < to).count()].push(index);
        }
    }
    let mut fractions = even.clone();
    for (k, members) in stretches.iter().enumerate() {
        let low = if k == 0 { start } else { anchors[k - 1] };
        let high = if k == anchors.len() {
            start + length
        } else {
            anchors[k]
        };
        let step = (high - low) / (members.len() as f64 + 1.0);
        if !members.is_empty() && step < SPREAD_MIN {
            return even;
        }
        for (i, index) in members.iter().enumerate() {
            fractions[*index] = (low + step * (i as f64 + 1.0) - start) / length;
        }
    }
    fractions
}

/// Routes every arrow between the facing sides of its two elements. An arrow moved by hand
/// runs straight at its chosen position, kept within `straight_range`. Every other arrow runs
/// straight too when the sides overlap: in the middle of the overlap, or as near it as keeps it
/// `STRAIGHT_GAP` from the other straight arrows on those sides. An arrow that can't run
/// straight goes direct, between points spread evenly along the sides with the other automatic
/// arrows meeting them, at 1/(n+1), 2/(n+1), …, ordered by where their other end is, so they
/// don't cross. Arrows whose elements are missing, or that connect an element to itself, aren't
/// routed.
///
/// An arrow at a slant leaves from the other way's facing side where that runs it through
/// fewer other elements: see `side_among`. Arrows on one side are ordered by which way they
/// run, and arrows still crossing at an element swap places where that uncrosses them.
pub fn route_connections(
    rects: &HashMap<ElementId, Rect>,
    connections: &[ConnectionEnds],
) -> HashMap<ConnectionId, Route> {
    route_connections_centred(rects, connections, &HashSet::new())
}

/// Routes arrows as `route_connections` does, except that arrows meet the elements in `centred`
/// at the middle of their side, wherever the other end is, so moving such an element doesn't
/// slide its arrows along it. Such an arrow runs straight out of the middle while the other
/// element's facing side reaches across it, and direct from the middle otherwise; it can't be
/// moved by hand.
pub fn route_connections_centred(
    rects: &HashMap<ElementId, Rect>,
    connections: &[ConnectionEnds],
    centred: &HashSet<ElementId>,
) -> HashMap<ConnectionId, Route> {
    let mut routes: HashMap<ConnectionId, Route> = HashMap::new();
    let mut sides: HashMap<ConnectionId, Side> = HashMap::new();
    let mut side_of = |c: &ConnectionEnds, source: &Rect, target: &Rect| {
        *sides
            .entry(c.id.clone())
            .or_insert_with(|| side_among((&c.source_id, source), (&c.target_id, target), rects))
    };
    // Where straight arrows meet each side of each element.
    let mut taken: HashMap<(ElementId, Side), Vec<f64>> = HashMap::new();
    let keys_of = |c: &ConnectionEnds, side: Side| {
        [
            (c.source_id.clone(), side),
            (c.target_id.clone(), side.opposite()),
        ]
    };
    let mut run_straight = |taken: &mut HashMap<(ElementId, Side), Vec<f64>>,
                            c: &ConnectionEnds,
                            (source, target): (&Rect, &Rect),
                            side: Side,
                            at: f64,
                            placed_by_hand: bool| {
        for key in keys_of(c, side) {
            taken.entry(key).or_default().push(at);
        }
        let to_side = side.opposite();
        let point = |rect: &Rect, side: Side| match side {
            Side::Right => Point::new(rect.right(), at),
            Side::Left => Point::new(rect.x, at),
            Side::Bottom => Point::new(at, rect.bottom()),
            Side::Top => Point::new(at, rect.y),
        };
        routes.insert(
            c.id.clone(),
            Route {
                from: point(source, side),
                to: point(target, to_side),
                from_side: side,
                to_side,
                placed_by_hand,
            },
        );
    };

    // Arrows moved by hand, and those running straight out of a centred element, go first, so
    // the automatic ones keep clear of them.
    let mut automatic: Vec<(&ConnectionEnds, &Rect, &Rect)> = Vec::new();
    // Where arrows meet centred elements, by arrow and whether it's the arrow's start.
    let mut fixed: HashMap<(ConnectionId, bool), Point> = HashMap::new();
    for c in connections {
        let (Some(source), Some(target)) = (rects.get(&c.source_id), rects.get(&c.target_id))
        else {
            continue;
        };
        if c.source_id == c.target_id {
            continue;
        }
        let pinned = (
            centred.contains(&c.source_id),
            centred.contains(&c.target_id),
        );
        if pinned.0 || pinned.1 {
            let side = side_of(c, source, target);
            // Straight out of the middle of one centred end, when the other reaches across it.
            let across = |pinned: &Rect, other: &Rect| {
                let (at, start, end) = if side.is_vertical() {
                    (pinned.center().y, other.y, other.bottom())
                } else {
                    (pinned.center().x, other.x, other.right())
                };
                (start + STRAIGHT_MARGIN <= at && at <= end - STRAIGHT_MARGIN).then_some(at)
            };
            let straight = match pinned {
                (true, false) => across(source, target),
                (false, true) => across(target, source),
                _ => None,
            };
            if let Some(at) = straight {
                run_straight(&mut taken, c, (source, target), side, at, false);
                continue;
            }
            if pinned.0 {
                fixed.insert((c.id.clone(), true), point_on_side(source, side, 0.5));
            }
            if pinned.1 {
                fixed.insert(
                    (c.id.clone(), false),
                    point_on_side(target, side.opposite(), 0.5),
                );
            }
            automatic.push((c, source, target));
            continue;
        }
        if let (Some(offset), Some(range)) = (c.manual_offset, straight_range(source, target)) {
            let at = (range.source_start + offset)
                .max(range.start)
                .min(range.end);
            run_straight(&mut taken, c, (source, target), range.side, at, true);
            continue;
        }
        automatic.push((c, source, target));
    }

    let mut attachments: Vec<Attachment> = Vec::new();
    for &(c, source, target) in &automatic {
        let pinned = |from: bool| fixed.contains_key(&(c.id.clone(), from));
        if let Some(range) =
            straight_range(source, target).filter(|_| !pinned(true) && !pinned(false))
        {
            let keys = keys_of(c, range.side);
            let clear = |position: f64| {
                keys.iter().all(|key| {
                    taken.get(key).is_none_or(|others| {
                        others
                            .iter()
                            .all(|other| (other - position).abs() >= STRAIGHT_GAP)
                    })
                })
            };
            if let Some(at) = straight_positions(range.start, range.end).find(|&p| clear(p)) {
                run_straight(&mut taken, c, (source, target), range.side, at, false);
            }
        }
        // Straight arrows are counted in the even spacing too, so direct arrows keep their
        // order and stay clear of them.
        let from_side = side_of(c, source, target);
        let to_side = from_side.opposite();
        let horizontal = !from_side.is_vertical();
        let along = |rect: &Rect| {
            if horizontal {
                rect.center().x
            } else {
                rect.center().y
            }
        };
        // An end at a centred element has its place already.
        if !pinned(true) {
            attachments.push(Attachment {
                connection: c.id.clone(),
                from: true,
                element: c.source_id.clone(),
                side: from_side,
                sort_key: along(target),
            });
        }
        if !pinned(false) {
            attachments.push(Attachment {
                connection: c.id.clone(),
                from: false,
                element: c.target_id.clone(),
                side: to_side,
                sort_key: along(source),
            });
        }
    }

    // Spread the attachments on each side of each element evenly along it, in the order the
    // arrows leave it: first by where their other elements are, then, a few times over, by which
    // way each arrow runs from the side's middle to where its other end now is, so two arrows on
    // one side don't cross on their way out. A straight arrow on the side stays where it runs,
    // and the others are spread between it and the side's ends: those whose other end is past it
    // one way on that side of it, so none crosses it on the way out.
    let mut groups: Vec<((ElementId, Side), Vec<Attachment>)> = Vec::new();
    for attachment in &attachments {
        let key = (attachment.element.clone(), attachment.side);
        if let Some((_, group)) = groups.iter_mut().find(|(k, _)| *k == key) {
            group.push(attachment.clone());
        } else {
            groups.push((key, vec![attachment.clone()]));
        }
    }
    let mut points: HashMap<(ConnectionId, bool), Point> = HashMap::new();
    let other_end = |points: &HashMap<(ConnectionId, bool), Point>, a: &Attachment| {
        other_end_of(&routes, &fixed, points, a)
    };
    let heading = |points: &HashMap<(ConnectionId, bool), Point>, a: &Attachment| {
        let Some(at) = other_end(points, a) else {
            return a.sort_key;
        };
        let middle = point_on_side(&rects[&a.element], a.side, 0.5);
        let (along, out) = if a.side.is_vertical() {
            (at.y - middle.y, at.x - middle.x)
        } else {
            (at.x - middle.x, at.y - middle.y)
        };
        along / out.abs().max(1.0)
    };
    for round in 0..SPREAD_ROUNDS {
        let keys: HashMap<(ConnectionId, bool), f64> = attachments
            .iter()
            .map(|a| {
                let key = if round == 0 {
                    a.sort_key
                } else {
                    heading(&points, a)
                };
                (a.key(), key)
            })
            .collect();
        for (_, group) in &mut groups {
            group.sort_by(|a, b| {
                keys[&a.key()]
                    .total_cmp(&keys[&b.key()])
                    .then(a.sort_key.total_cmp(&b.sort_key))
                    .then_with(|| a.connection.cmp(&b.connection))
            });
            let rect = &rects[&group[0].element];
            let fractions = spread_around(group, rect, &routes, &|a| other_end(&points, a));
            for (attachment, fraction) in group.iter().zip(fractions) {
                points.insert(
                    attachment.key(),
                    point_on_side(rect, attachment.side, fraction),
                );
            }
        }
    }

    let (points, side_at) = uncross(&attachments, rects, &routes, &fixed, points);

    for (c, source, target) in automatic {
        if routes.contains_key(&c.id) {
            continue;
        }
        let end = |from: bool| {
            let key = (c.id.clone(), from);
            fixed.get(&key).or_else(|| points.get(&key))
        };
        let (Some(from), Some(to)) = (end(true), end(false)) else {
            continue;
        };
        let from_side = side_of(c, source, target);
        routes.insert(
            c.id.clone(),
            Route {
                from: *from,
                to: *to,
                from_side: side_at
                    .get(&(c.id.clone(), true))
                    .copied()
                    .unwrap_or(from_side),
                to_side: side_at
                    .get(&(c.id.clone(), false))
                    .copied()
                    .unwrap_or(from_side.opposite()),
                placed_by_hand: false,
            },
        );
    }
    routes
}

/// A value for each end of each arrow: by arrow, and whether it's the arrow's start.
type ByEnd<T> = HashMap<(ConnectionId, bool), T>;

/// Where the other end of attachment `a`'s arrow is: where its straight route or a centred
/// element puts it, or where it's been spread to so far, in `points`.
fn other_end_of(
    routes: &HashMap<ConnectionId, Route>,
    fixed: &ByEnd<Point>,
    points: &ByEnd<Point>,
    a: &Attachment,
) -> Option<Point> {
    let other = (a.connection.clone(), !a.from);
    routes
        .get(&a.connection)
        .map(|r| if a.from { r.to } else { r.from })
        .or_else(|| fixed.get(&other).copied())
        .or_else(|| points.get(&other).copied())
}

/// Any two arrows meeting an element that still cross, once spread, swap places, sides and all,
/// where that uncrosses them without crossing more of that element's arrows or running one
/// through the element itself. A straight arrow keeps its own place, but an arrow on its side
/// can take the place it was given in the spacing, or go past it.
///
/// Returns the points, moved, and the side each attachment ends up on.
fn uncross(
    attachments: &[Attachment],
    rects: &HashMap<ElementId, Rect>,
    routes: &HashMap<ConnectionId, Route>,
    fixed: &ByEnd<Point>,
    mut points: ByEnd<Point>,
) -> (ByEnd<Point>, ByEnd<Side>) {
    let other_end = |points: &ByEnd<Point>, a: &Attachment| other_end_of(routes, fixed, points, a);
    let mut side_at: ByEnd<Side> = attachments.iter().map(|a| (a.key(), a.side)).collect();
    let mut by_element: Vec<(ElementId, Vec<Attachment>)> = Vec::new();
    for attachment in attachments {
        if let Some((_, group)) = by_element
            .iter_mut()
            .find(|(id, _)| *id == attachment.element)
        {
            group.push(attachment.clone());
        } else {
            by_element.push((attachment.element.clone(), vec![attachment.clone()]));
        }
    }
    let straight = |a: &Attachment| routes.contains_key(&a.connection);
    let at_of = |points: &ByEnd<Point>, a: &Attachment| {
        routes
            .get(&a.connection)
            .map_or_else(|| points[&a.key()], |r| if a.from { r.from } else { r.to })
    };
    let cross = |points: &ByEnd<Point>, a: &Attachment, b: &Attachment| match (
        other_end(points, a),
        other_end(points, b),
    ) {
        (Some(ta), Some(tb)) => segments_cross(at_of(points, a), ta, at_of(points, b), tb),
        _ => false,
    };
    let into_itself = |points: &ByEnd<Point>, a: &Attachment| {
        other_end(points, a)
            .is_some_and(|to| segment_crosses_rect(at_of(points, a), to, &rects[&a.element]))
    };
    for (element, group) in &by_element {
        let total = |points: &ByEnd<Point>| {
            group
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    group[i + 1..]
                        .iter()
                        .filter(|b| cross(points, a, b))
                        .count()
                })
                .sum::<usize>()
        };
        let mut improved = true;
        let mut tries = 0;
        while improved && tries < group.len() {
            improved = false;
            tries += 1;
            for i in 0..group.len() {
                for j in i + 1..group.len() {
                    let (a, b) = (&group[i], &group[j]);
                    if (straight(a) && straight(b)) || !cross(&points, a, b) {
                        continue;
                    }
                    let before = total(&points);
                    let (pa, pb) = (points.get(&a.key()).copied(), points.get(&b.key()).copied());
                    let (sa, sb) = (side_at[&a.key()], side_at[&b.key()]);
                    let keeps = |points: &ByEnd<Point>, moved: &[&Attachment]| {
                        total(points) < before && !moved.iter().any(|m| into_itself(points, m))
                    };
                    if let (Some(pa), Some(pb)) = (pa, pb)
                        && (sa == sb || (!straight(a) && !straight(b)))
                    {
                        points.insert(a.key(), pb);
                        points.insert(b.key(), pa);
                        side_at.insert(a.key(), sb);
                        side_at.insert(b.key(), sa);
                        if keeps(&points, &[a, b]) {
                            improved = true;
                            continue;
                        }
                        points.insert(a.key(), pa);
                        points.insert(b.key(), pb);
                        side_at.insert(a.key(), sa);
                        side_at.insert(b.key(), sb);
                    }
                    // Or, past a straight arrow on the same side, halfway between it and
                    // either end.
                    let (moving, fixed_one) = match (straight(a), straight(b)) {
                        (true, false) => (b, a),
                        (false, true) => (a, b),
                        _ => continue,
                    };
                    if sa != sb {
                        continue;
                    }
                    let Some(was) = points.get(&moving.key()).copied() else {
                        continue;
                    };
                    let past = at_of(&points, fixed_one);
                    let rect = &rects[element];
                    for corner in [0.0, 1.0] {
                        let end = point_on_side(rect, sa, corner);
                        let halfway =
                            Point::new(f64::midpoint(past.x, end.x), f64::midpoint(past.y, end.y));
                        points.insert(moving.key(), halfway);
                        if keeps(&points, &[moving]) {
                            improved = true;
                            break;
                        }
                        points.insert(moving.key(), was);
                    }
                }
            }
        }
    }
    (points, side_at)
}

/// Where an automatic straight arrow may run, best first: the middle of the range, then
/// `STRAIGHT_STEP` either side of it, further and further out, to the ends of the range.
fn straight_positions(start: f64, end: f64) -> impl Iterator<Item = f64> {
    let middle = f64::midpoint(start, end);
    let half = (end - start) / 2.0;
    std::iter::once(middle).chain(
        (1..)
            .map(|n| f64::from(n) * STRAIGHT_STEP)
            .take_while(move |&shift| shift <= half)
            .flat_map(move |shift| [middle + shift, middle - shift]),
    )
}

/// How far an arrow's text sits from where the arrow starts: along the line, and off its side.
pub const LABEL_ALONG: f64 = 3.0;
pub const LABEL_ACROSS: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    /// Centred on the anchor, such as text moved along a level line.
    Middle,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vertical {
    /// The text hangs below the anchor.
    Top,
    /// The text sits above the anchor.
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelPlacement {
    pub anchor: Point,
    pub align: Align,
    pub vertical: Vertical,
}

/// Where an arrow's text goes: near the start of the arrow, on the left-hand side of its
/// direction of travel.
pub fn label_placement(from: Point, to: Point) -> LabelPlacement {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    if dy.abs() > dx.abs() {
        return if dy > 0.0 {
            LabelPlacement {
                anchor: Point::new(from.x + LABEL_ACROSS, from.y + LABEL_ALONG),
                align: Align::Start,
                vertical: Vertical::Top,
            }
        } else {
            LabelPlacement {
                anchor: Point::new(from.x - LABEL_ACROSS, from.y - LABEL_ALONG),
                align: Align::End,
                vertical: Vertical::Bottom,
            }
        };
    }
    if dx >= 0.0 {
        LabelPlacement {
            anchor: Point::new(from.x + LABEL_ALONG, from.y - LABEL_ACROSS),
            align: Align::Start,
            vertical: Vertical::Bottom,
        }
    } else {
        LabelPlacement {
            anchor: Point::new(from.x - LABEL_ALONG, from.y + LABEL_ACROSS),
            align: Align::End,
            vertical: Vertical::Top,
        }
    }
}

/// Where an arrow's text goes when it's been moved `position` percent of the way along the line
/// through `points`: centred over the point on a mostly level stretch, above a line going right
/// and below one going left; on a mostly upright stretch, to the right of a line going down and
/// to the left of one going up.
pub fn label_placement_along(points: &[Point], position: f64) -> LabelPlacement {
    let fraction = position.clamp(0.0, 100.0) / 100.0;
    let point = crate::arrow_path::point_along_polyline(points, fraction);
    let dir = crate::arrow_path::tangent_along_polyline(points, fraction);
    if dir.y.abs() > dir.x.abs() {
        return if dir.y > 0.0 {
            LabelPlacement {
                anchor: Point::new(round2(point.x + LABEL_ACROSS), point.y),
                align: Align::Start,
                vertical: Vertical::Top,
            }
        } else {
            LabelPlacement {
                anchor: Point::new(round2(point.x - LABEL_ACROSS), point.y),
                align: Align::End,
                vertical: Vertical::Bottom,
            }
        };
    }
    if dir.x >= 0.0 {
        LabelPlacement {
            anchor: Point::new(point.x, round2(point.y - LABEL_ACROSS)),
            align: Align::Middle,
            vertical: Vertical::Bottom,
        }
    } else {
        LabelPlacement {
            anchor: Point::new(point.x, round2(point.y + LABEL_ACROSS)),
            align: Align::Middle,
            vertical: Vertical::Top,
        }
    }
}

/// The x, baseline y, and alignment that draw text of `font_size` at a placement.
pub fn label_text_position(placement: LabelPlacement, font_size: f64) -> (Point, Align) {
    let y = match placement.vertical {
        Vertical::Top => placement.anchor.y + font_size * 0.8,
        Vertical::Bottom => placement.anchor.y - font_size * 0.2,
    };
    (Point::new(placement.anchor.x, y), placement.align)
}

/// The small return arrow of a bi-directional arrow: where it starts, how long, how far off.
pub const RETURN_ARROW_ALONG: f64 = 3.0;
pub const RETURN_ARROW_LENGTH: f64 = 12.0;
pub const RETURN_ARROW_ACROSS: f64 = 7.0;

/// Where a bi-directional arrow's small return arrow goes: beside the start of the line, on
/// the right-hand side of its direction of travel, pointing back towards the source. There's
/// none when the line is too short to fit it.
pub fn return_arrow_placement(from: Point, to: Point) -> Option<(Point, Point)> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = dx.hypot(dy);
    if length < RETURN_ARROW_ALONG + RETURN_ARROW_LENGTH + 16.0 {
        return None;
    }
    let unit = Point::new(dx / length, dy / length);
    let right = Point::new(-unit.y, unit.x);
    let at = |along: f64| {
        Point::new(
            round2(from.x + unit.x * along + right.x * RETURN_ARROW_ACROSS),
            round2(from.y + unit.y * along + right.y * RETURN_ARROW_ACROSS),
        )
    };
    Some((
        at(RETURN_ARROW_ALONG + RETURN_ARROW_LENGTH),
        at(RETURN_ARROW_ALONG),
    ))
}

/// A payload icon's size: a wide envelope for an e-mail, a tall page for a file.
pub const fn payload_icon_size(payload: ArrowPayload) -> Option<(f64, f64)> {
    match payload {
        ArrowPayload::None => None,
        ArrowPayload::Email => Some((16.0, 11.0)),
        ArrowPayload::File => Some((12.0, 15.0)),
    }
}

/// How far a payload icon keeps from the line, and from a return arrow before it on the line.
const PAYLOAD_ICON_ACROSS: f64 = 5.0;
const PAYLOAD_ICON_AFTER_RETURN_ARROW: f64 = 4.0;

/// Where an arrow's payload icon goes, such as an e-mail's envelope: beside the start of the
/// line, on the right-hand side of its direction of travel, opposite its text. A
/// bi-directional arrow's return arrow is on that side too, so the icon goes past it, further
/// along the line. The icon stays upright, so on a diagonal line it keeps clear by its corner
/// nearest the line. There's none for no payload, or on a line with no length.
pub fn payload_icon_placement(
    from: Point,
    to: Point,
    payload: ArrowPayload,
    bidirectional: bool,
) -> Option<Rect> {
    let (width, height) = payload_icon_size(payload)?;
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = dx.hypot(dy);
    if length == 0.0 {
        return None;
    }
    let unit = Point::new(dx / length, dy / length);
    // The right-hand side of the direction of travel, with y pointing down the screen.
    let right = Point::new(-unit.y, unit.x);
    // How far the upright icon reaches along the line, and away from it.
    let along_extent = unit.x.abs() * width + unit.y.abs() * height;
    let across_extent = right.x.abs() * width + right.y.abs() * height;
    let start = if bidirectional && return_arrow_placement(from, to).is_some() {
        RETURN_ARROW_ALONG + RETURN_ARROW_LENGTH + PAYLOAD_ICON_AFTER_RETURN_ARROW
    } else {
        LABEL_ALONG
    };
    let along = start + along_extent / 2.0;
    let across = PAYLOAD_ICON_ACROSS + across_extent / 2.0;
    Some(Rect::new(
        round2(from.x + unit.x * along + right.x * across - width / 2.0),
        round2(from.y + unit.y * along + right.y * across - height / 2.0),
        width,
        height,
    ))
}

/// The SVG path data that draws a payload icon in `rect`: its outline, filled and stroked, and
/// its details, stroked only: an envelope's flap, or a page's folded corner and lines of text.
pub fn payload_icon_paths(payload: ArrowPayload, rect: Rect) -> (String, String) {
    let Rect {
        x,
        y,
        width: w,
        height: h,
    } = rect;
    let n = |v: f64| fmt_num(round2(v));
    if payload == ArrowPayload::Email {
        return (
            format!("M{} {}H{}V{}H{}Z", n(x), n(y), n(x + w), n(y + h), n(x)),
            format!(
                "M{} {}L{} {}L{} {}",
                n(x),
                n(y),
                n(x + w / 2.0),
                n(y + h * 0.6),
                n(x + w),
                n(y)
            ),
        );
    }
    let fold = (w / 3.0).round();
    let lines: String = [0.5, 0.7, 0.85]
        .iter()
        .map(|at| format!("M{} {}H{}", n(x + 2.5), n(y + h * at), n(x + w - 2.5)))
        .collect();
    (
        format!(
            "M{} {}H{}L{} {}V{}H{}Z",
            n(x),
            n(y),
            n(x + w - fold),
            n(x + w),
            n(y + fold),
            n(y + h),
            n(x)
        ),
        format!(
            "M{} {}V{}H{}{lines}",
            n(x + w - fold),
            n(y),
            n(y + fold),
            n(x + w)
        ),
    )
}

/// A connector box's height, text size, padding beside its text, and narrowest width.
pub const CONNECTOR_BOX_HEIGHT: f64 = 20.0;
pub const CONNECTOR_BOX_FONT_SIZE: f64 = 12.0;
pub const CONNECTOR_BOX_PADDING_X: f64 = 6.0;
pub const CONNECTOR_BOX_MIN_WIDTH: f64 = 32.0;

/// Where an arrow's connector box goes, such as "API": against the side of the target the
/// arrow meets, centred on where the arrow met it. The arrow then ends at the box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectorPlacement {
    pub rect: Rect,
    pub arrow_end: Point,
    pub text: Point,
}

pub fn connector_placement(to: Point, to_side: Side, text_width: f64) -> ConnectorPlacement {
    let height = CONNECTOR_BOX_HEIGHT;
    let width = CONNECTOR_BOX_MIN_WIDTH.max(text_width.ceil() + CONNECTOR_BOX_PADDING_X * 2.0);
    let rect = match to_side {
        Side::Left => Rect::new(to.x - width, to.y - height / 2.0, width, height),
        Side::Right => Rect::new(to.x, to.y - height / 2.0, width, height),
        Side::Top => Rect::new(to.x - width / 2.0, to.y - height, width, height),
        Side::Bottom => Rect::new(to.x - width / 2.0, to.y, width, height),
    };
    let arrow_end = match to_side {
        Side::Left => Point::new(rect.x, to.y),
        Side::Right => Point::new(rect.x + width, to.y),
        Side::Top => Point::new(to.x, rect.y),
        Side::Bottom => Point::new(to.x, rect.y + height),
    };
    let rounded = Rect {
        x: round2(rect.x),
        y: round2(rect.y),
        ..rect
    };
    ConnectorPlacement {
        rect: rounded,
        arrow_end,
        text: connector_text_position(&rounded),
    }
}

/// Where a connector box's text goes, centred in it: its x and its baseline's y.
pub fn connector_text_position(rect: &Rect) -> Point {
    box_text_position(rect, CONNECTOR_BOX_FONT_SIZE)
}

/// Where text `font_size` tall goes, centred in a box: as [`connector_text_position`].
pub fn box_text_position(rect: &Rect, font_size: f64) -> Point {
    Point::new(
        round2(rect.x + rect.width / 2.0),
        round2(rect.y + rect.height / 2.0 + font_size * 0.35),
    )
}

/// A box of text on an arrow: its height, text size, room beside its text, and narrowest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxMetrics {
    pub height: f64,
    pub font_size: f64,
    pub padding_x: f64,
    pub min_width: f64,
}

/// A physical arrow's tag, its protocol and port: more compact than a connector box.
pub const PHYSICAL_TAG_BOX: BoxMetrics = BoxMetrics {
    height: 14.0,
    font_size: 8.0,
    padding_x: 4.0,
    min_width: 22.0,
};

/// A box sized by `metrics` for text `text_width` wide, centred on `center`, and where its
/// text goes.
pub fn box_placement_at(center: Point, text_width: f64, metrics: BoxMetrics) -> (Rect, Point) {
    let width = metrics
        .min_width
        .max(text_width.ceil() + metrics.padding_x * 2.0);
    let rect = Rect::new(
        round2(center.x - width / 2.0),
        round2(center.y - metrics.height / 2.0),
        width,
        metrics.height,
    );
    (rect, box_text_position(&rect, metrics.font_size))
}

/// Where a line enters a box: the point on its border, the side, and how far along the line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    pub point: Point,
    pub side: Side,
    /// How far along the line it enters, from 0 at its start to 1 at its end.
    pub along: f64,
}

/// Where the line from `from` to `to` crosses into `rect`, or nothing when it starts inside it
/// or doesn't reach it. A line that runs through a corner enters on the side it crosses last.
pub fn entry_into(from: Point, to: Point, rect: Rect) -> Option<Entry> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let (right, bottom) = (rect.right(), rect.bottom());
    // The sides the line starts outside of and heads towards, with how far along it crosses
    // each.
    let crossings = [
        (from.x < rect.x && dx > 0.0).then(|| (Side::Left, (rect.x - from.x) / dx)),
        (from.x > right && dx < 0.0).then(|| (Side::Right, (right - from.x) / dx)),
        (from.y < rect.y && dy > 0.0).then(|| (Side::Top, (rect.y - from.y) / dy)),
        (from.y > bottom && dy < 0.0).then(|| (Side::Bottom, (bottom - from.y) / dy)),
    ];
    // It's inside once it has crossed every side it was outside of.
    let (side, along) = crossings
        .into_iter()
        .flatten()
        .reduce(|last, next| if next.1 > last.1 { next } else { last })?;
    let point = Point::new(from.x + dx * along, from.y + dy * along);
    let within = |value: f64, start: f64, end: f64| value >= start - 0.5 && value <= end + 0.5;
    (along <= 1.0 && within(point.x, rect.x, right) && within(point.y, rect.y, bottom))
        .then_some(Entry { point, side, along })
}

pub fn transformation_placement(from: Point, to: Point, text_width: f64) -> (Rect, Point) {
    transformation_placement_at(
        Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0),
        text_width,
    )
}

/// Where an arrow's transformation box goes centred on `center`, such as half way along an
/// elbowed line, sized as [`transformation_placement`] sizes it.
pub fn transformation_placement_at(center: Point, text_width: f64) -> (Rect, Point) {
    let height = CONNECTOR_BOX_HEIGHT;
    let width = CONNECTOR_BOX_MIN_WIDTH.max(text_width.ceil() + CONNECTOR_BOX_PADDING_X * 2.0);
    let rect = Rect::new(
        round2(center.x - width / 2.0),
        round2(center.y - height / 2.0),
        width,
        height,
    );
    (rect, connector_text_position(&rect))
}

#[cfg(test)]
mod tests {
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
        let rects: HashMap<ElementId, Rect> =
            [("a".into(), Rect::new(0.0, 0.0, 10.0, 10.0))].into();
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
        let d =
            (p.to.x - p.from.x) * (q.to.y - q.from.y) - (p.to.y - p.from.y) * (q.to.x - q.from.x);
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
        let routes =
            route_connections(&rects, &[ends("out", "hub", "t2"), ends("in", "t1", "hub")]);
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
}
