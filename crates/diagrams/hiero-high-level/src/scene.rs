//! How a high level conceptual diagram is drawn: groups and blocks as rounded boxes in
//! their colours, solid or dashed, with their names in their own font size, and the arrows as
//! wide block arrows between them.

use std::collections::HashMap;

use hiero_core::engine::El;
use hiero_core::engine::{Engine, Laid};
use hiero_core::figures::actors;
use hiero_core::geometry::{Point, Rect, fmt_num, round2};
use hiero_core::look::{BACKGROUND, PADDING_X, TEXT, actors_figure, text_lines};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::name_size::{FittedText, fit_description, fit_description_where};
use hiero_core::routing::{ConnectionEnds, route_connections};
use hiero_core::scene::{Anchor, Node, Paint, Scene};
use hiero_core::text::{MeasureText, TextStyle, Weight, wrap_text};

use crate::model::{HighLevel, HighLevelKind};
use crate::rules::{NAME_PADDING, line_height};

/// The corner radius of blocks and groups.
pub const RADIUS: f64 = 8.0;
/// A dashed border's dashes and gaps.
pub const DASH: (f64, f64) = (8.0, 4.0);

/// An arrow's shaft is this wide, and its head this wide and this long.
pub const SHAFT_WIDTH: f64 = 16.0;
pub const HEAD_WIDTH: f64 = 36.0;
pub const HEAD_LENGTH: f64 = 18.0;
/// The space an arrow leaves between its ends and the elements it joins.
pub const ARROW_GAP: f64 = 6.0;
/// An arrow's fill and outline: light enough not to compete with what it joins.
pub const ARROW_FILL: &str = "#d9d9d9";
pub const ARROW_BORDER: &str = "#8c8c8c";

pub use hiero_core::name_size::{DESCRIPTION_SCALE, description_size};
/// The space between a name and the description under it.
pub const DESCRIPTION_GAP: f64 = 2.0;

/// Where an element's name sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamePlace {
    /// On one line across the top, in a group's header, above what it holds.
    Top,
    /// Wrapped, in the middle: a block's, or an empty group's.
    Middle,
    /// Wrapped, under the figures: actors'.
    Under,
}

/// How far below the top of their area actors' figures start, and how far below the figures
/// their name starts.
pub const ACTORS_TOP: f64 = 4.0;
pub const ACTORS_NAME_GAP: f64 = 6.0;

/// Where the name of `element` sits.
pub fn name_place(element: &Laid<HighLevel>) -> NamePlace {
    match element.el.kind {
        HighLevelKind::Group if element.child_count > 0 => NamePlace::Top,
        HighLevelKind::Actors => NamePlace::Under,
        _ => NamePlace::Middle,
    }
}

/// The text style of an element's name: bold, in its own size.
pub fn name_style(element: &Laid<HighLevel>) -> TextStyle {
    let size = f64::from(element.el.props.font_size_of(element.el.kind));
    TextStyle::new(size, Weight::Bold, line_height(size), 1)
}

/// The text style of an element's description: regular, a little smaller than its name.
pub fn description_style(element: &El<HighLevel>) -> TextStyle {
    let size = description_size(f64::from(element.props.font_size_of(element.kind)));
    TextStyle::new(size, Weight::Regular, line_height(size), 1)
}

/// A group's description as it's drawn in its header, under its name, in a group `width`
/// wide: wrapped inside its padding to at most three lines, in a smaller font when it needs
/// more, and never cut short.
pub fn header_description(
    element: &El<HighLevel>,
    width: f64,
    measure: &dyn MeasureText,
) -> FittedText {
    let description = element
        .description
        .as_deref()
        .filter(|_| element.kind == HighLevelKind::Group);
    fit_description(
        description,
        width - PADDING_X * 2.0,
        description_style(element),
        line_height,
        measure,
    )
}

/// The description of `element`, if it can have one and has some text.
pub(crate) fn description_of(element: &Laid<HighLevel>) -> Option<&str> {
    if !element.info.has_description {
        return None;
    }
    element
        .el
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
}

/// An element's text as it's drawn: its name's lines, its description's under them, and the
/// top of the first.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementText {
    pub name: Vec<String>,
    pub description: Vec<String>,
    /// The style the description is drawn in, smaller in a group's header if it needs more
    /// than three lines.
    pub small: TextStyle,
    pub top: f64,
}

impl ElementText {
    /// How tall the name and description are together.
    pub fn height(&self, name: TextStyle) -> f64 {
        let names = self.name.len() as f64 * name.line_height;
        if self.description.is_empty() {
            names
        } else {
            names + DESCRIPTION_GAP + self.description.len() as f64 * self.small.line_height
        }
    }
}

/// Where actors' name starts, under their figures, in their area `rect`.
pub(crate) fn names_top(rect: Rect) -> f64 {
    rect.y + ACTORS_TOP + actors::HEIGHT + ACTORS_NAME_GAP
}

/// Where actors' figures go in their area `rect`: centred across its top.
pub fn actors_at(rect: Rect) -> Point {
    Point::new(
        round2(rect.center().x - actors::WIDTH / 2.0),
        round2(rect.y + ACTORS_TOP),
    )
}

/// How many lines of `style` fit in `room`, at least `min`.
fn lines_in(room: f64, style: TextStyle, min: f64) -> usize {
    // At least `min` lines, however small the room.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let lines = (room / style.line_height).floor().max(min) as usize;
    lines
}

/// The text of `element` as it's drawn: at the top of a group that holds something, under
/// actors' figures, and in the middle otherwise, with any description under the name as far as
/// it fits (in a group's header, a line of it to a line).
pub fn element_text(element: &Laid<HighLevel>, measure: &dyn MeasureText) -> ElementText {
    let rect = element.rect;
    let style = name_style(element);
    let width = (rect.width - PADDING_X * 2.0).max(1.0);
    match name_place(element) {
        NamePlace::Top => {
            let name = wrap_text(&element.el.label, width, style, measure);
            // Any description under it in the header, wrapped, smaller if it needs to be.
            let fitted = header_description(&element.el, rect.width, measure);
            let mut text = ElementText {
                name,
                description: fitted.lines,
                small: fitted.style,
                top: 0.0,
            };
            text.top = rect.y + (element.header - text.height(style)) / 2.0;
            text
        }
        NamePlace::Middle | NamePlace::Under => {
            let under = name_place(element) == NamePlace::Under;
            let room = if under {
                rect.bottom() - names_top(rect) - NAME_PADDING
            } else {
                rect.height - NAME_PADDING * 2.0
            };
            let name = wrap_text(
                &element.el.label,
                width,
                style.with_max_lines(lines_in(room, style, 1.0)),
                measure,
            );
            let mut height = name.len() as f64 * style.line_height;
            let mut description = Vec::new();
            let mut small = description_style(&element.el);
            if element.el.kind == HighLevelKind::Group {
                // An empty group's description gets smaller until it fits the room under the
                // name, rather than being cut short.
                let left = room - height - DESCRIPTION_GAP;
                let fitted = fit_description_where(
                    description_of(element),
                    width,
                    small,
                    line_height,
                    measure,
                    |fitted| fitted.height() <= left,
                );
                if !fitted.lines.is_empty() {
                    height += DESCRIPTION_GAP + fitted.height();
                }
                description = fitted.lines;
                small = fitted.style;
            } else if let Some(text) = description_of(element) {
                let fits = lines_in(room - height - DESCRIPTION_GAP, small, 0.0);
                if fits > 0 {
                    description = wrap_text(text, width, small.with_max_lines(fits), measure);
                    height += DESCRIPTION_GAP + description.len() as f64 * small.line_height;
                }
            }
            ElementText {
                name,
                description,
                small,
                top: if under {
                    names_top(rect)
                } else {
                    rect.y + (rect.height - height) / 2.0
                },
            }
        }
    }
}

/// The nodes that draw an element: its box, its name, then any description.
fn element_nodes(element: &Laid<HighLevel>, measure: &dyn MeasureText, width: f64) -> Vec<Node> {
    let props = &element.el.props;
    let colors = props.color_of(element.el.kind).colors();
    let paint = Paint::fill_stroke(colors.fill, colors.border, width);
    let mut nodes = vec![if element.el.kind == HighLevelKind::Actors {
        actors_figure(actors_at(element.rect), paint)
    } else {
        Node::rect(
            element.rect,
            RADIUS,
            paint.dashed(props.dashed.then_some(DASH)),
        )
    }];
    let text = element_text(element, measure);
    let center = round2(element.rect.center().x);
    let style = name_style(element);
    nodes.extend(text_lines(
        &text.name,
        center,
        text.top,
        style,
        Anchor::Middle,
    ));
    if !text.description.is_empty() {
        nodes.extend(text_lines(
            &text.description,
            center,
            text.top + text.name.len() as f64 * style.line_height + DESCRIPTION_GAP,
            text.small,
            Anchor::Middle,
        ));
    }
    nodes
}

/// An arrow as it's drawn: between two points just off the elements it joins.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnArrow {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    pub from: Point,
    pub to: Point,
    pub two_way: bool,
}

/// Every arrow between its elements' facing sides, straight where they overlap, pulled back
/// from each end by `ARROW_GAP` unless that would leave too little of it.
pub fn drawn_arrows(eng: &Engine<HighLevel>, layout: &[Laid<HighLevel>]) -> Vec<DrawnArrow> {
    let rects: HashMap<ElementId, Rect> =
        layout.iter().map(|e| (e.el.id.clone(), e.rect)).collect();
    let ends: Vec<ConnectionEnds> = eng
        .connections()
        .iter()
        .map(|c| ConnectionEnds {
            id: c.id.clone(),
            source_id: c.source_id.clone(),
            target_id: c.target_id.clone(),
            manual_offset: None,
        })
        .collect();
    let routes = route_connections(&rects, &ends);
    eng.connections()
        .iter()
        .filter_map(|c| {
            let route = routes.get(&c.id)?;
            let (from, to) = (route.from, route.to);
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            let length = dx.hypot(dy);
            let heads = if c.props.two_way { 2.0 } else { 1.0 };
            let (from, to) = if length > ARROW_GAP * 2.0 + HEAD_LENGTH * heads {
                let (ux, uy) = (dx / length, dy / length);
                (
                    Point::new(from.x + ux * ARROW_GAP, from.y + uy * ARROW_GAP),
                    Point::new(to.x - ux * ARROW_GAP, to.y - uy * ARROW_GAP),
                )
            } else {
                (from, to)
            };
            Some(DrawnArrow {
                id: c.id.clone(),
                source_id: c.source_id.clone(),
                target_id: c.target_id.clone(),
                from,
                to,
                two_way: c.props.two_way,
            })
        })
        .collect()
}

/// The outline of a block arrow from `from` to `to`, with a head at `to`, and one at `from`
/// too when `two_way`. A head never takes more than half the arrow.
pub fn arrow_outline(from: Point, to: Point, two_way: bool) -> Vec<Point> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    if length <= f64::EPSILON {
        return Vec::new();
    }
    let (ux, uy) = (dx / length, dy / length);
    // To the arrow's left, looking from `from` to `to`.
    let (nx, ny) = (-uy, ux);
    let heads = if two_way { 2.0 } else { 1.0 };
    let head = HEAD_LENGTH.min(length / heads);
    let at = |along: f64, across: f64| {
        Point::new(
            round2(from.x + ux * along + nx * across),
            round2(from.y + uy * along + ny * across),
        )
    };
    let (shaft, wide) = (SHAFT_WIDTH / 2.0, HEAD_WIDTH / 2.0);
    let neck = length - head;
    let mut points = Vec::new();
    if two_way {
        points.extend([at(0.0, 0.0), at(head, wide), at(head, shaft)]);
    } else {
        points.extend([at(0.0, shaft)]);
    }
    points.extend([at(neck, shaft), at(neck, wide), at(length, 0.0)]);
    points.extend([at(neck, -wide), at(neck, -shaft)]);
    if two_way {
        points.extend([at(head, -shaft), at(head, -wide)]);
    } else {
        points.push(at(0.0, -shaft));
    }
    points
}

fn path_of(points: &[Point]) -> String {
    let mut d = String::new();
    for (i, p) in points.iter().enumerate() {
        d.push(if i == 0 { 'M' } else { 'L' });
        d.push_str(&format!("{} {}", fmt_num(p.x), fmt_num(p.y)));
    }
    d.push('Z');
    d
}

/// The area everything is drawn in.
pub(crate) fn bounds(layout: &[Laid<HighLevel>], arrows: &[DrawnArrow]) -> Rect {
    let points: Vec<Point> = layout
        .iter()
        .flat_map(|e| {
            let r = e.rect;
            [r.position(), Point::new(r.right(), r.bottom())]
        })
        .chain(
            arrows
                .iter()
                .flat_map(|a| arrow_outline(a.from, a.to, a.two_way)),
        )
        .collect();
    if points.is_empty() {
        return Rect::default();
    }
    let left = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let top = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let right = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let bottom = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    Rect::new(left, top, right - left, bottom - top)
}

/// The diagram drawn from `layout`, such as the engine's, or one being dragged.
pub fn scene_of(eng: &Engine<HighLevel>, layout: &[Laid<HighLevel>]) -> Scene {
    let width = eng.line_weight().width();
    let mut nodes: Vec<Node> = layout
        .iter()
        .flat_map(|e| element_nodes(e, eng.measure(), width))
        .collect();
    let arrows = drawn_arrows(eng, layout);
    for a in arrows.iter().filter(|a| eng.draws_arrow(&a.id)) {
        let outline = arrow_outline(a.from, a.to, a.two_way);
        if !outline.is_empty() {
            nodes.push(Node::path(
                path_of(&outline),
                Paint::fill_stroke(ARROW_FILL, ARROW_BORDER, width),
            ));
        }
    }
    Scene {
        nodes,
        bounds: bounds(layout, &arrows),
        text_color: TEXT.into(),
        marker_color: ARROW_BORDER.into(),
        background: BACKGROUND.into(),
    }
}

/// The diagram as it's stored, drawn.
pub fn scene(eng: &Engine<HighLevel>) -> Scene {
    scene_of(eng, eng.layout())
}

#[cfg(test)]
mod tests;
