//! How elements and arrows are drawn, shared by the conceptual and physical diagrams: boxes,
//! clouds, regions, sections, and figures with their names, and arrows with their text and
//! boxes. Builds a [`Scene`]. A port of the prototype's `utils/diagram-svg.ts`.

mod arrows;
mod elements;
mod figures;
mod types;

pub use arrows::{
    ARROW_LABEL_LINE_HEIGHT, ARROW_LABEL_WRAP_WIDTH, arrow_label_lines, draw_arrows,
    label_text_lines, routed_line,
};
pub use elements::{
    box_text_height, container_description, description_style, draw_element, text_lines,
};
pub use figures::{
    FIGURE_BADGE_CLEARANCE, FIGURE_BADGE_GAP, FIGURE_BADGE_MIN_WIDTH, FIGURE_BADGE_PADDING_X,
    HOVER_EXTRA_WIDTH, LINK_MARK_BOLD_WIDTH, LINK_MARK_GAP, LINK_MARK_INSET, LINK_MARK_SIZE,
    LINK_MARK_WIDTH, actors_figure, component_name_bottom, figure_badge_rect, figure_name_bottom,
    link_mark, link_mark_corner, physical_figure, physical_figure_bounds,
};
#[allow(unused_imports, reason = "kept for crate-internal callers and docs")]
pub(crate) use figures::{actor_figure, actor_group_figure};
pub use types::{
    ANNOTATION_DASH, ARROW_LABEL_SIZE, ARROWS, ASYNC_DASH, ArrowJoin, ArrowLook, ArrowTag,
    ArrowText, BACKGROUND, BOX_FILL, CAPTION, CAPTION_LINE_CHARS, CAPTION_MARGIN,
    CAPTION_TECHNOLOGY, CONTAINER_ICON, CONTAINER_ICON_NAME, CONTAINER_NAME, CORNER_NAME,
    CORNER_RADIUS, Caption, DESCRIPTION, DESCRIPTION_GAP, DiagramColors, FIGURE_NAME, LabelPart,
    Look, LookElement, NAME, NameAt, PADDING_X, PHYSICAL_FIGURE_NAME, SECTION_GAP, SECTION_NAME,
    Shape, TEXT, text_box,
};

use crate::geometry::Rect;
use crate::model::LineWeight;
use crate::scene::{Node, Paint, Scene};
use crate::text::MeasureText;

/// The area elements and arrows cover.
pub fn bounds_of(elements: &[LookElement], arrows: &[ArrowLook]) -> Rect {
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    let mut add = |rect: &Rect| {
        xs.extend([rect.x, rect.right()]);
        ys.extend([rect.y, rect.bottom()]);
    };
    for e in elements {
        // A C4 person's or robot's circle stands half above its box.
        let above = match e.look.shape {
            Shape::C4(shape) if shape.has_figure_circle() => crate::c4::PERSON_CIRCLE_RADIUS,
            _ => 0.0,
        };
        add(&Rect::new(
            e.rect.x,
            e.rect.y - above,
            e.rect.width,
            e.rect.height + above,
        ));
    }
    for a in arrows {
        for rect in [
            a.connector.as_ref().map(|c| c.1),
            a.transformation.as_ref().map(|t| t.1),
            a.tag.as_ref().map(|t| t.rect),
        ]
        .into_iter()
        .flatten()
        {
            add(&rect);
        }
    }
    for a in arrows {
        xs.extend([a.from.x, a.to.x]);
        ys.extend([a.from.y, a.to.y]);
        if let Some(g) = &a.geometry {
            xs.extend([g.bounds.x, g.bounds.right()]);
            ys.extend([g.bounds.y, g.bounds.bottom()]);
        }
    }
    if xs.is_empty() {
        return Rect::default();
    }
    let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

/// Draws a diagram: elements in the order given (containers before their children), with
/// lines as thick as `weight`, then arrows with their text and boxes on top.
pub fn draw_diagram(
    elements: &[LookElement],
    arrows: &[ArrowLook],
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Scene {
    let mut nodes: Vec<Node> = Vec::new();
    for e in elements.iter().filter(|e| !e.look.on_top) {
        nodes.extend(draw_element(e, measure, colors, weight));
    }
    for e in elements.iter().filter(|e| e.look.outline_on_top) {
        nodes.push(Node::rect(
            e.rect,
            if e.look.square { 0.0 } else { 6.0 },
            Paint {
                fill: Some("none".into()),
                stroke: Some(colors.borders.clone()),
                stroke_width: Some(e.look.stroke_width.unwrap_or(weight.width())),
                ..Paint::default()
            },
        ));
    }
    for e in elements.iter().filter(|e| e.look.on_top) {
        nodes.extend(draw_element(e, measure, colors, weight));
    }
    nodes.extend(draw_arrows(elements, arrows, measure, colors, weight));
    Scene {
        nodes,
        bounds: bounds_of(elements, arrows),
        text_color: TEXT.into(),
        marker_color: colors.lines.clone(),
        background: BACKGROUND.into(),
    }
}

#[cfg(test)]
mod tests;
