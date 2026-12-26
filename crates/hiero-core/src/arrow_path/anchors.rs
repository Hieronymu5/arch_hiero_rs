//! Anchors on an element's perimeter and where an arrow's ends meet its source and target.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::geometry::{Point, Rect, round2};
use crate::routing::Side;

use super::{ArrowRoute, End};

/// Where an arrow's end was moved to on its element's border: a side, and how far along it,
/// from 0 at its top or left to 1 at its bottom or right. In files, `sourceAnchor` and
/// `targetAnchor`; left out, the end goes where the arrow is routed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConnectionAnchor {
    pub side: Side,
    pub offset: f64,
}

/// How near an element's box the pointer must be, dragging an arrow's end, to move the end
/// along its border.
pub const ANCHOR_MARGIN: f64 = 24.0;

/// How far an elbowed arrow stays from the corners of a wide element's side.
const SIDE_EDGE_INSET: f64 = 10.0;

/// The width or height at or below which an elbowed arrow meets the middle of a side.
const CENTER_SNAP_SPAN: f64 = 64.0;

/// The point on `rect`'s border that `anchor` names, and its side.
pub fn anchor_point_on_rect(rect: Rect, anchor: ConnectionAnchor) -> (Point, Side) {
    let t = anchor.offset.clamp(0.0, 1.0);
    let point = match anchor.side {
        Side::Top => Point::new(round2(rect.x + rect.width * t), rect.y),
        Side::Bottom => Point::new(round2(rect.x + rect.width * t), rect.bottom()),
        Side::Left => Point::new(rect.x, round2(rect.y + rect.height * t)),
        Side::Right => Point::new(rect.right(), round2(rect.y + rect.height * t)),
    };
    (point, anchor.side)
}

/// Where on `rect`'s border an arrow's end dragged to `pointer` goes: on the nearest side, at
/// its middle within 6 px of it, else on a multiple of `snap_step` along it, clear of its
/// corners.
pub fn snap_anchor_on_rect(rect: Rect, pointer: Point, snap_step: f64) -> ConnectionAnchor {
    let cx = pointer.x.clamp(rect.x, rect.right());
    let cy = pointer.y.clamp(rect.y, rect.bottom());
    let candidates = [
        (
            Side::Top,
            (pointer.x - cx).hypot(pointer.y - rect.y),
            cx - rect.x,
            rect.width,
        ),
        (
            Side::Bottom,
            (pointer.x - cx).hypot(pointer.y - rect.bottom()),
            cx - rect.x,
            rect.width,
        ),
        (
            Side::Left,
            (pointer.x - rect.x).hypot(pointer.y - cy),
            cy - rect.y,
            rect.height,
        ),
        (
            Side::Right,
            (pointer.x - rect.right()).hypot(pointer.y - cy),
            cy - rect.y,
            rect.height,
        ),
    ];
    let (side, _, local, span) = candidates
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or(candidates[0]);
    if span <= 0.0 {
        return ConnectionAnchor { side, offset: 0.5 };
    }
    let inset = (span * 0.15).min(8.0);
    let center = span / 2.0;
    let mut local = local.clamp(inset, span - inset);
    if (local - center).abs() <= 6.0 {
        local = center;
    } else if snap_step > 0.0 {
        local = ((local / snap_step).round() * snap_step).clamp(inset, span - inset);
    }
    let offset = ((local / span).clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
    ConnectionAnchor { side, offset }
}

/// Whether `pointer` is inside `rect` or within `margin` of it.
pub fn is_near_rect_perimeter(rect: Rect, pointer: Point, margin: f64) -> bool {
    pointer.x >= rect.x - margin
        && pointer.x <= rect.right() + margin
        && pointer.y >= rect.y - margin
        && pointer.y <= rect.bottom() + margin
}

/// Where an arrow end at a point on a side of its element is drawn, for shapes that aren't
/// boxes, such as a flowchart decision's diamond or a conceptual application in the cloud.
pub type EndResolver = Arc<dyn Fn(End, Side, Point) -> Point + Send + Sync>;

/// The boxes an arrow joins, and where its ends are drawn on their shapes, so an arrow with
/// corners meets each element on the side facing its nearest corner.
#[derive(Clone)]
pub struct AnchorContext {
    pub source: Rect,
    pub target: Rect,
    /// Where the arrow's start was moved to on `source`'s border, if it was.
    pub source_anchor: Option<ConnectionAnchor>,
    /// Where the arrow's end was moved to on `target`'s border, if it was.
    pub target_anchor: Option<ConnectionAnchor>,
    pub resolve_end: Option<EndResolver>,
}

impl AnchorContext {
    pub fn new(source: Rect, target: Rect) -> Self {
        Self {
            source,
            target,
            source_anchor: None,
            target_anchor: None,
            resolve_end: None,
        }
    }

    /// This context, with the ends pinned where `route` says.
    #[must_use]
    pub fn pinned(mut self, route: &ArrowRoute) -> Self {
        self.source_anchor = route.source_anchor;
        self.target_anchor = route.target_anchor;
        self
    }

    /// Whether either end is pinned.
    pub fn is_pinned(&self) -> bool {
        self.source_anchor.is_some() || self.target_anchor.is_some()
    }

    /// The rect `end` is on.
    pub fn rect(&self, end: End) -> Rect {
        match end {
            End::From => self.source,
            End::To => self.target,
        }
    }

    /// This context, drawing the ends with `resolve`.
    #[must_use]
    pub fn resolving(
        mut self,
        resolve: impl Fn(End, Side, Point) -> Point + Send + Sync + 'static,
    ) -> Self {
        self.resolve_end = Some(Arc::new(resolve));
        self
    }

    pub(super) fn resolve(&self, end: End, side: Side, point: Point) -> Point {
        self.resolve_end
            .as_ref()
            .map_or(point, |resolve| resolve(end, side, point))
    }
}

impl std::fmt::Debug for AnchorContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnchorContext")
            .field("source", &self.source)
            .field("target", &self.target)
            .field("source_anchor", &self.source_anchor)
            .field("target_anchor", &self.target_anchor)
            .field("resolve_end", &self.resolve_end.is_some())
            .finish()
    }
}

impl PartialEq for AnchorContext {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
            && self.target == other.target
            && self.source_anchor == other.source_anchor
            && self.target_anchor == other.target_anchor
            && match (&self.resolve_end, &other.resolve_end) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            }
    }
}

fn side_coord(start: f64, span: f64, desired: f64) -> f64 {
    if span <= CENTER_SNAP_SPAN {
        return round2(start + span / 2.0);
    }
    round2(desired.clamp(start + SIDE_EDGE_INSET, start + span - SIDE_EDGE_INSET))
}

pub(super) struct Anchored {
    pub(super) point: Point,
    pub(super) side: Side,
}

/// Where an end pinned at `anchor` on `rect` is drawn.
pub(super) fn pinned_end(
    rect: Rect,
    anchor: ConnectionAnchor,
    ctx: &AnchorContext,
    end: End,
) -> Anchored {
    let (point, side) = anchor_point_on_rect(rect, anchor);
    Anchored {
        point: ctx.resolve(end, side, point),
        side,
    }
}

/// The ends of an arrow without corners when one or both are pinned: each pinned one where
/// it was put, and an unpinned one `fallback` as routed, or, when `aim` says so, where the
/// line from its element's centre towards the pinned end leaves it, as a straight line's does.
pub(super) fn pinned_ends(
    (from, from_side): (Point, Side),
    (to, to_side): (Point, Side),
    ctx: &AnchorContext,
    aim: bool,
) -> (Anchored, Anchored) {
    let start = match (ctx.source_anchor, ctx.target_anchor) {
        (Some(a), _) => pinned_end(ctx.source, a, ctx, End::From),
        (None, Some(b)) if aim => {
            let toward = anchor_point_on_rect(ctx.target, b).0;
            ray_anchored_end(ctx.source, toward, (from, from_side), ctx, End::From)
        }
        _ => Anchored {
            point: from,
            side: from_side,
        },
    };
    let end = match ctx.target_anchor {
        Some(b) => pinned_end(ctx.target, b, ctx, End::To),
        None if aim && ctx.source_anchor.is_some() => {
            ray_anchored_end(ctx.target, start.point, (to, to_side), ctx, End::To)
        }
        None => Anchored {
            point: to,
            side: to_side,
        },
    };
    (start, end)
}

/// Where the line from `rect`'s centre towards `toward` leaves it.
pub(super) fn ray_anchored_end(
    rect: Rect,
    toward: Point,
    fallback: (Point, Side),
    ctx: &AnchorContext,
    end: End,
) -> Anchored {
    let center = rect.center();
    let (dx, dy) = (toward.x - center.x, toward.y - center.y);
    if dx.hypot(dy) < 0.5 || rect.width <= 0.0 || rect.height <= 0.0 {
        return Anchored {
            point: ctx.resolve(end, fallback.1, fallback.0),
            side: fallback.1,
        };
    }
    let tx = if dx.abs() > 1e-6 {
        rect.width / 2.0 / dx.abs()
    } else {
        f64::INFINITY
    };
    let ty = if dy.abs() > 1e-6 {
        rect.height / 2.0 / dy.abs()
    } else {
        f64::INFINITY
    };
    let t = tx.min(ty);
    let side = if tx <= ty {
        if dx >= 0.0 { Side::Right } else { Side::Left }
    } else if dy >= 0.0 {
        Side::Bottom
    } else {
        Side::Top
    };
    let raw = Point::new(round2(center.x + dx * t), round2(center.y + dy * t));
    Anchored {
        point: ctx.resolve(end, side, raw),
        side,
    }
}

/// The ends of an arrow with corners, each facing its nearest corner.
pub(super) fn ray_ends(
    from: Point,
    from_side: Side,
    to: Point,
    to_side: Side,
    vertices: &[Point],
    ctx: Option<&AnchorContext>,
) -> (Anchored, Anchored) {
    match ctx {
        Some(c) => (
            match c.source_anchor {
                Some(a) => pinned_end(c.source, a, c, End::From),
                None => ray_anchored_end(c.source, vertices[0], (from, from_side), c, End::From),
            },
            match c.target_anchor {
                Some(a) => pinned_end(c.target, a, c, End::To),
                None => ray_anchored_end(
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
    }
}

/// The side of `rect` an elbowed arrow leaves towards `toward`, and where on it: straight
/// across from `toward` when it's level with the box, so the line needs no jog.
pub(super) fn orthogonal_anchored_end(
    rect: Rect,
    toward: Point,
    fallback: (Point, Side),
    ctx: &AnchorContext,
    end: End,
) -> Anchored {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return Anchored {
            point: ctx.resolve(end, fallback.1, fallback.0),
            side: fallback.1,
        };
    }
    let center = rect.center();
    let in_x = toward.x >= rect.x && toward.x <= rect.right();
    let in_y = toward.y >= rect.y && toward.y <= rect.bottom();
    let (side, raw) = if in_x && !in_y {
        let side = if toward.y < rect.y {
            Side::Top
        } else {
            Side::Bottom
        };
        let y = if side == Side::Top {
            rect.y
        } else {
            rect.bottom()
        };
        (
            side,
            Point::new(side_coord(rect.x, rect.width, toward.x), y),
        )
    } else if in_y && !in_x {
        let side = if toward.x < rect.x {
            Side::Left
        } else {
            Side::Right
        };
        let x = if side == Side::Left {
            rect.x
        } else {
            rect.right()
        };
        (
            side,
            Point::new(x, side_coord(rect.y, rect.height, toward.y)),
        )
    } else if !in_x && !in_y {
        let (dx, dy) = (toward.x - center.x, toward.y - center.y);
        if dx.abs() / (rect.width / 2.0) >= dy.abs() / (rect.height / 2.0) {
            let side = if dx >= 0.0 { Side::Right } else { Side::Left };
            let x = if side == Side::Right {
                rect.right()
            } else {
                rect.x
            };
            (side, Point::new(x, round2(center.y)))
        } else {
            let side = if dy >= 0.0 { Side::Bottom } else { Side::Top };
            let y = if side == Side::Bottom {
                rect.bottom()
            } else {
                rect.y
            };
            (side, Point::new(round2(center.x), y))
        }
    } else {
        // Inside the box: leave by the nearest side.
        let across = |y| side_coord(rect.y, rect.height, y);
        let along = |x| side_coord(rect.x, rect.width, x);
        let mut sides = [
            (
                Side::Left,
                toward.x - rect.x,
                Point::new(rect.x, across(toward.y)),
            ),
            (
                Side::Right,
                rect.right() - toward.x,
                Point::new(rect.right(), across(toward.y)),
            ),
            (
                Side::Top,
                toward.y - rect.y,
                Point::new(along(toward.x), rect.y),
            ),
            (
                Side::Bottom,
                rect.bottom() - toward.y,
                Point::new(along(toward.x), rect.bottom()),
            ),
        ];
        sides.sort_by(|a, b| a.1.total_cmp(&b.1));
        (sides[0].0, sides[0].2)
    };
    Anchored {
        point: ctx.resolve(end, side, raw),
        side,
    }
}
