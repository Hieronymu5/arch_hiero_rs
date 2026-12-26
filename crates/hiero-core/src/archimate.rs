//! ArchiMate 4's shapes: square boxes for structure, rounded ones for behaviour, chamfered ones
//! for motivation, a dashed frame for a grouping, and a dot for a junction, each element with
//! its type's symbol in its top-right corner. A port of the prototype's `utils/archimate-shapes.ts`.
//!
//! The scene and the draw.io file both come from here, so the editor, the SVG export, and
//! draw.io agree.

mod drawio;
mod icons;
mod symbols;

pub use drawio::drawio_cell;
pub use icons::{ArchimateIcon, Part, PartFill, palette_icon};
pub use symbols::{BELOW_NAME, OutlinePart, Symbol, outline_parts};

use crate::geometry::{Point, Rect, fmt_num, round2};
use crate::look::{LookElement, text_lines};
use crate::model::LineWeight;
use crate::routing::Side;
use crate::scene::{Anchor, Node, Paint};
use crate::text::{MeasureText, TextStyle, Weight, wrap_text};

use symbols::{grouping_tab, symbol_edge_point, symbol_height, symbol_parts};

/// How big a corner symbol is, in pixels, square.
pub const ICON_SIZE: f64 = 16.0;
/// How far a corner symbol is from the element's top and right.
pub const ICON_INSET: f64 = 6.0;
/// How big a motivation box's cut corners are.
pub const CHAMFER: f64 = 8.0;
/// How thick a symbol's lines are.
pub const ICON_LINE: f64 = 1.25;
/// An element's name: 13 px, regular, up to four lines.
pub const NAME: TextStyle = TextStyle::new(13.0, Weight::Regular, 17.0, 4);
/// The name along the top of an element holding others: one line.
pub const HEADER_NAME: TextStyle = TextStyle::new(13.0, Weight::Regular, 17.0, 1);
/// A domain letter's size.
pub const LETTER_SIZE: f64 = 11.0;

/// An element's outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchimateShape {
    /// Structure: actors, interfaces, objects, nodes, and the like.
    Square,
    /// Behaviour: processes, functions, events, services, and the like.
    Rounded,
    /// Motivation: stakeholders, goals, principles, and the like.
    Chamfered,
    /// A dashed frame, named along its top.
    Grouping,
    /// A filled dot where relationships join: an And junction.
    JunctionAnd,
    /// An open dot: an Or junction.
    JunctionOr,
    /// The element's own symbol, drawn whole in place of a box, as ArchiMate allows for some
    /// kinds.
    Symbol(Symbol),
}

impl ArchimateShape {
    pub const fn is_junction(self) -> bool {
        matches!(self, Self::JunctionAnd | Self::JunctionOr)
    }
}

/// What an element is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchimateFigure {
    pub shape: ArchimateShape,
    pub icon: Option<ArchimateIcon>,
    /// Its domain's letter in its top-left corner, such as B for business, when the diagram
    /// shows them.
    pub letter: Option<char>,
    /// Whether it holds other elements: its name moves to its top.
    pub holds: bool,
    /// What draw.io's ArchiMate 3 shapes call its kind, its `appType`, such as `comp`.
    pub app_type: &'static str,
}

fn n(v: f64) -> String {
    fmt_num(round2(v))
}

/// The outline of an element `width` by `height`, from its top-left corner, inset by half
/// its line so the line stays inside it.
pub fn outline(shape: ArchimateShape, width: f64, height: f64, line: f64) -> String {
    if let ArchimateShape::Symbol(symbol) = shape {
        return symbol_parts(symbol, width, height, line).swap_remove(0).d;
    }
    let half = line / 2.0;
    let (x0, y0) = (half, half);
    let x1 = (x0 + 1.0).max(width - half);
    let y1 = (y0 + 1.0).max(height - half);
    let (w, h) = (x1 - x0, y1 - y0);
    match shape {
        ArchimateShape::Square | ArchimateShape::Grouping => {
            format!("M{} {} H{} V{} H{} Z", n(x0), n(y0), n(x1), n(y1), n(x0))
        }
        ArchimateShape::Rounded => {
            let r = 10f64.min(w / 2.0).min(h / 2.0);
            format!(
                "M{} {} H{} A{r} {r} 0 0 1 {} {} V{} A{r} {r} 0 0 1 {} {} H{} A{r} {r} 0 0 1 {} {} V{} A{r} {r} 0 0 1 {} {} Z",
                n(x0 + r),
                n(y0),
                n(x1 - r),
                n(x1),
                n(y0 + r),
                n(y1 - r),
                n(x1 - r),
                n(y1),
                n(x0 + r),
                n(x0),
                n(y1 - r),
                n(y0 + r),
                n(x0 + r),
                n(y0),
                r = n(r),
            )
        }
        ArchimateShape::Chamfered => {
            let c = CHAMFER.min(w / 4.0).min(h / 4.0);
            format!(
                "M{} {} H{} L{} {} V{} L{} {} H{} L{} {} V{} Z",
                n(x0 + c),
                n(y0),
                n(x1 - c),
                n(x1),
                n(y0 + c),
                n(y1 - c),
                n(x1 - c),
                n(y1),
                n(x0 + c),
                n(x0),
                n(y1 - c),
                n(y0 + c),
            )
        }
        ArchimateShape::JunctionAnd | ArchimateShape::JunctionOr => {
            let (cx, cy) = (width / 2.0, height / 2.0);
            let r = 2f64.max(width.min(height) / 2.0 - half);
            format!(
                "M{} {} A{r} {r} 0 1 0 {} {} A{r} {r} 0 1 0 {} {} Z",
                n(cx - r),
                n(cy),
                n(cx + r),
                n(cy),
                n(cx - r),
                n(cy),
                r = n(r),
            )
        }
        ArchimateShape::Symbol(_) => unreachable!("drawn by symbol_parts"),
    }
}

/// Where the corner symbol goes in an element `width` wide, from its top-left corner: a
/// motivation box's further in, clear of its cut corner.
pub fn icon_origin(shape: ArchimateShape, width: f64) -> Point {
    let chamfered = shape == ArchimateShape::Chamfered;
    let right = ICON_INSET + if chamfered { 4.0 } else { 0.0 };
    let top = ICON_INSET + if chamfered { 2.0 } else { 0.0 };
    Point::new(4f64.max(width - ICON_SIZE - right), top)
}

/// Where the mark saying an element opens a diagram goes in `rect`, its top-left corner, clear
/// of the corner symbol and of a symbol's lines: in the bottom-right corner of a box that has a
/// symbol (further in on a motivation box), and on each symbol where it has room.
pub fn link_mark_at(shape: ArchimateShape, rect: Rect, has_icon: bool) -> Point {
    use crate::look::{LINK_MARK_INSET as INSET, LINK_MARK_SIZE as SIZE};
    let (width, height) = (rect.width, rect.height);
    let bottom_corner = |right: f64, bottom: f64| {
        Point::new(
            4f64.max(width - right - SIZE),
            4f64.max(height - bottom - SIZE),
        )
    };
    let at = if has_icon {
        let chamfered = shape == ArchimateShape::Chamfered;
        bottom_corner(
            INSET + if chamfered { 4.0 } else { 0.0 },
            INSET + if chamfered { 2.0 } else { 0.0 },
        )
    } else {
        match shape {
            ArchimateShape::Symbol(Symbol::Grouping) => {
                let (_, tab) = grouping_tab(width, height);
                Point::new(width - INSET - SIZE, 2f64.max((tab - SIZE - 3.0).round()))
            }
            ArchimateShape::Symbol(Symbol::Oval) => Point::new(width - SIZE, 2.0),
            ArchimateShape::Symbol(Symbol::Cloud) => Point::new(width - SIZE + 2.0, -2.0),
            ArchimateShape::Symbol(Symbol::Service | Symbol::Event | Symbol::ValueStream) => {
                Point::new(width - SIZE + 2.0, 0.0)
            }
            ArchimateShape::Symbol(Symbol::Process | Symbol::Function) => {
                Point::new(width - SIZE, 0.0)
            }
            ArchimateShape::Symbol(Symbol::Role) => {
                let rx = 14f64.min(width * 0.14);
                Point::new(4f64.max((width - rx - SIZE - 3.0).round()), INSET)
            }
            ArchimateShape::Symbol(Symbol::Object) => {
                let bar = 15f64.min(height * 0.22);
                Point::new(width - INSET - SIZE, bar.round() + 5.0)
            }
            ArchimateShape::Symbol(Symbol::Node) => {
                let d = 14f64.min(width * 0.12).min(height * 0.22);
                Point::new(
                    4f64.max((width - d - INSET - SIZE).round()),
                    d.round() + INSET,
                )
            }
            ArchimateShape::Symbol(Symbol::Facility) => {
                let roof = 20f64.min(height * 0.26);
                Point::new(width - INSET - SIZE, roof.round() + 4.0)
            }
            ArchimateShape::Symbol(Symbol::Artifact) => bottom_corner(INSET, INSET),
            _ => Point::new(width - INSET - SIZE, INSET),
        }
    };
    Point::new(rect.x + at.x, rect.y + at.y)
}

/// Where a domain letter's baseline starts, from the element's top-left corner.
pub fn letter_origin(shape: ArchimateShape) -> Point {
    let (x, y) = match shape {
        ArchimateShape::Chamfered => (10.0, 16.0),
        ArchimateShape::Symbol(symbol) => match symbol {
            Symbol::Component | Symbol::Event | Symbol::ValueStream => (14.0, 15.0),
            Symbol::Node => (7.0, 27.0),
            Symbol::Object | Symbol::Product | Symbol::Process => (7.0, 28.0),
            Symbol::Facility => (7.0, 31.0),
            Symbol::Service => (20.0, 16.0),
            Symbol::Role => (34.0, 16.0),
            Symbol::Oval => (28.0, 22.0),
            Symbol::Cloud => (46.0, 20.0),
            Symbol::Function => (10.0, 28.0),
            Symbol::Grouping => (7.0, 41.0),
            _ => (7.0, 15.0),
        },
        _ => (7.0, 15.0),
    };
    Point::new(x, y)
}

/// Where an arrow end at `point` on `side` of an element at `rect` is drawn: on a junction's
/// circle, or clear of a motivation box's cut corners.
pub fn edge_point(shape: ArchimateShape, rect: Rect, side: Side, point: Point) -> Point {
    match shape {
        ArchimateShape::JunctionAnd | ArchimateShape::JunctionOr => {
            let c = rect.center();
            let r = rect.width.min(rect.height) / 2.0;
            let (dx, dy) = (point.x - c.x, point.y - c.y);
            let d = dx.hypot(dy);
            if d < 0.5 {
                return match side {
                    Side::Left => Point::new(c.x - r, c.y),
                    Side::Right => Point::new(c.x + r, c.y),
                    Side::Top => Point::new(c.x, c.y - r),
                    Side::Bottom => Point::new(c.x, c.y + r),
                };
            }
            Point::new(round2(c.x + dx / d * r), round2(c.y + dy / d * r))
        }
        ArchimateShape::Chamfered => {
            let c = CHAMFER.min(rect.width / 4.0).min(rect.height / 4.0);
            if matches!(side, Side::Top | Side::Bottom) {
                Point::new(round2(point.x.clamp(rect.x + c, rect.right() - c)), point.y)
            } else {
                Point::new(
                    point.x,
                    round2(point.y.clamp(rect.y + c, rect.bottom() - c)),
                )
            }
        }
        ArchimateShape::Symbol(symbol) => symbol_edge_point(symbol, rect, side, point),
        _ => point,
    }
}

/// Where a line's top is for its baseline to be at `baseline`, as the prototype places it.
fn top_for_baseline(baseline: f64, style: TextStyle) -> f64 {
    baseline - (style.line_height - style.size) / 2.0 - style.size * 0.8
}

/// An element's name laid out: its lines, their style, where the first one's top is, and
/// the middle they're centred on, from the element's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct NameLayout {
    pub lines: Vec<String>,
    pub style: TextStyle,
    pub top: f64,
    pub center: f64,
}

/// The name's lines and where they go: across the top of one holding others, under a small
/// symbol, in a grouping symbol's tab, else centred, clear of the corner symbol or inside the
/// symbol. A junction shows none.
pub fn name_lines(
    figure: ArchimateFigure,
    width: f64,
    height: f64,
    label: &str,
    measure: &dyn MeasureText,
) -> NameLayout {
    let none = NameLayout {
        lines: Vec::new(),
        style: NAME,
        top: 0.0,
        center: width / 2.0,
    };
    if figure.shape.is_junction() || label.trim().is_empty() {
        return none;
    }
    let symbol = match figure.shape {
        ArchimateShape::Symbol(symbol) => Some(symbol),
        _ => None,
    };
    if symbol.is_some_and(Symbol::label_below) {
        let style = BELOW_NAME;
        let sym = symbol_height(height);
        let room = style.line_height.max(height - sym - 2.0);
        let fits = ((room / style.line_height).floor() as usize).clamp(1, 2);
        let lines = wrap_text(
            label,
            40f64.max(width - 8.0),
            style.with_max_lines(fits),
            measure,
        );
        let block = lines.len() as f64 * style.line_height;
        return NameLayout {
            lines,
            style,
            top: sym + (room - block) / 2.0,
            center: width / 2.0,
        };
    }
    if symbol == Some(Symbol::Grouping) {
        let (tw, th) = grouping_tab(width, height);
        let lines = wrap_text(label, 24f64.max(tw - 14.0), HEADER_NAME, measure);
        return NameLayout {
            lines,
            style: HEADER_NAME,
            top: top_for_baseline(th / 2.0 + HEADER_NAME.size * 0.35, HEADER_NAME),
            center: tw / 2.0,
        };
    }
    if figure.holds {
        let baseline = match symbol {
            Some(Symbol::Node) => 30.0,
            Some(Symbol::Object | Symbol::Product) => 32.0,
            Some(Symbol::Process) => 14f64.min(height * 0.2) + 18.0,
            Some(Symbol::Facility) => 36.0,
            _ => 21.0,
        };
        let side = if matches!(symbol, Some(Symbol::Component | Symbol::Node)) {
            26.0
        } else {
            ICON_SIZE + ICON_INSET + 10.0
        };
        let lines = wrap_text(label, 40f64.max(width - side * 2.0), HEADER_NAME, measure);
        return NameLayout {
            lines,
            style: HEADER_NAME,
            top: top_for_baseline(baseline, HEADER_NAME),
            center: width / 2.0,
        };
    }
    // Room either side, and clear of the top and the bottom: a strip along the top keeps
    // several lines clear of the corner symbol.
    let (mut left, mut right) = (14.0, 14.0);
    let mut clear = if height >= 72.0 { 14.0 } else { 6.0 };
    let mut bottom = 6.0;
    match figure.shape {
        ArchimateShape::Chamfered => (left, right) = (20.0, 20.0),
        ArchimateShape::Symbol(symbol) => match symbol {
            Symbol::Oval => (left, right, clear, bottom) = (24.0, 24.0, 10.0, 10.0),
            Symbol::Cloud => {
                (left, right, clear, bottom) =
                    ((width * 0.25).round(), 16.0, 10.0, (height * 0.22).round());
            }
            Symbol::Service => (left, right, clear, bottom) = (22.0, 22.0, 8.0, 8.0),
            Symbol::Role => {
                (left, right, clear, bottom) = (
                    34f64.min((width * 0.22).round()),
                    18f64.min((width * 0.12).round()),
                    8.0,
                    8.0,
                );
            }
            Symbol::Event => (left, right, clear, bottom) = (24.0, 22.0, 8.0, 8.0),
            Symbol::ValueStream => (left, right, clear, bottom) = (28.0, 22.0, 8.0, 8.0),
            Symbol::Process => {
                let step = 14f64.min(height * 0.2);
                (left, right, clear, bottom) = (
                    10.0,
                    36f64.min((width * 0.26).round()),
                    step + 2.0,
                    step + 2.0,
                );
            }
            Symbol::Function => {
                (left, right, clear, bottom) = (
                    12.0,
                    12.0,
                    20f64.min(height * 0.28),
                    14f64.min(height * 0.18),
                );
            }
            Symbol::Object | Symbol::Product => (clear, bottom) = (18f64.min(height * 0.24), 6.0),
            Symbol::Component => (left, right, clear) = (22.0, 10.0, 8.0),
            Symbol::Node => (left, right, clear) = (10.0, 20.0, 18f64.min(height * 0.24)),
            Symbol::Device => (clear, bottom) = (6.0, 18f64.min(height * 0.24)),
            Symbol::Facility => (clear, bottom) = (22f64.min(height * 0.28), 6.0),
            Symbol::Artifact => (left, right, clear) = (10.0, 22.0, 10.0),
            Symbol::Deliverable => (clear, bottom) = (8.0, 16f64.min(height * 0.2)),
            _ => {}
        },
        _ => {}
    }
    let room = NAME.line_height.max(height - clear - bottom);
    let fits = ((room / NAME.line_height).floor() as usize).clamp(1, 4);
    let lines = wrap_text(
        label,
        40f64.max(width - left - right),
        NAME.with_max_lines(fits),
        measure,
    );
    let block = lines.len() as f64 * NAME.line_height;
    NameLayout {
        lines,
        style: NAME,
        top: clear + (room - block) / 2.0,
        center: left + (width - left - right) / 2.0,
    }
}

/// An element drawn: its outline in its fill, its domain letter, its symbol, and its name.
pub fn draw(
    element: &LookElement,
    figure: ArchimateFigure,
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
    let fill = look.fill.clone().unwrap_or_else(|| "#ffffff".into());
    let width = look.stroke_width.unwrap_or_else(|| weight.width());
    let outline_fill = match figure.shape {
        ArchimateShape::Grouping => "none".to_owned(),
        ArchimateShape::JunctionAnd => border.clone(),
        ArchimateShape::JunctionOr => "#ffffff".to_owned(),
        _ => fill,
    };
    let mut nodes: Vec<Node> = outline_parts(figure.shape, rect.width, rect.height, width)
        .into_iter()
        .map(|part| {
            let fill = match part.fill {
                PartFill::Fill => outline_fill.clone(),
                PartFill::Solid => border.clone(),
                PartFill::None => "none".to_owned(),
            };
            Node::path(
                part.d,
                Paint {
                    dash: part.dashed.then_some((6.0, 4.0)),
                    ..Paint::fill_stroke(fill, border.clone(), width)
                },
            )
        })
        .collect();
    if let Some(letter) = figure.letter {
        let at = letter_origin(figure.shape);
        nodes.push(Node::Text {
            at,
            anchor: Anchor::Start,
            size: LETTER_SIZE,
            weight: Weight::SemiBold,
            text: letter.to_string(),
            fill: Some(border.clone()),
            halo: None,
        });
    }
    if let Some(icon) = figure.icon {
        let parts = icon
            .parts()
            .iter()
            .map(|part| {
                Node::path(
                    part.d,
                    Paint {
                        dash: part.dashed.then_some((2.5, 2.0)),
                        ..Paint::fill_stroke(
                            if part.fill == PartFill::Solid {
                                border.clone()
                            } else {
                                "none".into()
                            },
                            border.clone(),
                            part.stroke_width.unwrap_or(ICON_LINE),
                        )
                    },
                )
            })
            .collect();
        nodes.push(Node::group(
            Some(icon_origin(figure.shape, rect.width)),
            Paint::default(),
            parts,
        ));
    }
    let name = name_lines(figure, rect.width, rect.height, &element.label, measure);
    if !name.lines.is_empty() {
        let text = text_lines(
            &name.lines,
            name.center,
            name.top,
            name.style,
            Anchor::Middle,
        );
        nodes.push(Node::group(
            None,
            look.text_color
                .clone()
                .map_or_else(Paint::default, Paint::fill),
            text,
        ));
    }
    vec![Node::group(
        Some(Point::new(rect.x, rect.y)),
        Paint::default(),
        nodes,
    )]
}

#[cfg(test)]
mod tests;
