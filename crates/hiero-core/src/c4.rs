//! The C4 model's shapes, shared by its three diagram types (system context, container, and
//! component): a person's head and shoulders in a circle on top of a box holding their text, a box for a software system, a browser window for a web application, a folder
//! for static content, a box with a prompt for a backend, a bucket for a store, a cylinder for
//! a database, a cylinder on its side for a queue or topic, a hexagon for a service, a box with two tabs for a component, and a boundary around what a system or
//! container holds. Each shows its name, its type (with any technology) in square brackets,
//! and its description inside it; a boundary shows them in its bottom-left corner.
//!
//! The scene and the draw.io file both come from here, so the editor, the SVG export, and
//! draw.io agree.

mod drawio;
mod geometry;

pub use drawio::{drawio_cells, drawio_label};
use geometry::shoulder_corners;
pub use geometry::{
    PIPE_RX, curved_edge_point, folder_tab_width, hexagon_edge_point, hexagon_point,
    person_top_point, pipe_edge_point, pipe_rx,
};

use crate::figures::actor;
use crate::geometry::{Point, Rect, fmt_num, round2};
use crate::look::{CORNER_NAME, DESCRIPTION, LookElement, NAME, PADDING_X, text_lines};
use crate::model::LineWeight;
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
pub(super) const ROBOT_STENCIL: &str = "7VXbcsIgEP2aPMZJIFH72LF2+huIG2XEkFlSjf36gmAMeOnUmU4f2ryE3RzO7jlASOhMr1kDCclqtoWEviSEPCNfvwlAZbKoFqo1by6QSwMjZrx3sHHmwnUYMt0Ab12uEh0sXVq3qDawF8vW40W9BhSt/UrnCZ1xVddmolC1Tsiryy0Y36xQvddLF4OUotG2286R+JqHILrbn2c2g5i8UgjDWLMd9PhKSMmVVGi9OL6PpAmh1fEZcltsHyDo1hCfY1sArUO9iEhFJIOEMvKxtxm5Fh9+xfLpaFLGLTjH+1TDrPN2tFW7gYX0anU/SYr6NjSfjMrI03ORqPrFypGpn9yzFaeEF04D3fRBeXkRVCnLEZ3eVhihCzKEGsvtieiC9vAQhF3KOqFTVC2zWznYl5LhClLDklaSrYJPeg/QDNK5ZzsZHXRFn24LKOgd6K8JKMZ3bI0EhNCL9Yo0ZJGI7CeX4YutxKXScP00BL+E/636N7bqt/6HD99kEbEZxBeZSblLns4/AQ==";

/// A store drawn as a bucket in draw.io: a stencil, as the other figures' are.
pub(super) const BUCKET_STENCIL: &str = "fVLRbsMgDPwaHiOl0EXb49S12m841E1QKESGNunfl9SsWzI1b77z+TgMQu1CCz0KWTo4o1BfQspP0u23QfKJrS+6w5jIVA/cltuScct4U2UMoUcdmbwCGagtcidE8h0O5hjzjHEtknn4qr1QO+2dS7PGuyDkgbkadNeQv7gj4x6m6ak6++uUeGSvfPotp5EPmD2scX+UcjuXvs20QDr1KGs/KtZSFr8zHAsYTSjIR5jSzhJYoAaLZFOcLDSzVhgQ+//0T65NtRZseYm1C2vrAz5RKn63lsBypSdPOMPGWn6rpwVaa/rwct3l6tfICz+8dE/FMkOi+Euq/R0=";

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
pub(super) const PERSON_STENCIL: &str = "3VRBbsMgEHwNR0c2tFF6rNJE/QbF6xiFAFpo7Py+YFzXUKnKob3UF+8M69nZBUzY3vXcAqG15hcg7IVQ+oyif5WAJrAW0BkdAiFRqJBHQzykvG2dYJ9D7iwIn7hOjtAm2nk0Zxhk6+d8qXtA6eMqOxC2F0br8KE02hF6TNwbF+cTmnfdJgxKSeui3TGJzDVvGfrR36wcglK8Mwhr7PgVlvxOKiWMMhhnMb0nUUJZNz1r7Zi7AATng/CCv7VQ9NBssyZo3gSty0JprgtleZxvjC7muqrS1JvdLiv0yDYNXatxFGEVC1t4y/FY8VG6Co3nca+ywSuOJ6iCTtUpfsqW3ABgV3QzqyX08PTp5U53rHDH/tLdHbMTyjhYH66vfchOw7/dnqzl4kz+3q0thENQXtpApT8aO3wA";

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
pub(super) fn text_scale(element: &LookElement) -> f64 {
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
            let center = Point::new(round2(x + width / 2.0), round2(y));
            vec![
                Node::rect(rect, CORNER_RADIUS, paint.clone()),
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
        // A box, and a white circle centred on its top edge holding the head and the
        // shoulders, in the person's colour, which the circle crops: their bottom has no line of
        // its own.
        C4Shape::Person => {
            let r = PERSON_CIRCLE_RADIUS;
            let center = Point::new(round2(x + width / 2.0), round2(y));
            let figure_top = y - r + PERSON_FIGURE_TOP;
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
                Node::rect(rect, CORNER_RADIUS, paint.clone()),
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
pub(super) fn border_dash(look: &crate::look::Look, line: f64) -> Option<(f64, f64)> {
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
    let Rect { x, y, width, .. } = rect;
    let r = PERSON_CIRCLE_RADIUS;
    let center = Point::new(round2(x + width / 2.0), round2(y));
    let origin = Point::new(center.x - actor::WIDTH / 2.0, y - r + PERSON_FIGURE_TOP);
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
        Node::rect(rect, CORNER_RADIUS, paint.clone()),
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

#[cfg(test)]
mod tests;
