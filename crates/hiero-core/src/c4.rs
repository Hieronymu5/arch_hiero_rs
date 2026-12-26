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
mod shapes;

pub use drawio::{drawio_cells, drawio_label};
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
use shapes::Pen;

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
    let icon = look.icon.as_deref();
    let pen = Pen {
        rect,
        fill,
        border,
        line,
    };
    let mut nodes = shapes::outline(shape, &pen, icon.is_some());
    let border = pen.border;
    // Only the outline is dashed or dotted: details drawn in the border colour, such as a
    // browser's bar, stay whole.
    if let Some(dash) = border_dash(look, line) {
        dash_outline(&mut nodes, &border, line, dash);
    }
    let scale = text_scale(element);
    let text = if shape == C4Shape::Boundary {
        let text = corner_text(element, measure);
        let name = scaled(CORNER_NAME, scale);
        let top = rect.bottom() - BOUNDARY_TEXT_BOTTOM - text.height(name);
        text.nodes(rect.x + PADDING_X, top, name, Anchor::Start)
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

#[cfg(test)]
mod tests;
