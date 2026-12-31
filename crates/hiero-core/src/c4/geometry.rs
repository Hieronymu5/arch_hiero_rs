//! Geometry and edge-intersection calculations for C4 shapes.

use super::{
    BOUNDARY_ICON_SIZE, BROWSER_BAR, BUCKET_BOTTOM_RY, BUCKET_TAPER, C4Shape, CYLINDER_RY,
    FIGURE_ICON_SIZE, FOLDER_TAB_HEIGHT, FOLDER_TAB_MAX_WIDTH, ICON_GAP, ICON_SIZE,
    MOBILE_FRAME_END, MOBILE_FRAME_SIDE, PADDING_X, PERSON_CIRCLE_RADIUS, PERSON_FIGURE_TOP,
    PERSON_TEXT_GAP, TERMINAL_TOP, actor,
};
use crate::draw_style::{LINK_MARK_GAP, LINK_MARK_INSET, LINK_MARK_SIZE, link_mark_corner};
use crate::geometry::{Point, Rect, round2};
use crate::routing::Side;

/// Where a person's shoulders meet their circle, left then right, for a person whose circle
/// is centred on `center`.
pub(super) fn shoulder_corners(center: Point) -> (Point, Point) {
    let r = PERSON_CIRCLE_RADIUS;
    let shoulders_r = actor::WIDTH / 2.0 - 4.0;
    // The shoulders are a half circle on the figure's bottom.
    let d = PERSON_FIGURE_TOP + actor::HEIGHT - 1.0 - r;
    let a = (d * d + r * r - shoulders_r * shoulders_r) / (2.0 * d);
    let h = (r * r - a * a).max(0.0).sqrt();
    (
        Point::new(center.x - h, center.y + a),
        Point::new(center.x + h, center.y + a),
    )
}

/// Where an arrow at `point` on the top of a person in `rect` ends: on their circle, centred
/// on the box's top edge and standing above it, or on the top of their box either side of it.
pub fn person_top_point(rect: Rect, point: Point) -> Point {
    let r = PERSON_CIRCLE_RADIUS;
    let dx = point.x - (rect.x + rect.width / 2.0);
    let y = if dx.abs() < r {
        rect.y - (r * r - dx * dx).sqrt()
    } else {
        rect.y
    };
    Point::new(point.x, round2(y))
}

impl C4Shape {
    /// Where the mark that says an element drawn in `rect` opens a diagram goes (its top-left
    /// corner): outside what's drawn across the top or right of the shapes that would cover
    /// it, and just inside the top-right corner of the rest.
    pub fn link_mark_at(self, rect: Rect) -> Point {
        let above = |top: f64| {
            Point::new(
                rect.right() - LINK_MARK_INSET - LINK_MARK_SIZE,
                top - LINK_MARK_GAP - LINK_MARK_SIZE,
            )
        };
        match self {
            // Above the browser's bar, and level with the folder's tab, above its body.
            Self::Browser => above(rect.y),
            Self::Folder => above(rect.y + FOLDER_TAB_HEIGHT),
            // Right of the pipe's curved end.
            Self::Pipe => Point::new(rect.right() + LINK_MARK_GAP, rect.y + LINK_MARK_INSET),
            // Above and right of the top's ellipse.
            Self::Cylinder | Self::Bucket => Point::new(
                rect.right() + LINK_MARK_GAP - LINK_MARK_SIZE / 2.0,
                rect.y - LINK_MARK_SIZE + LINK_MARK_GAP / 2.0,
            ),
            _ => link_mark_corner(rect),
        }
    }

    /// The part of `rect` its text is centred in, clear of what's drawn at its top and bottom.
    /// A person's text starts under the half of their circle in their box.
    pub fn text_area(self, rect: Rect) -> Rect {
        let (top, bottom, inset) = match self {
            Self::Person | Self::Robot => (PERSON_CIRCLE_RADIUS + PERSON_TEXT_GAP - 4.0, 0.0, 0.0),
            Self::Box | Self::Square | Self::Component | Self::Boundary => (0.0, 0.0, 0.0),
            Self::Browser | Self::Window => (BROWSER_BAR, 0.0, 0.0),
            Self::Shell => (BROWSER_BAR + TERMINAL_TOP - 4.0, 0.0, 0.0),
            Self::Ellipse => (rect.height * 0.12, rect.height * 0.12, rect.width * 0.12),
            Self::Diamond => (
                rect.height / 4.0,
                rect.height / 4.0,
                rect.width / 4.0 - PADDING_X,
            ),
            Self::MobilePortrait => (MOBILE_FRAME_END, MOBILE_FRAME_END, MOBILE_FRAME_SIDE),
            Self::MobileLandscape => (MOBILE_FRAME_SIDE, MOBILE_FRAME_SIDE, MOBILE_FRAME_END),
            Self::Circle => {
                // The square inside the circle.
                let side = rect.width.min(rect.height) / std::f64::consts::SQRT_2;
                return Rect::new(
                    rect.x + (rect.width - side) / 2.0,
                    rect.y + (rect.height - side) / 2.0,
                    side,
                    side,
                );
            }
            Self::Folder => (FOLDER_TAB_HEIGHT, 0.0, 0.0),
            Self::Terminal => (TERMINAL_TOP, 0.0, 0.0),
            Self::Cylinder => (CYLINDER_RY * 2.0, CYLINDER_RY, 0.0),
            Self::Pipe => return pipe_text_area(rect),
            // Half the point, as the text sits across the hexagon's widest part.
            Self::Hexagon => (0.0, 0.0, hexagon_point(rect) / 2.0),
            Self::Bucket => (
                CYLINDER_RY * 2.0,
                BUCKET_BOTTOM_RY,
                rect.width * BUCKET_TAPER,
            ),
        };
        // A hexagon's slants keep its text off its outline, so it needs little padding.
        let padding = if self == Self::Hexagon {
            4.0
        } else {
            PADDING_X
        };
        Rect::new(
            rect.x + padding + inset,
            rect.y + top + 4.0,
            (rect.width - (padding + inset) * 2.0).max(0.0),
            (rect.height - top - bottom - 8.0).max(0.0),
        )
    }

    /// Whether it has a circle on its top edge with a figure in it, a person's or a robot's,
    /// which an icon takes the place of.
    pub const fn has_figure_circle(self) -> bool {
        matches!(self, Self::Person | Self::Robot)
    }

    /// Where its text goes, inside it: under its icon, when it has one, but for a boundary,
    /// whose icon is in a corner of its own, and a person or a robot, whose icon is in their
    /// circle.
    pub fn text_area_with_icon(self, rect: Rect, icon: bool) -> Rect {
        let area = self.text_area(rect);
        if !icon || self == Self::Boundary || self.has_figure_circle() {
            return area;
        }
        let room = ICON_SIZE + ICON_GAP;
        Rect::new(
            area.x,
            area.y + room,
            area.width,
            (area.height - room).max(0.0),
        )
    }

    /// Where it draws an icon: in a person's or a robot's circle, in place of their figure; in
    /// a boundary's top-left corner; or else centred at the top of its text's area.
    pub fn icon_rect(self, rect: Rect) -> Rect {
        if self == Self::Boundary {
            return Rect::new(
                rect.x + 8.0,
                rect.y + 8.0,
                BOUNDARY_ICON_SIZE,
                BOUNDARY_ICON_SIZE,
            );
        }
        if self.has_figure_circle() {
            let center = Point::new(rect.x + rect.width / 2.0, rect.y);
            return Rect::new(
                center.x - FIGURE_ICON_SIZE / 2.0,
                center.y - FIGURE_ICON_SIZE / 2.0,
                FIGURE_ICON_SIZE,
                FIGURE_ICON_SIZE,
            );
        }
        let area = self.text_area(rect);
        Rect::new(
            area.x + area.width / 2.0 - ICON_SIZE / 2.0,
            area.y,
            ICON_SIZE,
            ICON_SIZE,
        )
    }
}

/// Where an arrow ending at `point`, on `side` of an element of `shape` filling `rect`, meets
/// an ellipse's, a circle's, or a diamond's outline: moved straight in, keeping its place along
/// the side, as far as the outline's middle at most. Other shapes leave it as it is.
pub fn curved_edge_point(shape: C4Shape, rect: Rect, side: Side, point: Point) -> Point {
    let (rx, ry, diamond) = match shape {
        C4Shape::Ellipse => (rect.width / 2.0, rect.height / 2.0, false),
        C4Shape::Circle => {
            let r = rect.width.min(rect.height) / 2.0;
            (r, r, false)
        }
        C4Shape::Diamond => (rect.width / 2.0, rect.height / 2.0, true),
        _ => return point,
    };
    if rx <= 0.0 || ry <= 0.0 {
        return point;
    }
    let (cx, cy) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    // How far out from the centre the outline is, across, at a fraction `t` of the way along.
    let reach = |t: f64| {
        let along = t.abs().min(1.0);
        if diamond {
            1.0 - along
        } else {
            (1.0 - along * along).sqrt()
        }
    };
    match side {
        Side::Left | Side::Right => {
            let out = rx * reach((point.y - cy) / ry);
            let x = if side == Side::Left {
                cx - out
            } else {
                cx + out
            };
            Point::new(round2(x), point.y)
        }
        Side::Top | Side::Bottom => {
            let out = ry * reach((point.x - cx) / rx);
            let y = if side == Side::Top {
                cy - out
            } else {
                cy + out
            };
            Point::new(point.x, round2(y))
        }
    }
}

/// How wide the ellipse at each end of a pipe is, at most: half its width.
pub const PIPE_RX: f64 = 14.0;

/// Half the width of the ellipses at a pipe's ends.
pub fn pipe_rx(rect: Rect) -> f64 {
    PIPE_RX.min(rect.width / 4.0).max(0.0)
}

/// A pipe's text sits between its left end's ellipse and its right end's curve.
pub(super) fn pipe_text_area(rect: Rect) -> Rect {
    let rx = pipe_rx(rect);
    Rect::new(
        rect.x + rx * 2.0 + 4.0,
        rect.y + 4.0,
        (rect.width - rx * 3.0 - 8.0).max(0.0),
        (rect.height - 8.0).max(0.0),
    )
}

/// How far in from `edge` an ellipse `rx` wide and `ry` tall, centred `rx` in, is at `offset`
/// from its middle across it.
fn ellipse_depth(rx: f64, ry: f64, offset: f64) -> f64 {
    if ry <= 0.0 {
        return rx;
    }
    let t = (offset / ry).clamp(-1.0, 1.0);
    rx * (1.0 - (1.0 - t * t).sqrt())
}

/// Where an arrow ending at `point`, on `side` of a pipe filling `rect`, meets the pipe: on
/// the curve of its left or right end, or on its top or bottom, curving round the ends.
pub fn pipe_edge_point(rect: Rect, side: Side, point: Point) -> Point {
    let rx = pipe_rx(rect);
    let ry = rect.height / 2.0;
    if rx <= 0.0 || ry <= 0.0 {
        return point;
    }
    let middle = rect.y + ry;
    match side {
        Side::Left | Side::Right => {
            let into = ellipse_depth(rx, ry, point.y - middle);
            let x = if side == Side::Left {
                rect.x + into
            } else {
                rect.right() - into
            };
            Point::new(x, point.y)
        }
        Side::Top | Side::Bottom => {
            let from_side = (point.x - rect.x).min(rect.right() - point.x);
            if from_side >= rx {
                return point;
            }
            let down = ellipse_depth(ry, rx, rx - from_side.max(0.0));
            let y = if side == Side::Top {
                rect.y + down
            } else {
                rect.bottom() - down
            };
            Point::new(point.x, y)
        }
    }
}

/// How far a hexagon's left and right points stand out from its top and bottom edges: as a
/// regular hexagon's, but no more than a quarter of its width.
pub fn hexagon_point(rect: Rect) -> f64 {
    (rect.height / 2.0 * 30f64.to_radians().tan() * 2.0)
        .min(rect.width / 4.0)
        .max(0.0)
}

/// Where an arrow ending at `point`, on `side` of a hexagon filling `rect`, meets the hexagon:
/// the point moved straight in until it reaches the outline. Points on its top and bottom
/// edges, between the slants, stay where they are.
pub fn hexagon_edge_point(rect: Rect, side: Side, point: Point) -> Point {
    let inset = hexagon_point(rect);
    let half = rect.height / 2.0;
    if inset <= 0.0 || half <= 0.0 {
        return point;
    }
    let middle = rect.y + half;
    match side {
        Side::Left | Side::Right => {
            let into = inset * ((point.y - middle).abs() / half).min(1.0);
            let x = if side == Side::Left {
                rect.x + into
            } else {
                rect.right() - into
            };
            Point::new(x, point.y)
        }
        Side::Top | Side::Bottom => {
            // How far in from the nearer side it is, as a share of the slant's width.
            let from_side = (point.x - rect.x).min(rect.right() - point.x);
            if from_side >= inset {
                return point;
            }
            let down = half * (1.0 - (from_side / inset).max(0.0));
            let y = if side == Side::Top {
                rect.y + down
            } else {
                rect.bottom() - down
            };
            Point::new(point.x, y)
        }
    }
}

/// A folder's tab width in an element `width` wide.
pub fn folder_tab_width(width: f64) -> f64 {
    (width * 0.4).min(FOLDER_TAB_MAX_WIDTH)
}
