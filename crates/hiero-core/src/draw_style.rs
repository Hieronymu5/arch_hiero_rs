//! Shared style constants, text-layout helpers, and shape-free element views used by shape
//! renderers (`archimate`, `c4`, `flowchart`, `table`, `entity_attributes`, `arrow_style`) and
//! `look`.

use crate::geometry::{Point, Rect, round2};
use crate::model::ElementId;
use crate::scene::{Anchor, Node};
use crate::text::{MeasureText, TextStyle, Weight, wrap_text};

/// The colours of the page behind a drawing, and of text that sets none.
pub const BACKGROUND: &str = "#ffffff";
pub const TEXT: &str = "#1b1f24";
pub const BOX_FILL: &str = "#ffffff";

/// Horizontal padding inside a box.
pub const PADDING_X: f64 = 10.0;

pub const NAME: TextStyle = TextStyle::new(16.0, Weight::Bold, 24.0, 2);
/// A name in a container's bottom-left corner, such as a zone's, is smaller.
pub const CORNER_NAME: TextStyle = TextStyle::new(16.0, Weight::Bold, 21.0, 1);
pub const DESCRIPTION: TextStyle = TextStyle::new(13.0, Weight::Regular, 17.0, 3);
/// The space between a box's name and the description under it.
pub const DESCRIPTION_GAP: f64 = 2.0;

/// How big the mark is that shows an element opens another diagram, how far in from its
/// area's top-right corner it usually is, and how far it stands off a shape it sits outside.
pub const LINK_MARK_SIZE: f64 = 12.0;
pub const LINK_MARK_INSET: f64 = 6.0;
pub const LINK_MARK_GAP: f64 = 4.0;

/// Where the link mark usually goes on an element drawn in `area`: its top-left corner, just
/// inside the area's top-right corner.
pub fn link_mark_corner(area: Rect) -> Point {
    Point::new(
        area.right() - LINK_MARK_INSET - LINK_MARK_SIZE,
        area.y + LINK_MARK_INSET,
    )
}

/// Text lines anchored at `x`, the first line's box starting at `top`.
pub fn text_lines(
    lines: &[String],
    x: f64,
    top: f64,
    style: TextStyle,
    anchor: Anchor,
) -> Vec<Node> {
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let baseline = top
                + i as f64 * style.line_height
                + (style.line_height - style.size) / 2.0
                + style.size * 0.8;
            Node::text(
                Point::new(x, round2(baseline)),
                anchor,
                style.size,
                style.weight,
                line.clone(),
            )
        })
        .collect()
}

/// The usual description style, or in its own `size`, on lines 1.3 times as tall.
pub fn description_style(size: Option<f64>) -> TextStyle {
    match size {
        Some(size) => TextStyle {
            size,
            line_height: (size * 1.3).round(),
            ..DESCRIPTION
        },
        None => DESCRIPTION,
    }
}

/// The height of a box's name and the description under it, as `draw_element` draws them in
/// a box `width` wide: the name in bold on up to two lines, in its own `name_size` when it has
/// one, and the description in regular on up to three, in its own `description_size` when it
/// has one.
pub fn box_text_height(
    label: &str,
    description: Option<&str>,
    width: f64,
    measure: &dyn MeasureText,
    name_size: Option<f64>,
    description_size: Option<f64>,
) -> f64 {
    let text_width = width - PADDING_X * 2.0;
    // As `draw_element` sets a name in its own size.
    let style = match name_size {
        Some(size) => TextStyle {
            size,
            line_height: (size * 1.5).round(),
            ..NAME
        },
        None => NAME,
    };
    let name = wrap_text(label, text_width, style, measure).len() as f64 * style.line_height;
    match description {
        Some(d) if !d.is_empty() => {
            let style = description_style(description_size);
            let lines = wrap_text(d, text_width, style, measure).len() as f64;
            name + DESCRIPTION_GAP + lines * style.line_height
        }
        _ => name,
    }
}

/// Shape-independent visual fields of an element, borrowed from [`crate::look::Look`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElementLook<'a> {
    pub fill: Option<&'a str>,
    pub border_color: Option<&'a str>,
    pub text_color: Option<&'a str>,
    pub stroke_width: Option<f64>,
    pub dashed: bool,
    pub dotted: bool,
    pub opacity: Option<f64>,
    pub icon: Option<&'a str>,
    pub name_size: Option<f64>,
    pub description_size: Option<f64>,
    pub type_line: Option<&'a str>,
}

/// A borrowed, shape-independent view of a [`crate::look::LookElement`] for shape renderers and
/// draw.io exporters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElementView<'a> {
    pub id: &'a ElementId,
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub rect: Rect,
    pub look: ElementLook<'a>,
}
