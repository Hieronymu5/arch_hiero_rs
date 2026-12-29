//! Drawing elements (boxes, clouds, containers, sections, and figures) and their text.

use crate::c4;
use crate::figures::{
    CLOUD_DROP, CLOUD_TEXT_INSET, FIGURE_NAME_GAP, PhysicalFigure, actor, cloud_path, figure_rect,
};
use crate::flowchart;
use crate::geometry::{Point, Rect, fmt_num, round2};
use crate::model::LineWeight;
use crate::name_size::{FittedText, fit_description};
use crate::scene::{Anchor, Node, Paint};
use crate::text::{MeasureText, TextStyle, wrap_text};

use super::figures::{component_figure, component_figure_top, figure_text, physical_figure};
use super::types::{
    BOX_FILL, CONTAINER_ICON, CONTAINER_ICON_NAME, CONTAINER_NAME, CORNER_NAME, DESCRIPTION,
    DESCRIPTION_GAP, DiagramColors, FIGURE_NAME, LookElement, NAME, NameAt, PADDING_X,
    PHYSICAL_FIGURE_NAME, SECTION_GAP, SECTION_NAME, Shape,
};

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

/// Nodes in `color`, or in the scene's text colour when unset.
fn colored(nodes: Vec<Node>, color: Option<&String>) -> Vec<Node> {
    match color {
        Some(color) if !nodes.is_empty() => {
            vec![Node::group(None, Paint::fill(color.clone()), nodes)]
        }
        _ => nodes,
    }
}

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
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

/// The nodes that draw one element, with lines as thick as `weight`.
pub fn draw_element(
    element: &LookElement,
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    match element.look.shape {
        Shape::Container => draw_container(element, measure, colors, weight),
        Shape::Section => draw_section(element, measure, colors, weight),
        Shape::C4(shape) => c4::draw(element, shape, measure, &colors.borders, weight),
        Shape::Flow(shape) => flowchart::draw(element, shape, measure, &colors.borders, weight),
        Shape::Archimate(figure) => {
            crate::archimate::draw(element, figure, measure, &colors.borders, weight)
        }
        Shape::Table => crate::table::draw(element, measure, &colors.borders, weight),
        Shape::Physical(figure) => draw_physical(element, figure, measure, colors, weight),
        Shape::Actor | Shape::Database | Shape::Storage | Shape::File => {
            draw_figure(element, measure, colors, weight)
        }
        Shape::Box if !element.look.attributes.is_empty() => {
            draw_with_attributes(element, measure, colors, weight)
        }
        Shape::Box | Shape::Cloud => draw_box(element, measure, colors, weight),
    }
}

/// Its border's colour: its own, or the diagram's.
fn border_of(element: &LookElement, colors: &DiagramColors) -> String {
    let own = element.look.border_color.as_ref();
    own.unwrap_or(&colors.borders).clone()
}

/// A frame with its name, and any description, along its top or bottom.
fn draw_container(
    element: &LookElement,
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let look = &element.look;
    let Rect {
        x,
        y,
        width,
        height,
    } = element.rect;
    let center_x = x + width / 2.0;
    // A name in the corner an icon is in goes beside it.
    let beside_icon = look.icon.is_some() && look.name_at == NameAt::TopLeft;
    let left = if beside_icon {
        CONTAINER_ICON_NAME.x
    } else {
        PADDING_X
    };
    let text_width = width - left - PADDING_X;
    let border = border_of(element, colors);
    let usual = if matches!(look.name_at, NameAt::BottomLeft | NameAt::BottomRight) {
        CORNER_NAME
    } else {
        CONTAINER_NAME
    };
    // A name in its own size keeps the usual spacing between lines.
    let style = match look.name_size {
        Some(size) => TextStyle {
            size,
            line_height: (size * 1.3).round(),
            ..usual
        },
        None => usual,
    };
    let name = wrap_text(&element.label, text_width, style, measure);
    // Any description under the name, wrapped, in a smaller font if it needs more than
    // three lines.
    let description = container_description(
        element.description.as_deref(),
        width,
        measure,
        look.description_size,
    );
    let name_height = name.len() as f64 * style.line_height;
    let description_height = if description.lines.is_empty() {
        0.0
    } else {
        DESCRIPTION_GAP + description.height()
    };
    let bottom_top = y + height - 8.0 - name_height - description_height;
    let (text_x, top, anchor) = match look.name_at {
        NameAt::TopCenter => (center_x, y + 8.0, Anchor::Middle),
        NameAt::TopLeft | NameAt::TopMiddle | NameAt::TopRight => {
            let gap = if beside_icon {
                CONTAINER_ICON_NAME.y
            } else {
                4.0
            };
            let top = look
                .name_band
                .map_or(y + gap, |band| y + ((band - name_height) / 2.0).max(4.0));
            match look.name_at {
                NameAt::TopMiddle => (center_x, top, Anchor::Middle),
                NameAt::TopRight => (x + width - PADDING_X, top, Anchor::End),
                _ => (x + left, top, Anchor::Start),
            }
        }
        NameAt::BottomLeft => (x + PADDING_X, bottom_top, Anchor::Start),
        NameAt::BottomRight => (x + width - PADDING_X, bottom_top, Anchor::End),
        NameAt::BottomCenter => (center_x, bottom_top, Anchor::Middle),
    };
    let mut text = text_lines(&name, text_x, top, style, anchor);
    text.extend(text_lines(
        &description.lines,
        text_x,
        top + name_height + DESCRIPTION_GAP,
        description.style,
        anchor,
    ));
    let mut nodes = vec![Node::rect(
        element.rect,
        if look.square { 0.0 } else { 6.0 },
        Paint::fill_stroke(
            look.fill.clone().unwrap_or_else(|| colors.domains.clone()),
            border.clone(),
            look.stroke_width.unwrap_or(weight.width()),
        )
        .dashed(look.dashed.then_some((8.0, 4.0))),
    )];
    nodes.extend(colored(text, look.text_color.as_ref()));
    nodes.extend(look.icon.clone().map(|uri| Node::Icon {
        rect: Rect {
            x: x + CONTAINER_ICON.x,
            y: y + CONTAINER_ICON.y,
            ..CONTAINER_ICON
        },
        uri,
    }));
    nodes
}

/// One of the physical diagram's figures, its name under it.
fn draw_physical(
    element: &LookElement,
    figure: PhysicalFigure,
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let look = &element.look;
    let Rect { x, y, width, .. } = element.rect;
    let center_x = x + width / 2.0;
    let text_width = width - PADDING_X * 2.0;
    let border = border_of(element, colors);
    let size = figure.size();
    let name = wrap_text(&element.label, text_width, PHYSICAL_FIGURE_NAME, measure);
    let name_top = y + size.height + FIGURE_NAME_GAP;
    let detail = look
        .detail_color
        .clone()
        .unwrap_or_else(|| "#000000".into());
    // The shapes inside it in its border's colour; its text keeps the detail colour.
    let mut children = physical_figure(figure, look.border_color.as_ref().unwrap_or(&detail));
    children.extend(figure_text(figure, look.figure_text.as_ref(), &detail));
    let drawn = match (figure, &look.icon) {
        (PhysicalFigure::Icon, Some(uri)) => Node::Icon {
            rect: figure_rect(element.rect, figure),
            uri: uri.clone(),
        },
        _ => Node::group(
            Some(Point::new(round2(center_x - size.width / 2.0), round2(y))),
            Paint::fill_stroke(
                look.fill.clone().unwrap_or_else(|| BOX_FILL.into()),
                border.clone(),
                weight.width(),
            ),
            children,
        ),
    };
    let mut nodes = vec![drawn];
    // No background, so whatever is behind the name, such as its zone, shows through.
    nodes.extend(colored(
        text_lines(
            &name,
            center_x,
            name_top,
            PHYSICAL_FIGURE_NAME,
            Anchor::Middle,
        ),
        look.text_color.as_ref(),
    ));
    nodes
}

/// An actor, a database, a storage, or a file, its name under it.
fn draw_figure(
    element: &LookElement,
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let look = &element.look;
    let Rect { x, y, width, .. } = element.rect;
    let center_x = x + width / 2.0;
    let text_width = width - PADDING_X * 2.0;
    let border = border_of(element, colors);
    // The figure stays put and the name grows down, below the area when it takes two lines.
    let name = wrap_text(&element.label, text_width, FIGURE_NAME, measure);
    let top = component_figure_top(y, look.shape);
    let mut nodes = vec![Node::group(
        Some(Point::new(
            round2(center_x - actor::WIDTH / 2.0),
            round2(top),
        )),
        Paint::fill_stroke(
            look.fill.clone().unwrap_or_else(|| BOX_FILL.into()),
            border.clone(),
            weight.width(),
        ),
        component_figure(look.shape, look.agent, look.group),
    )];
    nodes.extend(text_lines(
        &name,
        center_x,
        top + actor::HEIGHT + FIGURE_NAME_GAP,
        FIGURE_NAME,
        Anchor::Middle,
    ));
    nodes
}

/// A box with a row for each of its attributes.
fn draw_with_attributes(
    element: &LookElement,
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let look = &element.look;
    let border = border_of(element, colors);
    let paint = Paint::fill_stroke(
        look.fill.clone().unwrap_or_else(|| BOX_FILL.into()),
        border.clone(),
        weight.width(),
    );
    let (divider, text) =
        crate::entity_attributes::draw_rows(element, &look.attributes, &border, measure);
    let mut nodes = vec![Node::rect(element.rect, 6.0, paint), divider];
    nodes.extend(colored(text, look.text_color.as_ref()));
    nodes
}

/// A box or a cloud, with its name and any description inside it.
fn draw_box(
    element: &LookElement,
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let look = &element.look;
    let Rect {
        x,
        y,
        width,
        height,
    } = element.rect;
    let center_x = x + width / 2.0;
    let text_width = width - PADDING_X * 2.0;
    let border = border_of(element, colors);
    let cloud = look.shape == Shape::Cloud;
    let inner = if cloud {
        width * (1.0 - CLOUD_TEXT_INSET * 2.0)
    } else {
        text_width
    };
    // A name in its own size keeps the usual spacing between lines.
    let name_style = match look.name_size {
        Some(size) => TextStyle {
            size,
            line_height: (size * 1.5).round(),
            ..NAME
        },
        None => NAME,
    };
    let name = wrap_text(&element.label, inner, name_style, measure);
    let description_style = description_style(look.description_size);
    let description = match element.description.as_deref() {
        Some(d) if !d.is_empty() => wrap_text(
            d,
            inner,
            if look.text_at_top {
                description_style.with_max_lines(1)
            } else {
                description_style
            },
            measure,
        ),
        _ => Vec::new(),
    };
    let gap = if description.is_empty() {
        0.0
    } else {
        DESCRIPTION_GAP
    };
    let content_height = name.len() as f64 * name_style.line_height
        + gap
        + description.len() as f64 * description_style.line_height;
    let top = if look.text_at_top {
        y + if cloud {
            12.0 + height * CLOUD_DROP * 2.0
        } else {
            6.0
        }
    } else {
        y + (height - content_height) / 2.0 + if cloud { height * CLOUD_DROP } else { 0.0 }
    };
    let paint = Paint::fill_stroke(
        look.fill.clone().unwrap_or_else(|| BOX_FILL.into()),
        border.clone(),
        weight.width(),
    );
    let outline = if cloud {
        Node::path(
            cloud_path(r(x + 1.0, y + 1.0, width - 2.0, height - 2.0)),
            paint,
        )
    } else {
        Node::rect(element.rect, 6.0, paint)
    };
    let mut text = text_lines(&name, center_x, top, name_style, Anchor::Middle);
    text.extend(text_lines(
        &description,
        center_x,
        top + name.len() as f64 * name_style.line_height + gap,
        description_style,
        Anchor::Middle,
    ));
    let mut nodes = vec![outline];
    nodes.extend(colored(text, look.text_color.as_ref()));
    nodes
}

/// A container's description, such as a domain's, as it's drawn under its name in a container
/// `width` wide: wrapped inside its padding to at most three lines, in a smaller font when it
/// needs more, and never cut short.
pub fn container_description(
    description: Option<&str>,
    width: f64,
    measure: &dyn MeasureText,
    size: Option<f64>,
) -> FittedText {
    fit_description(
        description,
        width - PADDING_X * 2.0,
        description_style(size),
        |size| (size * DESCRIPTION.line_height / DESCRIPTION.size).round(),
        measure,
    )
}

fn draw_section(
    element: &LookElement,
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let Rect {
        x,
        y,
        width,
        height,
    } = element.rect;
    let center_x = x + width / 2.0;
    let middle = y + height / 2.0;
    let line_width = weight.width();
    let left = x + line_width / 2.0;
    let right = x + width - line_width / 2.0;
    let name = wrap_text(
        &element.label,
        (width - SECTION_GAP * 4.0).max(0.0),
        SECTION_NAME,
        measure,
    )
    .into_iter()
    .next()
    .unwrap_or_default();
    let half = if name.is_empty() {
        0.0
    } else {
        measure.width(&name, SECTION_NAME.size, SECTION_NAME.weight) / 2.0 + SECTION_GAP
    };
    let f = |v: f64| fmt_num(round2(v));
    let d = format!(
        "M{} {}V{}M{} {}V{}M{} {}H{}M{} {}H{}",
        f(left),
        f(y + height / 4.0),
        f(y + height * 3.0 / 4.0),
        f(right),
        f(y + height / 4.0),
        f(y + height * 3.0 / 4.0),
        f(left),
        f(middle),
        f(center_x - half),
        f(center_x + half),
        f(middle),
        f(right)
    );
    let mut nodes = vec![Node::path(
        d,
        Paint {
            fill: Some("none".into()),
            // Its own colour when it has one, such as a conceptual section's name colour.
            stroke: Some(
                element
                    .look
                    .border_color
                    .clone()
                    .unwrap_or_else(|| colors.borders.clone()),
            ),
            stroke_width: Some(line_width),
            ..Paint::default()
        },
    )];
    let lines: Vec<String> = if name.is_empty() {
        Vec::new()
    } else {
        vec![name]
    };
    nodes.extend(colored(
        text_lines(
            &lines,
            center_x,
            middle - SECTION_NAME.line_height / 2.0,
            SECTION_NAME,
            Anchor::Middle,
        ),
        element.look.text_color.as_ref(),
    ));
    nodes
}
