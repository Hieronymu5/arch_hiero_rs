//! The shape of an arrow's line: straight, elbowed (bends at right angles, with rounded corners),
//! or curved (a smooth spline), through any corners (`vertices`) set by hand, as Structurizr's
//! relationship vertices are. A port of the prototype's `utils/arrow-path.ts`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::geometry::{Point, Rect, fmt_num, round2, snap_by};
use crate::routing::{Entry, Side};

/// How an arrow's line is shaped. Straight, the default, is left out of files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Routing {
    #[default]
    Straight,
    /// Bends at right angles, with rounded corners.
    Elbow,
    /// A smooth curve through its corners.
    Curved,
}

impl Routing {
    /// Every line style, in the order offered.
    pub const ALL: [Self; 3] = [Self::Straight, Self::Elbow, Self::Curved];

    /// Whether it's the default, so it's left out of files.
    #[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip_serializing_if passes a reference
    pub fn is_straight(&self) -> bool {
        *self == Self::Straight
    }

    /// Such as "Elbowed", as the properties panel offers it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Straight => "Straight",
            Self::Elbow => "Elbowed",
            Self::Curved => "Curved",
        }
    }

    /// Such as "elbow", as files and the MCP server name it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Straight => "straight",
            Self::Elbow => "elbow",
            Self::Curved => "curved",
        }
    }

    /// The routing named `key`, such as "elbow".
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.key() == key)
    }
}

/// An arrow's line style, its corners, and where its ends are pinned, as an arrow's properties
/// keep them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArrowRoute {
    pub routing: Routing,
    /// The corners the line passes through, in canvas pixels, in order from its start.
    pub vertices: Vec<Point>,
    /// Where its start was moved to on its element's border, if it was.
    pub source_anchor: Option<ConnectionAnchor>,
    /// Where its end was moved to on its element's border, if it was.
    pub target_anchor: Option<ConnectionAnchor>,
}

impl ArrowRoute {
    /// Whether it has corners or an end moved along a border, which Reset Route takes away.
    pub fn is_shaped(&self) -> bool {
        !self.vertices.is_empty() || self.source_anchor.is_some() || self.target_anchor.is_some()
    }

    /// Where `end` is pinned, if it is.
    pub fn anchor(&self, end: End) -> Option<ConnectionAnchor> {
        match end {
            End::From => self.source_anchor,
            End::To => self.target_anchor,
        }
    }

    /// This route with `end` pinned at `anchor`.
    #[must_use]
    pub fn with_anchor(mut self, end: End, anchor: ConnectionAnchor) -> Self {
        match end {
            End::From => self.source_anchor = Some(anchor),
            End::To => self.target_anchor = Some(anchor),
        }
        self
    }
}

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

/// The corner radius of an elbowed arrow.
pub const ELBOW_RADIUS: f64 = 6.0;

/// The shortest straight stretch an elbowed arrow runs out of or into an element.
pub const ELBOW_STUB: f64 = 20.0;

/// The grid a corner dragged with the pointer snaps to: half the grid.
pub const BEND_SNAP: f64 = 10.0;

/// How close a corner dropped on another one must be to be taken away.
pub const VERTEX_MERGE_DISTANCE: f64 = 6.0;

/// How many straight pieces each curve of a curved arrow is measured in, for hit-testing,
/// crossings, and bounds.
const CURVE_SAMPLES: usize = 18;

/// How far an elbowed arrow stays from the corners of a wide element's side.
const SIDE_EDGE_INSET: f64 = 10.0;

/// The width or height at or below which an elbowed arrow meets the middle of a side.
const CENTER_SNAP_SPAN: f64 = 64.0;

/// Which end of an arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    From,
    To,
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

    fn resolve(&self, end: End, side: Side, point: Point) -> Point {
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

/// An arrow's ends as routed without corners, and the elements it joins: what its corners are
/// placed against, to keep an elbowed arrow's corners on its line.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseRoute {
    pub from: Point,
    pub from_side: Side,
    pub to: Point,
    pub to_side: Side,
    pub context: Option<AnchorContext>,
}

impl BaseRoute {
    /// The arrow's geometry with `routing` and `vertices`.
    pub fn geometry(&self, routing: Routing, vertices: &[Point]) -> ArrowGeometry {
        build_arrow_geometry(
            self.from,
            self.from_side,
            self.to,
            self.to_side,
            routing,
            vertices,
            self.context.as_ref(),
        )
    }
}

/// An arrow as drawn, for bending it with the pointer: its line, and its ends as routed
/// without corners.
#[derive(Debug, Clone, PartialEq)]
pub struct Bendable {
    pub geometry: ArrowGeometry,
    pub base: BaseRoute,
}

impl Bendable {
    /// The arrow routed from `from`, on `from_side`, to `to`, on `to_side`, drawn as `route`
    /// says, its ends placed by `context`.
    pub fn new(
        (from, from_side): (Point, Side),
        (to, to_side): (Point, Side),
        context: Option<AnchorContext>,
        route: &ArrowRoute,
    ) -> Self {
        let base = BaseRoute {
            from,
            from_side,
            to,
            to_side,
            context: context.map(|c| c.pinned(route)),
        };
        Self {
            geometry: base.geometry(route.routing, &route.vertices),
            base,
        }
    }

    /// The line's geometry to draw it with, when it isn't a plain straight line.
    pub fn shown(&self) -> Option<ArrowGeometry> {
        (!self.geometry.is_plain()).then(|| self.geometry.clone())
    }
}

/// How a line is drawn, so its heads can be split off its ends.
#[derive(Debug, Clone, PartialEq)]
pub enum LineShape {
    /// Straight pieces between `points`, their corners rounded by up to `radius`.
    Corners { points: Vec<Point>, radius: f64 },
    /// Cubic curves from `start`, each to its last point through its two control points.
    Cubics {
        start: Point,
        spans: Vec<[Point; 3]>,
    },
}

/// Everything needed to draw, hit-test, decorate, bound, edit, and export an arrow.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrowGeometry {
    pub routing: Routing,
    pub from: Point,
    pub to: Point,
    pub from_side: Side,
    pub to_side: Side,
    /// The line as an SVG path's `d`.
    pub path: String,
    /// How the line is drawn.
    pub shape: LineShape,
    /// Points along the line from `from` to `to`: its corners, or points along its curves.
    pub polyline: Vec<Point>,
    /// For each piece `polyline[i]` to `polyline[i + 1]`, where a corner added on it goes in
    /// `vertices`: from 0, before the first, to `vertices.len()`, after the last.
    pub segment_spans: Vec<usize>,
    /// The corners set by hand, shown as dots to drag while the arrow is selected.
    pub vertices: Vec<Point>,
    /// The corners an elbowed arrow bends at, between its ends; none for other arrows.
    pub elbow_bends: Vec<Point>,
    /// Half way along the line.
    pub midpoint: Point,
    /// A point the line heads towards as it leaves `from`, which the text and icons beside its
    /// start line up with.
    pub start_toward: Point,
    /// The box the line fits in.
    pub bounds: Rect,
    /// Whether an end was moved along its element's border, so even a straight line without
    /// corners is drawn from its geometry.
    pub pinned: bool,
}

/// An arrow's line ready to draw with heads: the path, and the short straight pieces at its
/// ends that carry the heads, each from where it leaves the path to its tip.
#[derive(Debug, Clone, PartialEq)]
pub struct LinePieces {
    /// The SVG path between the heads; empty when the heads meet.
    pub path: String,
    pub start_head: Option<(Point, Point)>,
    pub end_head: Option<(Point, Point)>,
}

impl ArrowGeometry {
    /// The line split for drawing: a head `head` long at its end, if `head` is more than
    /// nothing, and at its start too with `both`. The heads' pieces are straight, so a head
    /// points along the line where it ends.
    pub fn pieces(&self, head: f64, both: bool) -> LinePieces {
        if head <= 0.0 {
            return LinePieces {
                path: self.path.clone(),
                start_head: None,
                end_head: None,
            };
        }
        match &self.shape {
            LineShape::Corners { points, .. } if points.len() < 3 => {
                let (a, b) = (points[0], points[points.len() - 1]);
                if both {
                    let middle = Point::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y));
                    LinePieces {
                        path: String::new(),
                        start_head: Some((middle, a)),
                        end_head: Some((middle, b)),
                    }
                } else {
                    LinePieces {
                        path: String::new(),
                        start_head: None,
                        end_head: Some((a, b)),
                    }
                }
            }
            LineShape::Corners { points, radius } => corner_pieces(points, *radius, both),
            LineShape::Cubics { start, spans } => cubic_pieces(*start, spans, head, both),
        }
    }

    /// Whether the arrow is drawn as a plain straight line, as arrows were before they had
    /// corners or other styles.
    pub fn is_plain(&self) -> bool {
        self.routing == Routing::Straight && self.vertices.is_empty() && !self.pinned
    }

    /// The points to give draw.io as the arrow's waypoints: an elbowed arrow's bends, or the
    /// corners set by hand.
    pub fn export_waypoints(&self) -> &[Point] {
        if self.routing == Routing::Elbow {
            &self.elbow_bends
        } else {
            &self.vertices
        }
    }
}

/// The outward direction of a side.
pub fn side_normal(side: Side) -> Point {
    match side {
        Side::Right => Point::new(1.0, 0.0),
        Side::Left => Point::new(-1.0, 0.0),
        Side::Bottom => Point::new(0.0, 1.0),
        Side::Top => Point::new(0.0, -1.0),
    }
}

/// The arrow from `from`, leaving `from_side`, to `to`, entering `to_side`, drawn with
/// `routing` through `vertices`. Given `context`, an arrow with corners meets each element on
/// the side facing its nearest corner.
pub fn build_arrow_geometry(
    from: Point,
    from_side: Side,
    to: Point,
    to_side: Side,
    routing: Routing,
    vertices: &[Point],
    context: Option<&AnchorContext>,
) -> ArrowGeometry {
    let mut geometry = match routing {
        Routing::Elbow => elbow_geometry(from, from_side, to, to_side, vertices, context),
        Routing::Curved => curved_geometry(from, from_side, to, to_side, vertices, context),
        Routing::Straight => straight_geometry(from, from_side, to, to_side, vertices, context),
    };
    geometry.pinned = context.is_some_and(AnchorContext::is_pinned);
    geometry
}

// Where the ends go

const fn is_horizontal(side: Side) -> bool {
    side.is_vertical()
}

fn side_coord(start: f64, span: f64, desired: f64) -> f64 {
    if span <= CENTER_SNAP_SPAN {
        return round2(start + span / 2.0);
    }
    round2(desired.clamp(start + SIDE_EDGE_INSET, start + span - SIDE_EDGE_INSET))
}

struct Anchored {
    point: Point,
    side: Side,
}

/// Where an end pinned at `anchor` on `rect` is drawn.
fn pinned_end(rect: Rect, anchor: ConnectionAnchor, ctx: &AnchorContext, end: End) -> Anchored {
    let (point, side) = anchor_point_on_rect(rect, anchor);
    Anchored {
        point: ctx.resolve(end, side, point),
        side,
    }
}

/// The ends of an arrow without corners when one or both are pinned: each pinned one where
/// it was put, and an unpinned one `fallback` as routed, or, when `aim` says so, where the
/// line from its element's centre towards the pinned end leaves it, as a straight line's does.
fn pinned_ends(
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
fn ray_anchored_end(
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

/// The side of `rect` an elbowed arrow leaves towards `toward`, and where on it: straight
/// across from `toward` when it's level with the box, so the line needs no jog.
fn orthogonal_anchored_end(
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

// Straight

fn straight_geometry(
    from: Point,
    from_side: Side,
    to: Point,
    to_side: Side,
    vertices: &[Point],
    ctx: Option<&AnchorContext>,
) -> ArrowGeometry {
    if vertices.is_empty() {
        if let Some(c) = ctx.filter(|c| c.is_pinned()) {
            let (start, end) = pinned_ends((from, from_side), (to, to_side), c, true);
            return plain_line(
                Routing::Straight,
                start.point,
                start.side,
                end.point,
                end.side,
            );
        }
        return plain_line(Routing::Straight, from, from_side, to, to_side);
    }
    let (start, end) = ray_ends(from, from_side, to, to_side, vertices, ctx);
    let mut polyline = vec![start.point];
    polyline.extend_from_slice(vertices);
    polyline.push(end.point);
    let path = polyline_path(&polyline);
    let segment_spans = (0..polyline.len() - 1).collect();
    ArrowGeometry {
        pinned: false,
        routing: Routing::Straight,
        from: start.point,
        to: end.point,
        from_side: start.side,
        to_side: end.side,
        path,
        shape: LineShape::Corners {
            points: polyline.clone(),
            radius: 0.0,
        },
        midpoint: point_along_polyline(&polyline, 0.5),
        start_toward: vertices[0],
        bounds: bounds_of_points(&polyline),
        polyline,
        segment_spans,
        vertices: vertices.to_vec(),
        elbow_bends: Vec::new(),
    }
}

/// The ends of an arrow with corners, each facing its nearest corner.
fn ray_ends(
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

/// A plain straight line from `from` to `to`, for an arrow drawn without its geometry.
pub fn straight_line(from: Point, to: Point) -> ArrowGeometry {
    plain_line(Routing::Straight, from, Side::Right, to, Side::Left)
}

/// A straight line from `from` to `to`.
fn plain_line(
    routing: Routing,
    from: Point,
    from_side: Side,
    to: Point,
    to_side: Side,
) -> ArrowGeometry {
    ArrowGeometry {
        pinned: false,
        routing,
        from,
        to,
        from_side,
        to_side,
        path: polyline_path(&[from, to]),
        shape: LineShape::Corners {
            points: vec![from, to],
            radius: 0.0,
        },
        polyline: vec![from, to],
        segment_spans: vec![0],
        vertices: Vec::new(),
        elbow_bends: Vec::new(),
        midpoint: Point::new(
            round2(f64::midpoint(from.x, to.x)),
            round2(f64::midpoint(from.y, to.y)),
        ),
        start_toward: to,
        bounds: bounds_of_points(&[from, to]),
    }
}

fn num(value: f64) -> String {
    fmt_num(round2(value))
}

fn polyline_path(points: &[Point]) -> String {
    let mut d = String::new();
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            d.push(' ');
        }
        d.push(if i == 0 { 'M' } else { 'L' });
        d.push_str(&format!("{} {}", num(p.x), num(p.y)));
    }
    d
}

// Elbowed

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
fn corner_pieces(points: &[Point], radius: f64, both: bool) -> LinePieces {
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

/// How long the cubic from `p0` through `c1` and `c2` to `p3` is, near enough.
fn cubic_length(p0: Point, c1: Point, c2: Point, p3: Point) -> f64 {
    let samples: Vec<Point> = (0..=CURVE_SAMPLES)
        .map(|s| cubic_at(p0, c1, c2, p3, s as f64 / CURVE_SAMPLES as f64))
        .collect();
    polyline_length(&samples)
}

/// Cubics from `start` with a straight piece `head` long split off the end to carry its head,
/// and off the start too with `both`.
fn cubic_pieces(start: Point, spans: &[[Point; 3]], head: f64, both: bool) -> LinePieces {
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

fn rounded(p: Point) -> Point {
    Point::new(round2(p.x), round2(p.y))
}

fn same_x(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 0.5
}

fn same_y(a: Point, b: Point) -> bool {
    (a.y - b.y).abs() < 0.5
}

fn collinear(a: Point, b: Point, c: Point) -> bool {
    (same_x(a, b) && same_x(b, c)) || (same_y(a, b) && same_y(b, c))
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

/// `points` without corners in a straight run, so the rounded path doesn't turn back on itself.
fn strip_collinear(points: &[Point]) -> Vec<Point> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut out = vec![points[0]];
    for i in 1..points.len() - 1 {
        if !collinear(out[out.len() - 1], points[i], points[i + 1]) {
            out.push(points[i]);
        }
    }
    out.push(points[points.len() - 1]);
    out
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

fn elbow_geometry(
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
        let points = if same_x(a, b) || same_y(a, b) {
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

// Curved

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

fn curved_geometry(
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

fn corners_of(geom: &ArrowGeometry) -> Vec<Point> {
    let mut corners = vec![geom.from];
    corners.extend_from_slice(&geom.elbow_bends);
    corners.push(geom.to);
    corners
}

fn strictly_inside(rect: Rect, p: Point) -> bool {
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

fn bounds_of_points(points: &[Point]) -> Rect {
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    Rect::new(
        round2(min_x),
        round2(min_y),
        round2(max_x - min_x),
        round2(max_y - min_y),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    const SOURCE: Rect = Rect::new(80.0, 70.0, 120.0, 60.0);
    const TARGET: Rect = Rect::new(400.0, 170.0, 120.0, 60.0);

    #[test]
    fn an_anchor_names_a_point_along_a_side() {
        let at = |side, offset| anchor_point_on_rect(SOURCE, ConnectionAnchor { side, offset }).0;
        assert_eq!(at(Side::Top, 0.25), Point::new(110.0, 70.0));
        assert_eq!(at(Side::Bottom, 1.0), Point::new(200.0, 130.0));
        assert_eq!(at(Side::Left, 0.5), Point::new(80.0, 100.0));
        assert_eq!(
            at(Side::Right, 2.0),
            Point::new(200.0, 130.0),
            "kept on the side"
        );
    }

    #[test]
    fn a_dragged_end_snaps_along_the_nearest_side() {
        let snap = |x, y| snap_anchor_on_rect(SOURCE, Point::new(x, y), BEND_SNAP);
        // Near the middle of the top, it's on the middle.
        assert_eq!(
            snap(144.0, 60.0),
            ConnectionAnchor {
                side: Side::Top,
                offset: 0.5
            }
        );
        // Elsewhere, on the half grid along the side: 33 px along the right side is 30.
        assert_eq!(
            snap(230.0, 103.0),
            ConnectionAnchor {
                side: Side::Right,
                offset: 0.5
            }
        );
        assert_eq!(
            snap(195.0, 140.0),
            ConnectionAnchor {
                side: Side::Bottom,
                offset: 0.917
            }
        );
        // Clear of the corners: 8 px from them, then on the half grid.
        assert_eq!(
            snap(70.0, 75.0),
            ConnectionAnchor {
                side: Side::Left,
                offset: 0.167
            }
        );
        assert_eq!(
            snap_anchor_on_rect(SOURCE, Point::new(70.0, 75.0), 0.0),
            ConnectionAnchor {
                side: Side::Left,
                offset: 0.133
            }
        );
        assert!(is_near_rect_perimeter(
            SOURCE,
            Point::new(56.0, 70.0),
            ANCHOR_MARGIN
        ));
        assert!(!is_near_rect_perimeter(
            SOURCE,
            Point::new(55.0, 70.0),
            ANCHOR_MARGIN
        ));
    }

    #[test]
    fn a_pinned_end_is_where_it_was_put_and_the_other_aims_at_it() {
        let base = BaseRoute {
            from: Point::new(200.0, 100.0),
            from_side: Side::Right,
            to: Point::new(400.0, 200.0),
            to_side: Side::Left,
            context: Some(AnchorContext::new(SOURCE, TARGET).pinned(&ArrowRoute {
                target_anchor: Some(ConnectionAnchor {
                    side: Side::Top,
                    offset: 0.5,
                }),
                ..ArrowRoute::default()
            })),
        };
        let straight = base.geometry(Routing::Straight, &[]);
        assert!(!straight.is_plain(), "drawn from its geometry");
        assert_eq!(straight.to, Point::new(460.0, 170.0));
        assert_eq!(straight.to_side, Side::Top);
        // The start leaves the source on the line from its centre to the pinned end.
        assert_eq!(straight.from_side, Side::Right);
        assert_eq!(straight.from.x, 200.0);
        assert!(straight.from.y > 100.0 && straight.from.y < 130.0);
        // An elbowed line runs into the top, keeping its start as routed.
        let elbow = base.geometry(Routing::Elbow, &[]);
        assert_eq!(elbow.from, Point::new(200.0, 100.0));
        assert_eq!(elbow.to, Point::new(460.0, 170.0));
        assert_eq!(elbow.to_side, Side::Top);
        // With corners, too.
        let bent = base.geometry(Routing::Straight, &[Point::new(300.0, 40.0)]);
        assert_eq!(bent.to, Point::new(460.0, 170.0));
        // Unpinned, it's a plain line.
        let plain = BaseRoute {
            context: Some(AnchorContext::new(SOURCE, TARGET)),
            ..base
        };
        assert!(plain.geometry(Routing::Straight, &[]).is_plain());
    }

    #[test]
    fn anchors_are_kept_in_files_by_side_and_offset() {
        let anchor = ConnectionAnchor {
            side: Side::Bottom,
            offset: 0.25,
        };
        let json = serde_json::to_value(anchor).unwrap();
        assert_eq!(json, serde_json::json!({"side": "bottom", "offset": 0.25}));
        assert_eq!(
            serde_json::from_value::<ConnectionAnchor>(json).unwrap(),
            anchor
        );
    }

    fn ctx() -> AnchorContext {
        AnchorContext::new(SOURCE, TARGET)
    }

    fn geom(routing: Routing, vertices: &[Point], ctx: Option<&AnchorContext>) -> ArrowGeometry {
        build_arrow_geometry(
            p(200.0, 100.0),
            Side::Right,
            p(400.0, 200.0),
            Side::Left,
            routing,
            vertices,
            ctx,
        )
    }

    fn base(ctx: AnchorContext) -> BaseRoute {
        BaseRoute {
            from: p(200.0, 100.0),
            from_side: Side::Right,
            to: p(400.0, 200.0),
            to_side: Side::Left,
            context: Some(ctx),
        }
    }

    #[test]
    fn a_straight_arrow_with_no_corners_is_one_line() {
        let g = geom(Routing::Straight, &[], None);
        assert_eq!(g.path, "M200 100 L400 200");
        assert_eq!(g.polyline, [p(200.0, 100.0), p(400.0, 200.0)]);
        assert!(g.vertices.is_empty());
        assert_eq!(g.midpoint, p(300.0, 150.0));
        assert!(g.is_plain());
    }

    #[test]
    fn a_straight_arrow_with_corners_meets_each_element_facing_its_nearest_corner() {
        let (v1, v2) = (p(140.0, 240.0), p(460.0, 290.0));
        let g = geom(Routing::Straight, &[v1, v2], Some(&ctx()));
        assert_eq!(g.from_side, Side::Bottom);
        assert_eq!(g.from, p(140.0, 130.0));
        assert_eq!(g.to_side, Side::Bottom);
        assert_eq!(g.to, p(460.0, 230.0));
        assert_eq!(g.polyline, [p(140.0, 130.0), v1, v2, p(460.0, 230.0)]);
        assert_eq!(g.path, "M140 130 L140 240 L460 290 L460 230");
        assert_eq!(g.export_waypoints(), [v1, v2]);
    }

    #[test]
    fn the_ends_follow_the_shape_of_what_they_meet() {
        let diamond = Rect::new(100.0, 100.0, 120.0, 80.0);
        let boxed = Rect::new(360.0, 110.0, 120.0, 60.0);
        let ctx = AnchorContext::new(diamond, boxed).resolving(move |end, side, point| {
            if end != End::From {
                return point;
            }
            match side {
                Side::Top => p(diamond.center().x, diamond.y),
                Side::Right => p(diamond.right(), diamond.center().y),
                Side::Bottom => p(diamond.center().x, diamond.bottom()),
                Side::Left => p(diamond.x, diamond.center().y),
            }
        });
        let g = build_arrow_geometry(
            p(220.0, 140.0),
            Side::Right,
            p(360.0, 140.0),
            Side::Left,
            Routing::Curved,
            &[p(160.0, 260.0)],
            Some(&ctx),
        );
        assert_eq!(g.from_side, Side::Bottom);
        assert_eq!(g.from, p(160.0, 180.0));
    }

    #[test]
    fn an_elbowed_arrow_with_no_corners_bends_half_way() {
        let g = geom(Routing::Elbow, &[], Some(&ctx()));
        assert_eq!(g.elbow_bends, [p(300.0, 100.0), p(300.0, 200.0)]);
        assert!(g.path.contains("Q300 100"));
        assert!(g.path.contains("Q300 200"));
    }

    #[test]
    fn an_elbowed_arrow_turns_once_at_one_corner() {
        let corner = p(460.0, 100.0);
        let g = geom(Routing::Elbow, &[corner], Some(&ctx()));
        assert_eq!(g.from, p(200.0, 100.0));
        assert_eq!(g.to, p(460.0, 170.0));
        assert_eq!(g.elbow_bends, [corner]);
        assert!(g.path.contains("Q460 100"));
    }

    #[test]
    fn an_elbowed_arrow_runs_only_across_and_down_through_its_corners() {
        let (v1, v2) = (p(280.0, 40.0), p(520.0, 40.0));
        let g = geom(Routing::Elbow, &[v1, v2], Some(&ctx()));
        for w in g.polyline.windows(2) {
            assert!(same_x(w[0], w[1]) || same_y(w[0], w[1]), "{w:?}");
        }
        assert_eq!(g.vertices, [v1, v2]);
    }

    #[test]
    fn a_curved_arrow_passes_through_each_corner() {
        let (v1, v2) = (p(260.0, 40.0), p(350.0, 260.0));
        let g = geom(Routing::Curved, &[v1, v2], Some(&ctx()));
        assert_eq!(g.path.matches('C').count(), 3);
        assert!(g.polyline.iter().any(|q| q.distance(v1) < 0.5));
        assert!(g.polyline.iter().any(|q| q.distance(v2) < 0.5));
        assert_eq!(g.export_waypoints(), [v1, v2]);
    }

    #[test]
    fn a_curved_arrow_between_level_ends_is_straight() {
        let g = build_arrow_geometry(
            p(200.0, 100.0),
            Side::Right,
            p(400.0, 100.0),
            Side::Left,
            Routing::Curved,
            &[],
            None,
        );
        assert_eq!(g.path, "M200 100 L400 100");
    }

    #[test]
    fn a_corner_added_goes_between_those_either_side_of_where_it_was_pressed() {
        let g = geom(Routing::Straight, &[p(250.0, 100.0), p(350.0, 200.0)], None);
        assert_eq!(vertex_insert_index(&g, p(225.0, 102.0)), 0);
        assert_eq!(vertex_insert_index(&g, p(300.0, 150.0)), 1);
        assert_eq!(vertex_insert_index(&g, p(380.0, 202.0)), 2);
    }

    #[test]
    fn corners_are_added_moved_snapped_and_taken_away() {
        assert_eq!(snap_vertex(p(104.0, 196.0), BEND_SNAP), p(100.0, 200.0));
        let added = with_inserted_vertex(&[], 0, p(100.0, 100.0));
        assert_eq!(added, [p(100.0, 100.0)]);
        let second = with_inserted_vertex(&added, 1, p(200.0, 100.0));
        assert_eq!(second, [p(100.0, 100.0), p(200.0, 100.0)]);
        let moved = with_moved_vertex(&second, 0, p(120.0, 140.0));
        assert_eq!(moved[0], p(120.0, 140.0));
        let after_one = without_vertex(&moved, 0);
        assert_eq!(after_one, [p(200.0, 100.0)]);
        assert!(without_vertex(&after_one, 0).is_empty());
    }

    #[test]
    fn a_corner_dropped_on_another_is_taken_away() {
        let stacked = [p(100.0, 100.0), p(200.0, 100.0), p(200.0, 100.0)];
        assert_eq!(
            drop_overlapping_vertex(&stacked, 2),
            (vec![p(100.0, 100.0), p(200.0, 100.0)], true)
        );
        assert_eq!(
            drop_overlapping_vertex(&[p(202.0, 98.0), p(200.0, 100.0)], 1),
            (vec![p(202.0, 98.0)], true)
        );
        assert_eq!(
            drop_overlapping_vertex(&[p(200.0, 100.0), p(210.0, 100.0)], 1),
            (vec![p(200.0, 100.0), p(210.0, 100.0)], false)
        );
    }

    #[test]
    fn an_elbowed_arrows_corners_stay_on_its_line() {
        let base = base(ctx());
        // Pulled into the source, it goes back onto the line.
        let inside = constrain_elbow_vertex(
            &base,
            &[p(300.0, 150.0)],
            0,
            false,
            p(140.0, 100.0),
            BEND_SNAP,
        );
        assert_eq!(inside, p(200.0, 100.0));

        // Pulled past where the line doubles back, it stays on the line.
        let spike = constrain_elbow_vertex(
            &base,
            &[p(280.0, 40.0), p(460.0, 40.0)],
            1,
            false,
            p(540.0, 40.0),
            BEND_SNAP,
        );
        let g = base.geometry(Routing::Elbow, &[p(280.0, 40.0), spike]);
        assert!(
            corners_of(&g).iter().any(|q| q.distance(spike) < 1.0)
                || g.polyline.iter().any(|q| q.distance(spike) < 1.0)
        );

        // Above two boxes side by side, the line goes over the top through the corner.
        let level = Rect::new(400.0, 70.0, 120.0, 60.0);
        let aligned = BaseRoute {
            from: p(200.0, 100.0),
            from_side: Side::Right,
            to: p(400.0, 100.0),
            to_side: Side::Left,
            context: Some(AnchorContext::new(SOURCE, level)),
        };
        let over = constrain_elbow_vertex(&aligned, &[], 0, true, p(300.0, 40.0), BEND_SNAP);
        assert_eq!(over, p(300.0, 40.0));
        let g = aligned.geometry(Routing::Elbow, &[over]);
        assert_eq!(g.from_side, Side::Top);
        assert_eq!(g.to_side, Side::Top);
        assert_eq!(g.elbow_bends, [p(140.0, 40.0), p(460.0, 40.0)]);
    }

    #[test]
    fn changing_to_elbowed_drops_corners_off_its_line() {
        let base = base(ctx());
        let pruned = prune_invalid_elbow_vertices(
            &base,
            &[p(140.0, 100.0), p(200.0, 100.0), p(300.0, 150.0)],
        );
        assert_eq!(pruned, [p(300.0, 150.0)]);
        assert!(prune_invalid_elbow_vertices(&base, &[p(140.0, 100.0)]).is_empty());
        assert_eq!(
            prune_invalid_elbow_vertices(&base, &[p(460.0, 100.0)]),
            [p(460.0, 100.0)]
        );
    }

    #[test]
    fn corners_are_rounded_by_no_more_than_half_of_either_piece() {
        let path = rounded_orthogonal_path(&[p(0.0, 0.0), p(8.0, 0.0), p(8.0, 100.0)], 6.0);
        assert_eq!(path, "M0 0 L4 0 Q8 0 8 4 L8 100");
    }

    #[test]
    fn finds_where_a_line_with_corners_enters_a_box() {
        let entry = entry_into_polyline(
            &[p(0.0, 50.0), p(100.0, 50.0), p(100.0, 200.0)],
            Rect::new(60.0, 100.0, 80.0, 80.0),
        )
        .unwrap();
        assert_eq!(entry.side, Side::Top);
        assert_eq!(entry.point, p(100.0, 100.0));
    }

    #[test]
    fn an_elbowed_arrows_heads_are_split_off_its_straight_ends() {
        let g = geom(Routing::Elbow, &[], Some(&ctx()));
        let pieces = g.pieces(12.0, false);
        assert_eq!(pieces.end_head, Some((p(306.0, 200.0), p(400.0, 200.0))));
        assert_eq!(pieces.start_head, None);
        assert_eq!(
            pieces.path,
            "M200 100 L294 100 Q300 100 300 106 L300 194 Q300 200 306 200"
        );
        let both = g.pieces(12.0, true);
        assert_eq!(both.start_head, Some((p(294.0, 100.0), p(200.0, 100.0))));
        assert!(both.path.starts_with("M294 100 Q300 100"));
    }

    #[test]
    fn a_curved_arrows_head_is_split_off_its_last_curve() {
        let g = geom(Routing::Curved, &[p(260.0, 40.0)], Some(&ctx()));
        let pieces = g.pieces(12.0, true);
        let (from, tip) = pieces.end_head.unwrap();
        assert_eq!(tip, g.to);
        assert!((from.distance(tip) - 12.0).abs() < 3.0, "{from:?}");
        let (from, tip) = pieces.start_head.unwrap();
        assert_eq!(tip, g.from);
        assert!((from.distance(tip) - 12.0).abs() < 3.0, "{from:?}");
        assert_eq!(pieces.path.matches('C').count(), 2);
    }

    #[test]
    fn routing_is_left_out_of_files_when_straight() {
        assert_eq!(serde_json::to_string(&Routing::Elbow).unwrap(), "\"elbow\"");
        assert_eq!(Routing::from_key("curved"), Some(Routing::Curved));
        assert!(Routing::default().is_straight());
    }
}
