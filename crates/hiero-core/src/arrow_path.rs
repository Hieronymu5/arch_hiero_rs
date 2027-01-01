//! The shape of an arrow's line: straight, elbowed (bends at right angles, with rounded corners),
//! or curved (a smooth spline), through any corners (`vertices`) set by hand, as Structurizr's
//! relationship vertices are. A port of the prototype's `utils/arrow-path.ts`.

mod anchors;
mod curved;
mod elbow;
mod polyline;
mod self_loop;

pub use anchors::{
    ANCHOR_MARGIN, AnchorContext, ConnectionAnchor, EndResolver, anchor_point_on_rect,
    is_near_rect_perimeter, snap_anchor_on_rect,
};
pub use curved::split_cubic;
pub use elbow::{ELBOW_RADIUS, ELBOW_STUB, rounded_corner, rounded_orthogonal_path};
pub use polyline::{
    BEND_SNAP, VERTEX_MERGE_DISTANCE, constrain_elbow_vertex, distance_from_polyline,
    drop_overlapping_vertex, entry_into_polyline, fraction_along_polyline, point_along_polyline,
    polyline_length, position_along_polyline, prune_invalid_elbow_vertices, snap_vertex,
    tangent_along_polyline, vertex_insert_index, with_inserted_vertex, with_moved_vertex,
    without_vertex,
};

pub(crate) use elbow::strip_collinear;
pub use self_loop::{of_its_own_accord, self_loop};

use serde::{Deserialize, Serialize};

use crate::geometry::{Point, Rect, fmt_num, round2};
use crate::routing::Side;

use anchors::{pinned_ends, ray_ends};
use curved::{cubic_pieces, curved_geometry};
use elbow::{corner_pieces, elbow_geometry};
#[cfg(test)]
use polyline::corners_of;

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

/// Implements `DiagramType::HAS_ARROW_ROUTING`, `arrow_route`, and `with_arrow_route` for a
/// diagram type whose arrow struct has `routing`, `vertices`, `source_anchor`, and
/// `target_anchor` fields.
#[macro_export]
macro_rules! arrow_route_methods {
    ($arrow:path) => {
        const HAS_ARROW_ROUTING: bool = true;

        fn arrow_route(arrow: &$arrow) -> Option<$crate::arrow_path::ArrowRoute> {
            Some($crate::arrow_path::ArrowRoute {
                routing: arrow.routing,
                vertices: arrow.vertices.clone(),
                source_anchor: arrow.source_anchor,
                target_anchor: arrow.target_anchor,
            })
        }

        fn with_arrow_route(arrow: &$arrow, route: $crate::arrow_path::ArrowRoute) -> $arrow {
            $arrow {
                routing: route.routing,
                vertices: route.vertices,
                source_anchor: route.source_anchor,
                target_anchor: route.target_anchor,
                ..arrow.clone()
            }
        }
    };
}

/// An arrow's label that can be moved along its line: its text, caption, or tag, or a
/// conceptual arrow's transformation box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LabelPart {
    Label,
    Transformation,
}

/// Implements `DiagramType::label_position` and `with_label_position` for a diagram type whose
/// arrow struct has a `label_position` field, for its one label.
#[macro_export]
macro_rules! arrow_label_position_methods {
    ($arrow:path) => {
        fn label_position(arrow: &$arrow, part: $crate::arrow_path::LabelPart) -> Option<u8> {
            (part == $crate::arrow_path::LabelPart::Label).then_some(arrow.label_position)?
        }

        fn with_label_position(
            arrow: &$arrow,
            part: $crate::arrow_path::LabelPart,
            position: Option<u8>,
        ) -> $arrow {
            let mut arrow = arrow.clone();
            if part == $crate::arrow_path::LabelPart::Label {
                arrow.label_position = position;
            }
            arrow
        }
    };
}

/// Which end of an arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    From,
    To,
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
mod tests;
