//! The C4 model's shapes, shared by its three diagram types (system context, container, and
//! component): a person's head and shoulders in a circle on top of a box holding their text, a box for a software system, a browser window for a web application, a folder
//! for static content, a box with a prompt for a backend, a bucket for a store, a cylinder for
//! a database, a cylinder on its side for a queue or topic, a hexagon for a service, a box with two tabs for a component, and a boundary around what a system or
//! container holds. Each shows its name, its type (with any technology) in square brackets,
//! and its description inside it; a boundary shows them in its bottom-left corner.
//!
//! The scene and the draw.io file both come from here, so the editor, the SVG export, and
//! draw.io agree.

use crate::export::drawio::{Style, cell, rect_attributes};
use crate::export::svg::escape_xml;
use crate::figures::actor;
use crate::geometry::{Point, Rect, fmt_num, round2};
use crate::look::{
    CORNER_NAME, DESCRIPTION, LINK_MARK_GAP, LINK_MARK_INSET, LINK_MARK_SIZE, LookElement, NAME,
    PADDING_X, link_mark_corner, text_lines,
};
use crate::model::LineWeight;
use crate::routing::Side;
use crate::scene::{Anchor, Node, Paint};
use crate::text::{MeasureText, TextStyle, Weight, wrap_text};

/// What a C4 element is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum C4Shape {
    /// A box holding the name, type, and description, with the actor's head and shoulders in
    /// a white circle on its top edge, like a profile picture: a person.
    Person,
    /// A box with round corners: a software system.
    Box,
    /// A browser window, with a bar of three dots and an address across its top.
    Browser,
    /// A folder, with a tab on its top-left: static content.
    Folder,
    /// A box with a prompt (">_") in its top-left corner: a backend.
    Terminal,
    /// A bucket, wider at the top: a store, such as an S3 bucket.
    Bucket,
    /// A cylinder: a database.
    Cylinder,
    /// A cylinder lying on its side, its open end on the left: a queue or a topic.
    Pipe,
    /// A hexagon with points on its left and right: a service, such as a microservice's API.
    Hexagon,
    /// A box with two small tabs on its left edge: a component.
    Component,
    /// A line round what a software system or container holds, with its text in the
    /// bottom-left corner.
    Boundary,
    /// A box with square corners: Structurizr's Box.
    Square,
    /// An ellipse filling its area.
    Ellipse,
    /// A circle, as large as fits.
    Circle,
    /// A diamond, its points on the middles of its sides.
    Diamond,
    /// As a person, but with a bot in the circle: a square head with an antenna above a body.
    Robot,
    /// A window: a bar across its top, with three dots.
    Window,
    /// A window with a prompt under its bar: a shell.
    Shell,
    /// A phone upright: a frame round a screen, with a button at the bottom.
    MobilePortrait,
    /// A phone on its side, its button on the right.
    MobileLandscape,
}

/// The type line under a name, such as "[Container: Java and Spring Boot]".
pub const TYPE_LINE: TextStyle = TextStyle::new(11.0, Weight::Regular, 15.0, 2);
/// The corner of a box, browser, terminal, component, or boundary.
pub const CORNER_RADIUS: f64 = 8.0;
/// The bar across the top of a browser window.
pub const BROWSER_BAR: f64 = 20.0;
/// A folder's tab: its height, and its widest.
pub const FOLDER_TAB_HEIGHT: f64 = 14.0;
pub const FOLDER_TAB_MAX_WIDTH: f64 = 120.0;
/// The space a terminal keeps at its top for its prompt.
pub const TERMINAL_TOP: f64 = 30.0;
/// Half the height of a cylinder's or bucket's top, and of a bucket's bottom.
pub const CYLINDER_RY: f64 = 12.0;
pub const BUCKET_BOTTOM_RY: f64 = 8.0;
/// How far in a bucket's bottom is on each side, as a fraction of its width.
pub const BUCKET_TAPER: f64 = 0.1;
/// A component's two tabs, which stick out of its left edge.
pub const COMPONENT_TAB_WIDTH: f64 = 24.0;
pub const COMPONENT_TAB_HEIGHT: f64 = 10.0;
pub const COMPONENT_TAB_TOPS: [f64; 2] = [14.0, 30.0];
/// Space between a name, its type, and its description.
const TEXT_GAP: f64 = 2.0;
/// Space between a boundary's text and its bottom edge.
const BOUNDARY_TEXT_BOTTOM: f64 = 8.0;

/// A robot as a draw.io stencil: a person's circle with the conceptual diagram's bot in it.
const ROBOT_STENCIL: &str = "7VXbcsIgEP2aPMZJIFH72LF2+huIG2XEkFlSjf36gmAMeOnUmU4f2ryE3RzO7jlASOhMr1kDCclqtoWEviSEPCNfvwlAZbKoFqo1by6QSwMjZrx3sHHmwnUYMt0Ab12uEh0sXVq3qDawF8vW40W9BhSt/UrnCZ1xVddmolC1Tsiryy0Y36xQvddLF4OUotG2286R+JqHILrbn2c2g5i8UgjDWLMd9PhKSMmVVGi9OL6PpAmh1fEZcltsHyDo1hCfY1sArUO9iEhFJIOEMvKxtxm5Fh9+xfLpaFLGLTjH+1TDrPN2tFW7gYX0anU/SYr6NjSfjMrI03ORqPrFypGpn9yzFaeEF04D3fRBeXkRVCnLEZ3eVhihCzKEGsvtieiC9vAQhF3KOqFTVC2zWznYl5LhClLDklaSrYJPeg/QDNK5ZzsZHXRFn24LKOgd6K8JKMZ3bI0EhNCL9Yo0ZJGI7CeX4YutxKXScP00BL+E/636N7bqt/6HD99kEbEZxBeZSblLns4/AQ==";

/// A store drawn as a bucket in draw.io: a stencil, as the other figures' are.
const BUCKET_STENCIL: &str = "fVLRbsMgDPwaHiOl0EXb49S12m841E1QKESGNunfl9SsWzI1b77z+TgMQu1CCz0KWTo4o1BfQspP0u23QfKJrS+6w5jIVA/cltuScct4U2UMoUcdmbwCGagtcidE8h0O5hjzjHEtknn4qr1QO+2dS7PGuyDkgbkadNeQv7gj4x6m6ak6++uUeGSvfPotp5EPmD2scX+UcjuXvs20QDr1KGs/KtZSFr8zHAsYTSjIR5jSzhJYoAaLZFOcLDSzVhgQ+//0T65NtRZseYm1C2vrAz5RKn63lsBypSdPOMPGWn6rpwVaa/rwct3l6tfICz+8dE/FMkOi+Euq/R0=";

/// The radius of the circle on a person's top edge, which holds their head and shoulders:
/// its top is the person's top, and its centre is on the top of their box.
pub const PERSON_CIRCLE_RADIUS: f64 = 30.0;
/// How far down the circle the actor figure starts. The figure is lower than centred, so the
/// circle crops its shoulders.
pub const PERSON_FIGURE_TOP: f64 = 14.0;
/// The gap between the circle and the text under it.
pub const PERSON_TEXT_GAP: f64 = 6.0;
/// A phone's frame: how wide its sides are, and its ends, where the button is.
pub const MOBILE_FRAME_SIDE: f64 = 8.0;
pub const MOBILE_FRAME_END: f64 = 22.0;
/// A phone's corners.
pub const MOBILE_CORNER: f64 = 14.0;
/// How big an icon is: at the top of an element's text, in a boundary's corner, and in a
/// person's or robot's circle, in place of their figure; and the gap under the first.
pub const ICON_SIZE: f64 = 32.0;
pub const BOUNDARY_ICON_SIZE: f64 = 28.0;
pub const FIGURE_ICON_SIZE: f64 = 40.0;
const ICON_GAP: f64 = 4.0;

/// A person's circle in draw.io, 60 × 60: white, with the head and the shoulders cropped by
/// the circle in the cell's fill.
const PERSON_STENCIL: &str = "3VRBbsMgEHwNR0c2tFF6rNJE/QbF6xiFAFpo7Py+YFzXUKnKob3UF+8M69nZBUzY3vXcAqG15hcg7IVQ+oyif5WAJrAW0BkdAiFRqJBHQzykvG2dYJ9D7iwIn7hOjtAm2nk0Zxhk6+d8qXtA6eMqOxC2F0br8KE02hF6TNwbF+cTmnfdJgxKSeui3TGJzDVvGfrR36wcglK8Mwhr7PgVlvxOKiWMMhhnMb0nUUJZNz1r7Zi7AATng/CCv7VQ9NBssyZo3gSty0JprgtleZxvjC7muqrS1JvdLiv0yDYNXatxFGEVC1t4y/FY8VG6Co3nca+ywSuOJ6iCTtUpfsqW3ABgV3QzqyX08PTp5U53rHDH/tLdHbMTyjhYH66vfchOw7/dnqzl4kz+3q0thENQXtpApT8aO3wA";

/// Where a person's shoulders meet their circle, left then right, for a person whose circle
/// is centred on `center`.
fn shoulder_corners(center: Point) -> (Point, Point) {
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

/// Where an arrow at `point` on the top of a person in `rect` ends: on their circle, or on
/// the top of their box either side of it.
pub fn person_top_point(rect: Rect, point: Point) -> Point {
    let r = PERSON_CIRCLE_RADIUS;
    let dx = point.x - (rect.x + rect.width / 2.0);
    let y = if dx.abs() < r {
        rect.y + r - (r * r - dx * dx).sqrt()
    } else {
        rect.y + r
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
    /// A person's text starts at the top of it, under their circle.
    pub fn text_area(self, rect: Rect) -> Rect {
        let (top, bottom, inset) = match self {
            Self::Person | Self::Robot => {
                (PERSON_CIRCLE_RADIUS * 2.0 + PERSON_TEXT_GAP - 4.0, 0.0, 0.0)
            }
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
            let center = Point::new(rect.x + rect.width / 2.0, rect.y + PERSON_CIRCLE_RADIUS);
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
fn pipe_text_area(rect: Rect) -> Rect {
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

/// An element's text laid out in lines, with the style of each: the name's and type line's
/// are larger in compact mode.
struct Text {
    name: Vec<String>,
    kind: Vec<String>,
    description: Vec<String>,
    kind_style: TextStyle,
}

/// `style` `scale` times as large, its size and line height rounded, as compact mode draws
/// names and type lines.
fn scaled(style: TextStyle, scale: f64) -> TextStyle {
    if (scale - 1.0).abs() < f64::EPSILON {
        return style;
    }
    TextStyle::new(
        (style.size * scale).round(),
        style.weight,
        (style.line_height * scale).round(),
        style.max_lines,
    )
}

/// How much larger than usual an element's text is drawn: its name size over the usual 16.
fn text_scale(element: &LookElement) -> f64 {
    element.look.name_size.map_or(1.0, |size| size / NAME.size)
}

impl Text {
    fn height(&self, name: TextStyle) -> f64 {
        let blocks = [
            self.name.len() as f64 * name.line_height,
            self.kind.len() as f64 * self.kind_style.line_height,
            self.description.len() as f64 * DESCRIPTION.line_height,
        ];
        let gaps = blocks
            .iter()
            .filter(|h| **h > 0.0)
            .count()
            .saturating_sub(1) as f64;
        blocks.iter().sum::<f64>() + gaps * TEXT_GAP
    }

    /// The nodes, the first line's box starting at `top`, anchored at `x`.
    fn nodes(&self, x: f64, top: f64, name: TextStyle, anchor: Anchor) -> Vec<Node> {
        let mut nodes = Vec::new();
        let mut y = top;
        for (lines, style) in [
            (&self.name, name),
            (&self.kind, self.kind_style),
            (&self.description, DESCRIPTION),
        ] {
            if lines.is_empty() {
                continue;
            }
            nodes.extend(text_lines(lines, x, y, style, anchor));
            y += lines.len() as f64 * style.line_height + TEXT_GAP;
        }
        nodes
    }
}

/// The text inside an element, wrapped to its text area: the name on up to two lines, the
/// type, and as much of the description as fits under them.
fn inside_text(element: &LookElement, area: Rect, measure: &dyn MeasureText) -> Text {
    let scale = text_scale(element);
    let (name_style, kind_style) = (scaled(NAME, scale), scaled(TYPE_LINE, scale));
    let name = wrap_text(&element.label, area.width, name_style, measure);
    let kind = element
        .look
        .type_line
        .as_deref()
        .filter(|t| !t.is_empty())
        .map(|t| wrap_text(t, area.width, kind_style, measure))
        .unwrap_or_default();
    let mut text = Text {
        name,
        kind,
        description: Vec::new(),
        kind_style,
    };
    if let Some(d) = element
        .description
        .as_deref()
        .filter(|d| !d.trim().is_empty())
    {
        let room = area.height - text.height(name_style) - TEXT_GAP;
        let lines = (room / DESCRIPTION.line_height).floor().max(0.0) as usize;
        if lines > 0 {
            text.description = wrap_text(d, area.width, DESCRIPTION.with_max_lines(lines), measure);
        }
    }
    text
}

/// A boundary's text, in its bottom-left corner: the name and type, and the description on
/// one line.
fn corner_text(element: &LookElement, measure: &dyn MeasureText) -> Text {
    let width = (element.rect.width - PADDING_X * 2.0).max(0.0);
    let scale = text_scale(element);
    let kind_style = scaled(TYPE_LINE, scale).with_max_lines(1);
    Text {
        name: wrap_text(&element.label, width, scaled(CORNER_NAME, scale), measure),
        kind: element
            .look
            .type_line
            .as_deref()
            .filter(|t| !t.is_empty())
            .map(|t| wrap_text(t, width, kind_style, measure))
            .unwrap_or_default(),
        kind_style,
        description: element
            .description
            .as_deref()
            .filter(|d| !d.trim().is_empty())
            .map(|d| wrap_text(d, width, DESCRIPTION.with_max_lines(1), measure))
            .unwrap_or_default(),
    }
}

/// The height a boundary keeps below what it holds, for its text.
pub const BOUNDARY_FOOTER: f64 = 60.0;

fn f(v: f64) -> String {
    fmt_num(round2(v))
}

/// The nodes that draw a C4 element, with lines as thick as `weight`. `border` is used when
/// the element sets no border colour.
pub fn draw(
    element: &LookElement,
    shape: C4Shape,
    measure: &dyn MeasureText,
    border: &str,
    weight: LineWeight,
) -> Vec<Node> {
    let rect = element.rect;
    let Rect {
        x,
        y,
        width,
        height,
    } = rect;
    let (right, bottom) = (rect.right(), rect.bottom());
    let look = &element.look;
    let border = look
        .border_color
        .clone()
        .unwrap_or_else(|| border.to_owned());
    let fill = look.fill.clone().unwrap_or_else(|| {
        if shape == C4Shape::Boundary {
            "none".into()
        } else {
            "#ffffff".into()
        }
    });
    let line = weight.width();
    let paint = Paint::fill_stroke(fill.clone(), border.clone(), line);
    let icon = look.icon.as_deref();
    let mut nodes = match shape {
        // With an icon, a person's or a robot's circle is left empty for it.
        C4Shape::Person | C4Shape::Robot if icon.is_some() => {
            let r = PERSON_CIRCLE_RADIUS;
            let center = Point::new(round2(x + width / 2.0), round2(y + r));
            vec![
                Node::rect(
                    Rect::new(x, center.y, width, (height - r).max(0.0)),
                    CORNER_RADIUS,
                    paint.clone(),
                ),
                Node::Circle {
                    center,
                    r,
                    paint: Paint::fill_stroke("#ffffff", border.clone(), line),
                },
            ]
        }
        // As a person, but with the bot in the circle: a square head with an antenna, above a
        // box body, which the circle crops as it does a person's shoulders.
        C4Shape::Robot => robot_nodes(rect, &fill, &border, line),
        C4Shape::Square => vec![Node::rect(rect, 0.0, paint)],
        C4Shape::Ellipse => vec![Node::Ellipse {
            center: rect.center(),
            rx: width / 2.0,
            ry: height / 2.0,
            paint,
        }],
        C4Shape::Circle => vec![Node::Circle {
            center: rect.center(),
            r: width.min(height) / 2.0,
            paint,
        }],
        C4Shape::Diamond => {
            let (cx, cy) = (x + width / 2.0, y + height / 2.0);
            vec![Node::path(
                format!(
                    "M{} {}L{} {}L{} {}L{} {}Z",
                    f(cx),
                    f(y),
                    f(right),
                    f(cy),
                    f(cx),
                    f(bottom),
                    f(x),
                    f(cy)
                ),
                paint,
            )]
        }
        // A window's bar, with three dots; a shell has a prompt under it.
        C4Shape::Window | C4Shape::Shell => {
            let r = CORNER_RADIUS;
            let bar = format!(
                "M{} {}A{r} {r} 0 0 1 {} {}H{}A{r} {r} 0 0 1 {} {}V{}H{}Z",
                f(x),
                f(y + r),
                f(x + r),
                f(y),
                f(right - r),
                f(right),
                f(y + r),
                f(y + BROWSER_BAR),
                f(x)
            );
            let middle = y + BROWSER_BAR / 2.0;
            let mut nodes = vec![
                Node::rect(rect, r, paint),
                Node::path(
                    bar,
                    Paint::fill_stroke(border.clone(), border.clone(), line),
                ),
            ];
            nodes.extend([10.0, 20.0, 30.0].map(|dx| Node::Circle {
                center: Point::new(x + dx, middle),
                r: 3.5,
                paint: Paint::fill("#ffffff"),
            }));
            if shape == C4Shape::Shell {
                let top = y + BROWSER_BAR;
                nodes.push(Node::path(
                    format!(
                        "M{} {}L{} {}L{} {}M{} {}H{}",
                        f(x + 12.0),
                        f(top + 10.0),
                        f(x + 22.0),
                        f(top + 16.0),
                        f(x + 12.0),
                        f(top + 22.0),
                        f(x + 25.0),
                        f(top + 23.0),
                        f(x + 37.0)
                    ),
                    Paint {
                        fill: Some("none".into()),
                        ..Paint::stroke(border.clone(), 2.5)
                    },
                ));
            }
            nodes
        }
        // A frame in the border colour round a screen in the fill, and a button at one end.
        C4Shape::MobilePortrait | C4Shape::MobileLandscape => {
            let upright = shape == C4Shape::MobilePortrait;
            let (side_x, side_y) = if upright {
                (MOBILE_FRAME_SIDE, MOBILE_FRAME_END)
            } else {
                (MOBILE_FRAME_END, MOBILE_FRAME_SIDE)
            };
            let screen = Rect::new(
                x + side_x,
                y + side_y,
                (width - side_x * 2.0).max(0.0),
                (height - side_y * 2.0).max(0.0),
            );
            let button = if upright {
                Point::new(x + width / 2.0, bottom - MOBILE_FRAME_END / 2.0)
            } else {
                Point::new(right - MOBILE_FRAME_END / 2.0, y + height / 2.0)
            };
            vec![
                Node::rect(
                    rect,
                    MOBILE_CORNER,
                    Paint::fill_stroke(border.clone(), border.clone(), line),
                ),
                Node::rect(screen, 3.0, Paint::fill(fill.clone())),
                Node::Circle {
                    center: button,
                    r: 5.0,
                    paint: Paint::fill(fill.clone()),
                },
            ]
        }
        // A box, and a white circle on its top edge holding the head and the shoulders, in
        // the person's colour, which the circle crops: their bottom has no line of its own.
        C4Shape::Person => {
            let r = PERSON_CIRCLE_RADIUS;
            let center = Point::new(round2(x + width / 2.0), round2(y + r));
            let figure_top = y + PERSON_FIGURE_TOP;
            let (left, right) = shoulder_corners(center);
            let shoulders = actor::WIDTH / 2.0 - 4.0;
            let arc = format!(
                "M{} {} A{s} {s} 0 0 1 {} {}",
                f(left.x),
                f(left.y),
                f(right.x),
                f(right.y),
                s = f(shoulders),
            );
            vec![
                Node::rect(
                    Rect::new(x, center.y, width, (height - r).max(0.0)),
                    CORNER_RADIUS,
                    paint.clone(),
                ),
                Node::Circle {
                    center,
                    r,
                    paint: Paint::fill("#ffffff"),
                },
                Node::Circle {
                    center: Point::new(center.x, round2(figure_top + actor::HEAD_CENTER.y)),
                    r: actor::HEAD_RADIUS,
                    paint,
                },
                Node::path(
                    format!(
                        "{arc} A{r} {r} 0 0 1 {} {} Z",
                        f(left.x),
                        f(left.y),
                        r = f(r)
                    ),
                    Paint::fill(fill.clone()),
                ),
                Node::path(arc, Paint::fill_stroke("none", border.clone(), line)),
                Node::Circle {
                    center,
                    r,
                    paint: Paint::fill_stroke("none", border.clone(), line),
                },
            ]
        }
        C4Shape::Box | C4Shape::Boundary => {
            vec![Node::rect(rect, CORNER_RADIUS, paint)]
        }
        C4Shape::Component => {
            let mut nodes = vec![Node::rect(rect, CORNER_RADIUS, paint.clone())];
            nodes.extend(COMPONENT_TAB_TOPS.iter().map(|top| {
                Node::rect(
                    Rect::new(
                        x - COMPONENT_TAB_WIDTH / 2.0,
                        y + top,
                        COMPONENT_TAB_WIDTH,
                        COMPONENT_TAB_HEIGHT,
                    ),
                    2.0,
                    paint.clone(),
                )
            }));
            nodes
        }
        C4Shape::Browser => {
            let r = CORNER_RADIUS;
            let bar = format!(
                "M{} {}A{r} {r} 0 0 1 {} {}H{}A{r} {r} 0 0 1 {} {}V{}H{}Z",
                f(x),
                f(y + r),
                f(x + r),
                f(y),
                f(right - r),
                f(right),
                f(y + r),
                f(y + BROWSER_BAR),
                f(x)
            );
            let middle = y + BROWSER_BAR / 2.0;
            let mut nodes = vec![
                Node::rect(rect, r, paint),
                Node::path(
                    bar,
                    Paint::fill_stroke(border.clone(), border.clone(), line),
                ),
            ];
            let white = Paint::fill("#ffffff");
            nodes.extend([10.0, 20.0, 30.0].map(|dx| Node::Circle {
                center: Point::new(x + dx, middle),
                r: 3.5,
                paint: white.clone(),
            }));
            if width > 60.0 {
                nodes.push(Node::rect(
                    Rect::new(x + 40.0, middle - 4.5, width - 48.0, 9.0),
                    4.5,
                    white,
                ));
            }
            nodes
        }
        C4Shape::Folder => {
            let tab = folder_tab_width(width);
            vec![
                Node::rect(
                    Rect::new(x, y, tab, FOLDER_TAB_HEIGHT + 6.0),
                    3.0,
                    paint.clone(),
                ),
                Node::rect(
                    Rect::new(x, y + FOLDER_TAB_HEIGHT, width, height - FOLDER_TAB_HEIGHT),
                    3.0,
                    paint,
                ),
            ]
        }
        C4Shape::Terminal => {
            let prompt = format!(
                "M{} {}L{} {}L{} {}M{} {}H{}",
                f(x + 12.0),
                f(y + 10.0),
                f(x + 22.0),
                f(y + 16.0),
                f(x + 12.0),
                f(y + 22.0),
                f(x + 25.0),
                f(y + 23.0),
                f(x + 37.0)
            );
            vec![
                Node::rect(rect, CORNER_RADIUS, paint),
                Node::path(
                    prompt,
                    Paint {
                        fill: Some("none".into()),
                        ..Paint::stroke(border.clone(), 2.5)
                    },
                ),
            ]
        }
        C4Shape::Cylinder => {
            let (rx, ry) = (width / 2.0, CYLINDER_RY);
            let side = format!(
                "M{} {}V{}A{} {} 0 0 0 {} {}V{}",
                f(x),
                f(y + ry),
                f(bottom - ry),
                f(rx),
                f(ry),
                f(right),
                f(bottom - ry),
                f(y + ry)
            );
            vec![
                Node::path(side, paint.clone()),
                Node::Ellipse {
                    center: Point::new(x + rx, y + ry),
                    rx,
                    ry,
                    paint,
                },
            ]
        }
        C4Shape::Pipe => {
            let (rx, ry) = (pipe_rx(rect), height / 2.0);
            let body = format!(
                "M{} {}H{}A{} {} 0 0 1 {} {}H{}Z",
                f(x + rx),
                f(y),
                f(right - rx),
                f(rx),
                f(ry),
                f(right - rx),
                f(bottom),
                f(x + rx)
            );
            vec![
                Node::path(body, paint.clone()),
                Node::Ellipse {
                    center: Point::new(x + rx, y + ry),
                    rx,
                    ry,
                    paint,
                },
            ]
        }
        C4Shape::Hexagon => {
            let inset = hexagon_point(rect);
            let middle = y + height / 2.0;
            let outline = format!(
                "M{} {}L{} {}H{}L{} {}L{} {}H{}Z",
                f(x),
                f(middle),
                f(x + inset),
                f(y),
                f(right - inset),
                f(right),
                f(middle),
                f(right - inset),
                f(bottom),
                f(x + inset)
            );
            vec![Node::path(outline, paint)]
        }
        C4Shape::Bucket => {
            let (rx, ry) = (width / 2.0, CYLINDER_RY);
            let taper = width * BUCKET_TAPER;
            let side = format!(
                "M{} {}L{} {}A{} {} 0 0 0 {} {}L{} {}Z",
                f(x),
                f(y + ry),
                f(x + taper),
                f(bottom - BUCKET_BOTTOM_RY),
                f(rx - taper),
                f(BUCKET_BOTTOM_RY),
                f(right - taper),
                f(bottom - BUCKET_BOTTOM_RY),
                f(right),
                f(y + ry)
            );
            vec![
                Node::path(side, paint.clone()),
                Node::Ellipse {
                    center: Point::new(x + rx, y + ry),
                    rx,
                    ry,
                    paint,
                },
            ]
        }
    };
    // Only the outline is dashed or dotted: details drawn in the border colour, such as a
    // browser's bar, stay whole.
    if let Some(dash) = border_dash(look, line) {
        dash_outline(&mut nodes, &border, line, dash);
    }
    let scale = text_scale(element);
    let text = if shape == C4Shape::Boundary {
        let text = corner_text(element, measure);
        let name = scaled(CORNER_NAME, scale);
        let top = bottom - BOUNDARY_TEXT_BOTTOM - text.height(name);
        text.nodes(x + PADDING_X, top, name, Anchor::Start)
    } else {
        let name = scaled(NAME, scale);
        let area = shape.text_area_with_icon(rect, icon.is_some());
        let text = inside_text(element, area, measure);
        let top = if shape.has_figure_circle() {
            area.y
        } else {
            area.y + ((area.height - text.height(name)) / 2.0).max(0.0)
        };
        text.nodes(area.x + area.width / 2.0, top, name, Anchor::Middle)
    };
    if !text.is_empty() {
        nodes.push(match &look.text_color {
            Some(color) => Node::group(None, Paint::fill(color.clone()), text),
            None => Node::group(None, Paint::default(), text),
        });
    }
    if let Some(uri) = icon {
        nodes.push(Node::Icon {
            rect: shape.icon_rect(rect),
            uri: uri.to_owned(),
        });
    }
    // A see-through element fades whole.
    match look.opacity.filter(|o| *o < 1.0) {
        Some(opacity) => vec![Node::Group {
            translate: None,
            paint: Paint {
                opacity: Some(opacity),
                ..Paint::default()
            },
            children: nodes,
        }],
        None => nodes,
    }
}

/// A border's dashes for `look`, `line` wide: long for dashed, short for dotted, or none.
fn border_dash(look: &crate::look::Look, line: f64) -> Option<(f64, f64)> {
    if look.dotted {
        Some((line, line * 2.0))
    } else if look.dashed {
        Some((line * 5.0, line * 3.0))
    } else {
        None
    }
}

/// Dashes the outline in `nodes`: what's stroked in `border`, `line` wide, and not filled with
/// it.
fn dash_outline(nodes: &mut [Node], border: &str, line: f64, dash: (f64, f64)) {
    for node in nodes {
        let (Node::Rect { paint, .. }
        | Node::Circle { paint, .. }
        | Node::Ellipse { paint, .. }
        | Node::Path { paint, .. }) = node
        else {
            continue;
        };
        if paint.stroke.as_deref() == Some(border)
            && paint.stroke_width == Some(line)
            && paint.fill.as_deref() != Some(border)
        {
            paint.dash = Some(dash);
        }
    }
}

/// A robot: a person's box and circle, with the bot's head, antenna, and body in the circle
/// in place of the head and shoulders, the body cropped by the circle.
fn robot_nodes(rect: Rect, fill: &str, border: &str, line: f64) -> Vec<Node> {
    let Rect {
        x,
        y,
        width,
        height,
    } = rect;
    let r = PERSON_CIRCLE_RADIUS;
    let center = Point::new(round2(x + width / 2.0), round2(y + r));
    let origin = Point::new(center.x - actor::WIDTH / 2.0, y + PERSON_FIGURE_TOP);
    let paint = Paint::fill_stroke(fill.to_owned(), border.to_owned(), line);
    let outline = Paint::fill_stroke("none", border.to_owned(), line);
    let body = actor::BOT_BODY;
    let (left, right) = (origin.x + body.x, origin.x + body.right());
    let top = origin.y + body.y;
    let c = actor::BOT_CORNER;
    // Where the body's sides meet the circle.
    let side = round2(center.y + (r * r - (body.width / 2.0).powi(2)).max(0.0).sqrt());
    let edge = format!(
        "M{} {}V{}A{c} {c} 0 0 1 {} {}H{}A{c} {c} 0 0 1 {} {}V{}",
        f(left),
        f(side),
        f(top + c),
        f(left + c),
        f(top),
        f(right - c),
        f(right),
        f(top + c),
        f(side),
        c = f(c),
    );
    let head = actor::BOT_HEAD;
    vec![
        Node::rect(
            Rect::new(x, center.y, width, (height - r).max(0.0)),
            CORNER_RADIUS,
            paint.clone(),
        ),
        Node::Circle {
            center,
            r,
            paint: Paint::fill("#ffffff"),
        },
        Node::rect(
            Rect::new(
                origin.x + head.x,
                origin.y + head.y,
                head.width,
                head.height,
            ),
            actor::BOT_CORNER,
            paint.clone(),
        ),
        Node::path(
            format!(
                "M{} {}V{}",
                f(origin.x + actor::ANTENNA_X),
                f(origin.y + actor::ANTENNA_Y1),
                f(origin.y + actor::ANTENNA_Y2)
            ),
            outline.clone(),
        ),
        Node::Circle {
            center: Point::new(
                round2(origin.x + actor::ANTENNA_X),
                round2(origin.y + actor::ANTENNA_TIP_Y),
            ),
            r: actor::ANTENNA_TIP_RADIUS,
            paint,
        },
        Node::path(
            format!("{edge}A{r} {r} 0 0 1 {} {}Z", f(left), f(side), r = f(r)),
            Paint::fill(fill.to_owned()),
        ),
        Node::path(edge, outline.clone()),
        Node::Circle {
            center,
            r,
            paint: outline,
        },
    ]
}

/// An element's text as draw.io HTML: the name in bold, then the type and description in
/// smaller text, each line break kept.
pub fn drawio_label(element: &LookElement) -> String {
    let mut out = format!("<b>{}</b>", escape_xml(&element.label));
    if let Some(t) = &element.look.type_line {
        out.push_str(&format!(
            r#"<br><span style="font-size: 11px">{}</span>"#,
            escape_xml(t)
        ));
    }
    if let Some(d) = element
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
    {
        let lines: Vec<String> = d.lines().map(escape_xml).collect();
        out.push_str(&format!(
            r#"<br><span style="font-size: 13px">{}</span>"#,
            lines.join("<br>")
        ));
    }
    out
}

/// The draw.io cells for a C4 element at `left`, `top` in `parent`: its own cell, which
/// arrows attach to, then any details drawn over it as its children, such as a browser's bar.
pub fn drawio_cells(
    element: &LookElement,
    shape: C4Shape,
    (left, top): (f64, f64),
    parent: &str,
    border: &str,
    weight: LineWeight,
) -> Vec<String> {
    let look = &element.look;
    let rect = element.rect;
    let border = look.border_color.as_deref().unwrap_or(border);
    let fill = look
        .fill
        .as_deref()
        .unwrap_or(if shape == C4Shape::Boundary {
            "none"
        } else {
            "#ffffff"
        });
    let text = look.text_color.as_deref().unwrap_or(crate::look::TEXT);
    let area = shape.text_area_with_icon(
        Rect::new(0.0, 0.0, rect.width, rect.height),
        look.icon.is_some(),
    );
    // A dashed or dotted border, and how see-through it is, on its outline and its details.
    let with_look = |s: Style| {
        let s = if look.dashed || look.dotted {
            s.set("dashed", 1)
        } else {
            s
        };
        let s = if look.dotted {
            s.set("dashPattern", "1 2")
        } else {
            s
        };
        match look.opacity.filter(|o| *o < 1.0) {
            Some(o) => s.num("opacity", round2(o * 100.0)),
            None => s,
        }
    };
    let mut style = Style::new()
        .set("html", 1)
        .set("whiteSpace", "wrap")
        .set("strokeColor", border)
        .num("strokeWidth", weight.width())
        .set("fillColor", fill)
        .set("fontColor", text)
        .num("fontSize", look.name_size.unwrap_or(NAME.size))
        .num("spacingLeft", area.x)
        .num("spacingRight", rect.width - area.right())
        .num("spacingTop", area.y)
        .num("spacingBottom", rect.height - area.bottom());
    let rounded = |s: Style| {
        s.set("rounded", 1)
            .set("absoluteArcSize", 1)
            .num("arcSize", CORNER_RADIUS * 2.0)
    };
    // A person's text is in their box, a child drawn over their own cell.
    let person_box = shape.has_figure_circle().then(|| {
        let r = PERSON_CIRCLE_RADIUS;
        rounded(style.clone())
            .set("verticalAlign", "top")
            .num("spacingTop", area.y - r)
    });
    style = match shape {
        C4Shape::Box
        | C4Shape::Component
        | C4Shape::Browser
        | C4Shape::Terminal
        | C4Shape::Window
        | C4Shape::Shell => rounded(style),
        C4Shape::Square => style,
        C4Shape::Ellipse => style.set("ellipse", 1).set("perimeter", "ellipsePerimeter"),
        // Drawn by its circle, a detail on a cell of its own that holds its text and arrows.
        C4Shape::Circle => style.set("fillColor", "none").set("strokeColor", "none"),
        C4Shape::Diamond => style.set("rhombus", 1).set("perimeter", "rhombusPerimeter"),
        // The frame is the cell, in the border colour; the screen is a detail over it.
        C4Shape::MobilePortrait | C4Shape::MobileLandscape => style
            .set("rounded", 1)
            .set("absoluteArcSize", 1)
            .num("arcSize", MOBILE_CORNER * 2.0)
            .set("fillColor", border),
        C4Shape::Folder => style
            .set("shape", "folder")
            .set("tabPosition", "left")
            .num("tabWidth", folder_tab_width(rect.width))
            .num("tabHeight", FOLDER_TAB_HEIGHT),
        C4Shape::Cylinder => style
            .set("shape", "cylinder3")
            .set("boundedLbl", 1)
            .set("backgroundOutline", 1)
            .num("size", CYLINDER_RY),
        C4Shape::Bucket => style.set("shape", format!("stencil({BUCKET_STENCIL})")),
        // draw.io's cylinder turned so its top faces left; its text stays level. The turn leaves
        // the anchor points alone, or draw.io would turn the arrows' ends with it.
        C4Shape::Pipe => style
            .set("shape", "cylinder3")
            .set("direction", "north")
            .set("anchorPointDirection", 0)
            .set("boundedLbl", 1)
            .set("backgroundOutline", 1)
            .num("size", pipe_rx(rect)),
        C4Shape::Hexagon => style
            .set("shape", "hexagon")
            .set("perimeter", "hexagonPerimeter2")
            .set("fixedSize", 1)
            .num("size", round2(hexagon_point(rect))),
        // Nothing of its own: its box and circle are details on top of it.
        C4Shape::Person | C4Shape::Robot => {
            style.set("fillColor", "none").set("strokeColor", "none")
        }
        C4Shape::Boundary => rounded(style)
            .set("container", 1)
            .set("collapsible", 0)
            .set("align", "left")
            .set("verticalAlign", "bottom")
            .num("spacingLeft", PADDING_X)
            .num("spacingBottom", BOUNDARY_TEXT_BOTTOM),
    };
    let style = with_look(style);
    let id = element.id.as_str();
    let label = escape_xml(&drawio_label(element));
    let mut cells = vec![cell(
        id,
        if person_box.is_some() { "" } else { &label },
        &style.build(),
        parent,
        &rect_attributes(Rect::new(left, top, rect.width, rect.height)),
    )];
    // Details, placed in the element: they don't take arrows.
    let detail = |name: &str, style: Style, r: Rect| {
        cell(
            &format!("{id}-{name}"),
            "",
            &with_look(style)
                .set("connectable", 0)
                .set("pointerEvents", 0)
                .set("resizable", 0)
                .build(),
            &escape_xml(id),
            &rect_attributes(r),
        )
    };
    let solid = |color: &str| {
        Style::new()
            .set("html", 1)
            .set("fillColor", color)
            .set("strokeColor", "none")
    };
    match shape {
        C4Shape::Person => {
            let r = PERSON_CIRCLE_RADIUS;
            if let Some(style) = person_box {
                cells.push(cell(
                    &format!("{id}-box"),
                    &label,
                    &style
                        .set("connectable", 0)
                        .set("pointerEvents", 0)
                        .set("resizable", 0)
                        .build(),
                    &escape_xml(id),
                    &rect_attributes(Rect::new(0.0, r, rect.width, (rect.height - r).max(0.0))),
                ));
            }
            // With an icon, which goes in the circle in place of the figure, only the circle.
            let figure = if look.icon.is_some() {
                Style::new()
                    .set("html", 1)
                    .set("ellipse", 1)
                    .set("fillColor", "#ffffff")
            } else {
                let stencil = if shape == C4Shape::Robot {
                    ROBOT_STENCIL
                } else {
                    PERSON_STENCIL
                };
                Style::new()
                    .set("shape", format!("stencil({stencil})"))
                    .set("html", 1)
                    .set("fillColor", fill)
            };
            cells.push(detail(
                "figure",
                figure
                    .set("strokeColor", border)
                    .num("strokeWidth", weight.width()),
                Rect::new(rect.width / 2.0 - r, 0.0, r * 2.0, r * 2.0),
            ));
        }
        C4Shape::Circle => {
            let r = rect.width.min(rect.height) / 2.0;
            cells.push(detail(
                "circle",
                Style::new()
                    .set("html", 1)
                    .set("ellipse", 1)
                    .set("fillColor", fill)
                    .set("strokeColor", border)
                    .num("strokeWidth", weight.width()),
                Rect::new(
                    rect.width / 2.0 - r,
                    rect.height / 2.0 - r,
                    r * 2.0,
                    r * 2.0,
                ),
            ));
        }
        C4Shape::MobilePortrait | C4Shape::MobileLandscape => {
            let upright = shape == C4Shape::MobilePortrait;
            let (side_x, side_y) = if upright {
                (MOBILE_FRAME_SIDE, MOBILE_FRAME_END)
            } else {
                (MOBILE_FRAME_END, MOBILE_FRAME_SIDE)
            };
            let (bx, by) = if upright {
                (
                    rect.width / 2.0 - 5.0,
                    rect.height - MOBILE_FRAME_END / 2.0 - 5.0,
                )
            } else {
                (
                    rect.width - MOBILE_FRAME_END / 2.0 - 5.0,
                    rect.height / 2.0 - 5.0,
                )
            };
            cells.push(detail(
                "screen",
                Style::new()
                    .set("html", 1)
                    .set("rounded", 1)
                    .set("absoluteArcSize", 1)
                    .set("arcSize", 6)
                    .set("fillColor", fill)
                    .set("strokeColor", "none"),
                Rect::new(
                    side_x,
                    side_y,
                    (rect.width - side_x * 2.0).max(0.0),
                    (rect.height - side_y * 2.0).max(0.0),
                ),
            ));
            cells.push(detail(
                "button",
                solid(fill).set("ellipse", 1),
                Rect::new(bx, by, 10.0, 10.0),
            ));
        }
        C4Shape::Browser | C4Shape::Window | C4Shape::Shell => {
            cells.push(detail(
                "bar",
                rounded(solid(border))
                    .set("strokeColor", border)
                    .num("strokeWidth", weight.width()),
                Rect::new(0.0, 0.0, rect.width, BROWSER_BAR),
            ));
            for (i, dx) in [10.0, 20.0, 30.0].into_iter().enumerate() {
                cells.push(detail(
                    &format!("dot-{i}"),
                    solid("#ffffff").set("ellipse", 1),
                    Rect::new(dx - 3.5, BROWSER_BAR / 2.0 - 3.5, 7.0, 7.0),
                ));
            }
            if shape == C4Shape::Browser && rect.width > 60.0 {
                cells.push(detail(
                    "address",
                    solid("#ffffff").set("rounded", 1).set("arcSize", 50),
                    Rect::new(40.0, BROWSER_BAR / 2.0 - 4.5, rect.width - 48.0, 9.0),
                ));
            }
        }
        C4Shape::Component => {
            for (i, tab_top) in COMPONENT_TAB_TOPS.into_iter().enumerate() {
                cells.push(detail(
                    &format!("tab-{i}"),
                    Style::new()
                        .set("html", 1)
                        .set("rounded", 1)
                        .set("absoluteArcSize", 1)
                        .set("arcSize", 4)
                        .set("fillColor", fill)
                        .set("strokeColor", border)
                        .num("strokeWidth", weight.width()),
                    Rect::new(
                        -COMPONENT_TAB_WIDTH / 2.0,
                        tab_top,
                        COMPONENT_TAB_WIDTH,
                        COMPONENT_TAB_HEIGHT,
                    ),
                ));
            }
        }
        _ => {}
    }
    // A terminal's prompt, and a shell's, under its bar.
    if matches!(shape, C4Shape::Terminal | C4Shape::Shell) {
        let top = if shape == C4Shape::Shell {
            BROWSER_BAR
        } else {
            0.0
        };
        cells.push(
            detail(
                "prompt",
                Style::new()
                    .set("text", 1)
                    .set("html", 1)
                    .set("fillColor", "none")
                    .set("strokeColor", "none")
                    .set("fontColor", border)
                    .set("fontStyle", 1)
                    .set("fontSize", 18)
                    .set("align", "left")
                    .set("verticalAlign", "top")
                    .set("spacing", 0)
                    .set("whiteSpace", "nowrap"),
                Rect::new(10.0, top + 4.0, 30.0, 24.0),
            )
            .replace(r#"value="""#, r#"value="&amp;gt;_""#),
        );
    }
    // Over the shape's details, such as a person's box. draw.io takes a data URI without
    // ";base64", as ";" ends a style's entry.
    if let Some(icon) = &look.icon {
        cells.push(detail(
            "icon",
            Style::new()
                .set("shape", "image")
                .set("image", icon.replace(";base64", ""))
                .set("imageAspect", 1)
                .set("html", 1),
            shape.icon_rect(Rect::new(0.0, 0.0, rect.width, rect.height)),
        ));
    }
    cells
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_link_mark_stays_clear_of_what_tops_a_shape() {
        use crate::look::{LINK_MARK_SIZE, link_mark_corner};
        let rect = Rect::new(100.0, 100.0, 240.0, 120.0);
        let at = |shape: C4Shape| shape.link_mark_at(rect);
        assert_eq!(at(C4Shape::Box), link_mark_corner(rect));
        assert_eq!(at(C4Shape::Hexagon), link_mark_corner(rect));
        // Above the browser's bar and the folder's body.
        assert!(at(C4Shape::Browser).y + LINK_MARK_SIZE < rect.y);
        assert!(at(C4Shape::Folder).y + LINK_MARK_SIZE < rect.y + FOLDER_TAB_HEIGHT);
        assert!(at(C4Shape::Folder).x > rect.x + folder_tab_width(rect.width));
        // Right of the pipe.
        assert!(at(C4Shape::Pipe).x > rect.right());
        // Up and to the right of the cylinder's and bucket's tops, clear of their ellipses.
        for shape in [C4Shape::Cylinder, C4Shape::Bucket] {
            let p = at(shape);
            assert!(p.y < rect.y && p.y + LINK_MARK_SIZE < rect.y + CYLINDER_RY);
            assert!(p.x + LINK_MARK_SIZE > rect.right());
        }
    }

    use super::*;
    use crate::export::svg::scene_to_svg;
    use crate::look::{Look, Shape};
    use crate::scene::Scene;
    use crate::text::EstimateText;

    fn element(shape: C4Shape, rect: Rect) -> LookElement {
        LookElement {
            id: "e".into(),
            parent_id: None,
            label: "Backend".into(),
            description: Some("Provides banking over a JSON API.".into()),
            look: Look {
                type_line: Some("[Container: Java]".into()),
                fill: Some("#dae8fc".into()),
                border_color: Some("#2d5f9e".into()),
                ..Look::new(Shape::C4(shape))
            },
            rect,
        }
    }

    fn svg(nodes: Vec<Node>) -> String {
        scene_to_svg(
            "t",
            &Scene {
                nodes,
                bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
                text_color: "#000000".into(),
                marker_color: "#000000".into(),
                background: "#ffffff".into(),
            },
        )
    }

    #[test]
    fn shows_the_name_type_and_description_inside() {
        let e = element(C4Shape::Terminal, Rect::new(40.0, 40.0, 240.0, 160.0));
        let out = svg(draw(
            &e,
            C4Shape::Terminal,
            &EstimateText,
            "#000000",
            LineWeight::Medium,
        ));
        assert!(out.contains(r##"rx="8" fill="#dae8fc" stroke="#2d5f9e" stroke-width="1.5""##));
        assert!(out.contains(r#"font-weight="700">Backend</text>"#));
        assert!(out.contains(r#"font-size="11" font-weight="400">[Container: Java]</text>"#));
        assert!(out.contains(">API.</text>"), "{out}");
        // The prompt in the top-left corner.
        assert!(out.contains(r#"<path d="M52 50L62 56L52 62M65 63H77""#));
    }

    #[test]
    fn keeps_text_clear_of_a_shapes_top_and_bottom() {
        let rect = Rect::new(0.0, 0.0, 240.0, 160.0);
        assert_eq!(C4Shape::Browser.text_area(rect).y, 24.0);
        assert_eq!(C4Shape::Cylinder.text_area(rect).bottom(), 144.0);
        let bucket = C4Shape::Bucket.text_area(rect);
        assert_eq!((bucket.x, bucket.width), (34.0, 172.0));
    }

    #[test]
    fn services_are_hexagons_that_arrows_meet_on_their_slants() {
        let rect = Rect::new(0.0, 0.0, 240.0, 160.0);
        // A regular hexagon's point would be 80 × tan 30° × 2 = 92.38, more than a quarter of
        // the width.
        assert_eq!(hexagon_point(rect), 60.0);
        let out = svg(draw(
            &element(C4Shape::Hexagon, rect),
            C4Shape::Hexagon,
            &EstimateText,
            "#000000",
            LineWeight::Medium,
        ));
        assert!(
            out.contains(r#"<path d="M0 80L60 0H180L240 80L180 160H60Z""#),
            "{out}"
        );
        // At the left point, the arrow ends there; halfway up, halfway in; at a corner, all in.
        let left = |y| hexagon_edge_point(rect, Side::Left, Point::new(0.0, y));
        assert_eq!(left(80.0), Point::new(0.0, 80.0));
        assert_eq!(left(40.0), Point::new(30.0, 40.0));
        assert_eq!(left(0.0), Point::new(60.0, 0.0));
        // On the top edge between the slants, it stays; over a slant, it moves down onto it.
        let top = |x| hexagon_edge_point(rect, Side::Top, Point::new(x, 0.0));
        assert_eq!(top(120.0), Point::new(120.0, 0.0));
        assert_eq!(top(30.0), Point::new(30.0, 40.0));
        assert_eq!(top(210.0), Point::new(210.0, 40.0));
        // draw.io's hexagon with the same point.
        let cells = drawio_cells(
            &element(C4Shape::Hexagon, rect),
            C4Shape::Hexagon,
            (0.0, 0.0),
            "1",
            "#000000",
            LineWeight::Medium,
        );
        assert!(cells[0].contains("shape=hexagon;perimeter=hexagonPerimeter2;fixedSize=1;size=60"));
    }

    #[test]
    fn queues_are_cylinders_on_their_side_that_arrows_meet_on_their_ends() {
        let rect = Rect::new(0.0, 0.0, 240.0, 140.0);
        let out = svg(draw(
            &element(C4Shape::Pipe, rect),
            C4Shape::Pipe,
            &EstimateText,
            "#000000",
            LineWeight::Medium,
        ));
        assert!(
            out.contains(r#"<path d="M14 0H226A14 70 0 0 1 226 140H14Z""#),
            "{out}"
        );
        assert!(
            out.contains(r#"<ellipse cx="14" cy="70" rx="14" ry="70""#),
            "{out}"
        );
        // Text clear of the left end's ellipse and the right end's curve.
        let area = C4Shape::Pipe.text_area(rect);
        assert_eq!((area.x, area.right()), (32.0, 222.0));
        // Level with the middle, arrows end at the ends' outer points; near a corner, in on the
        // curve; on the top, between the ends, where they are.
        let left = |y| pipe_edge_point(rect, Side::Left, Point::new(0.0, y));
        assert_eq!(left(70.0), Point::new(0.0, 70.0));
        assert!((left(10.0).x - 6.79).abs() < 0.01, "{:?}", left(10.0));
        let right = pipe_edge_point(rect, Side::Right, Point::new(240.0, 0.0));
        assert_eq!(right, Point::new(226.0, 0.0));
        let top = |x| pipe_edge_point(rect, Side::Top, Point::new(x, 0.0));
        assert_eq!(top(120.0), Point::new(120.0, 0.0));
        assert!(top(2.0).y > 30.0, "{:?}", top(2.0));
        let cells = drawio_cells(
            &element(C4Shape::Pipe, rect),
            C4Shape::Pipe,
            (0.0, 0.0),
            "1",
            "#000000",
            LineWeight::Medium,
        );
        assert!(cells[0].contains("shape=cylinder3;direction=north;anchorPointDirection=0;"));
    }

    #[test]
    fn people_are_a_box_with_their_head_and_shoulders_in_a_circle_on_top() {
        let rect = Rect::new(0.0, 0.0, 200.0, 160.0);
        let mut e = element(C4Shape::Person, rect);
        e.label = "Customer".into();
        e.look.type_line = Some("[Person]".into());
        e.description = Some("Banks online.".into());
        let out = svg(draw(
            &e,
            C4Shape::Person,
            &EstimateText,
            "#1e1e1e",
            LineWeight::Medium,
        ));
        // The box starts at the circle's centre, and the circle sits on its top edge.
        assert!(
            out.contains(r#"<rect x="0" y="30" width="200" height="130" rx="8""#),
            "{out}"
        );
        assert!(
            out.contains(r##"<circle cx="100" cy="30" r="30" fill="#ffffff""##),
            "{out}"
        );
        // The head, and the shoulders cropped where they meet the circle, with no line of
        // their own along the bottom.
        assert!(out.contains(r#"<circle cx="100" cy="26" r="10""#), "{out}");
        assert!(
            out.contains(
                r#"d="M80.88 53.12 A20 20 0 0 1 119.12 53.12 A30 30 0 0 1 80.88 53.12 Z""#
            ),
            "{out}"
        );
        assert!(out.contains(r#"d="M80.88 53.12 A20 20 0 0 1 119.12 53.12""#));
        // The name, type, and description in the same sizes as other elements', under it.
        assert!(out.contains(r#"font-size="16" font-weight="700">Customer</text>"#));
        assert!(out.contains(r#"font-size="11" font-weight="400">[Person]</text>"#));
        assert!(out.contains(r#"font-size="13" font-weight="400">Banks online.</text>"#));
        assert_eq!(C4Shape::Person.text_area(rect).y, 66.0);
        // An arrow from above ends on the circle, or on the box beside it.
        assert_eq!(
            person_top_point(rect, Point::new(100.0, 0.0)),
            Point::new(100.0, 0.0)
        );
        assert_eq!(
            person_top_point(rect, Point::new(118.0, 0.0)),
            Point::new(118.0, 6.0)
        );
        assert_eq!(
            person_top_point(rect, Point::new(150.0, 0.0)),
            Point::new(150.0, 30.0)
        );
        let cells = drawio_cells(
            &e,
            C4Shape::Person,
            (0.0, 0.0),
            "1",
            "#1e1e1e",
            LineWeight::Medium,
        );
        // The person's own cell takes arrows; their box holds the text, and the circle is
        // drawn over it.
        for part in ["strokeColor=none", "fillColor=none"] {
            assert!(cells[0].contains(part), "{part}: {}", cells[0]);
        }
        assert!(cells[1].contains(r#"id="e-box""#));
        assert!(cells[1].contains("Customer"));
        assert!(
            cells[1].contains(r#"x="0" y="30" width="200" height="130""#),
            "{}",
            cells[1]
        );
        assert!(cells[2].contains(r#"id="e-figure""#));
        assert!(cells[2].contains(r#"x="70" y="0" width="60" height="60""#));
    }

    #[test]
    fn boundaries_put_their_text_in_the_bottom_left_corner() {
        let mut e = element(C4Shape::Boundary, Rect::new(0.0, 0.0, 600.0, 400.0));
        e.look.fill = None;
        e.look.type_line = Some("[Software System]".into());
        let out = svg(draw(
            &e,
            C4Shape::Boundary,
            &EstimateText,
            "#000000",
            LineWeight::Medium,
        ));
        assert!(out.contains(r##"fill="none" stroke="#2d5f9e""##));
        assert!(out.contains(r#"<text x="10" "#));
        assert!(!out.contains(r#"text-anchor="middle""#), "{out}");
    }

    #[test]
    fn draws_the_same_shapes_in_drawio() {
        let e = element(C4Shape::Browser, Rect::new(40.0, 40.0, 240.0, 160.0));
        let cells = drawio_cells(
            &e,
            C4Shape::Browser,
            (40.0, 40.0),
            "1",
            "#000000",
            LineWeight::Medium,
        )
        .join("\n");
        assert!(cells.contains(r#"id="e" value="&lt;b&gt;Backend&lt;/b&gt;"#));
        assert!(cells.contains(r#"id="e-bar""#));
        assert!(cells.contains(r#"parent="e""#));
        let cylinder = drawio_cells(
            &element(C4Shape::Cylinder, Rect::new(0.0, 0.0, 240.0, 160.0)),
            C4Shape::Cylinder,
            (0.0, 0.0),
            "1",
            "#000000",
            LineWeight::Medium,
        );
        assert!(cylinder[0].contains("shape=cylinder3"));
    }
}
