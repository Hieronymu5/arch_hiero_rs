//! The flowchart's shapes (ISO 5807): a pill for a start or an end, a box for a process, a
//! diamond for a decision, a parallelogram for input or output, a box with doubled sides for a
//! subprocess, a page with a wavy bottom for a document, a cylinder for a data store, a
//! trapezoid for a manual step, a D for a delay, a circle for a connector, and a page with a
//! folded corner for a note. Each shows its name inside it.
//!
//! The scene and the draw.io file both come from here, so the editor, the SVG export, and
//! draw.io agree.

use crate::export::drawio::{Style, cell, rect_attributes};
use crate::export::svg::escape_xml;
use crate::geometry::{Point, Rect, fmt_num, round2};
use crate::look::{LINK_MARK_INSET, LINK_MARK_SIZE, LookElement, PADDING_X, TEXT, text_lines};
use crate::model::LineWeight;
use crate::routing::Side;
use crate::scene::{Anchor, Node, Paint};
use crate::text::{MeasureText, TextStyle, Weight, wrap_text};

/// What a flowchart element is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowShape {
    /// A pill, with fully round ends: a start or an end.
    Terminal,
    /// A box with slightly round corners: a process.
    Process,
    /// A diamond: a decision.
    Decision,
    /// A parallelogram leaning right: input or output.
    InputOutput,
    /// A box with a second line inside each side: a subprocess.
    Subprocess,
    /// A page with a wavy bottom: a document.
    Document,
    /// A cylinder: a data store.
    DataStore,
    /// A trapezoid, wide at the top: a manual step.
    Manual,
    /// A D, flat on its left and round on its right: a delay.
    Delay,
    /// A circle: a connector to another place in the flow.
    Connector,
    /// A page with its top-right corner folded: a note.
    Note,
}

/// A step's name, inside its shape.
pub const NAME: TextStyle = TextStyle::new(14.0, Weight::SemiBold, 18.0, 3);
/// A note's text, from its top-left corner.
pub const NOTE_TEXT: TextStyle = TextStyle::new(13.0, Weight::Regular, 17.0, 8);
/// A connector's label, in its circle.
pub const CONNECTOR_TEXT: TextStyle = TextStyle::new(14.0, Weight::Bold, 18.0, 1);
/// A process's corners.
pub const PROCESS_RADIUS: f64 = 4.0;
/// How far a subprocess's inner lines are from its sides.
pub const SUBPROCESS_INSET: f64 = 12.0;
/// How far a parallelogram or trapezoid slants, at most.
pub const SLANT: f64 = 20.0;
/// How deep a document's wave is, at most.
pub const WAVE: f64 = 10.0;
/// How tall the ellipses at a data store's top and bottom are, at most (half their height).
pub const CYLINDER_RY: f64 = 10.0;
/// How much nearer the corner a step's link mark sits than other types' marks, up and to
/// the right.
pub const NUDGE: f64 = 2.0;
/// How far a connector's mark, which sits off its corner, is from it each way.
pub const LINK_MARK_CLEAR: f64 = 2.0;
/// A note's folded corner, at most.
pub const NOTE_FOLD: f64 = 14.0;

fn f(v: f64) -> String {
    fmt_num(round2(v))
}

/// How far a parallelogram or trapezoid in `rect` slants.
pub fn slant(rect: Rect) -> f64 {
    SLANT.min(rect.width / 4.0).max(0.0)
}

/// How deep a document's wave in `rect` is.
pub fn wave(rect: Rect) -> f64 {
    WAVE.min(rect.height / 8.0).max(0.0)
}

/// Half the height of a data store's ellipses in `rect`.
pub fn cylinder_ry(rect: Rect) -> f64 {
    CYLINDER_RY.min(rect.height / 6.0).max(0.0)
}

/// The radius of a pill's ends, or of a delay's round side, in `rect`.
fn end_radius(rect: Rect) -> f64 {
    (rect.height / 2.0).min(rect.width / 2.0).max(0.0)
}

/// A note's folded corner in `rect`.
pub fn note_fold(rect: Rect) -> f64 {
    NOTE_FOLD
        .min(rect.width / 4.0)
        .min(rect.height / 4.0)
        .max(0.0)
}

/// How far in from the edge of a round end `r` across a point `offset` from its middle is.
fn round_depth(r: f64, offset: f64) -> f64 {
    if r <= 0.0 {
        return 0.0;
    }
    let t = (offset / r).clamp(-1.0, 1.0);
    r * (1.0 - (1.0 - t * t).sqrt())
}

/// A link mark's top-left corner at whole pixels, moved left and down (into a top-right
/// corner, away from its lines), so its thin lines aren't smeared over two pixels and drawn
/// looking thicker than on other shapes.
fn snap_inward(x: f64, y: f64) -> Point {
    Point::new(x.floor(), y.ceil())
}

impl FlowShape {
    /// Where the mark that says a step drawn in `rect` opens a diagram goes (its top-left
    /// corner): inside the shape's top-right corner, kept `NUDGE` closer to its lines than
    /// the usual `LINK_MARK_INSET`, so it sits snug in the corner, so it moves in past a subprocess's inner line, a slant, a round end, a
    /// cylinder's rim, or a note's fold. A connector is too small to hold it beside its
    /// letter, so its mark sits off its corner.
    pub fn link_mark_at(self, rect: Rect) -> Point {
        const GAP: f64 = LINK_MARK_INSET - NUDGE;
        const SIZE: f64 = LINK_MARK_SIZE;
        let corner = |right_inset: f64, top: f64| {
            Point::new(rect.right() - right_inset - GAP - SIZE, rect.y + top)
        };
        match self {
            Self::Process | Self::Document => corner(0.0, GAP),
            Self::Subprocess => corner(SUBPROCESS_INSET.min(rect.width / 4.0), GAP),
            // The right side slants in going down, so at the mark's lower edge it's in by
            // this much.
            Self::InputOutput | Self::Manual => {
                let across = if rect.height > 0.0 {
                    slant(rect) * (GAP + SIZE) / rect.height
                } else {
                    0.0
                };
                corner(across, GAP)
            }
            Self::Note => corner(note_fold(rect), GAP),
            Self::DataStore => Point::new(
                rect.right() - GAP - SIZE,
                rect.y + cylinder_ry(rect) * 2.0 + GAP / 2.0,
            ),
            // In a pill's round right end, or a delay's round side, the mark's top-right
            // corner sits on the diagonal from the curve's middle, far enough in that the
            // whole mark clears the curve.
            Self::Terminal | Self::Delay => {
                let r = end_radius(rect);
                let reach = (r - GAP) * std::f64::consts::FRAC_1_SQRT_2;
                snap_inward(rect.right() - r + reach - SIZE, rect.center().y - reach)
            }
            // Centred on the middle of the upper-right slant, moved straight in from it
            // until its nearest corner (the top-right one) is `GAP` clear.
            Self::Decision => {
                let (half_w, half_h) = (rect.width / 2.0, rect.height / 2.0);
                let length = half_w.hypot(half_h);
                if length == 0.0 {
                    return rect.center();
                }
                // The slant's outward normal: right and up.
                let (nx, ny) = (half_h / length, -half_w / length);
                let half = SIZE / 2.0;
                let corner = half * (nx - ny);
                let inward = GAP + corner;
                let middle = (rect.x + half_w * 1.5, rect.y + half_h / 2.0);
                snap_inward(middle.0 - nx * inward - half, middle.1 - ny * inward - half)
            }
            Self::Connector => Point::new(
                rect.right() + LINK_MARK_CLEAR,
                rect.y - SIZE - LINK_MARK_CLEAR,
            ),
        }
    }

    /// The part of `rect` its text is centred in (for a note, starts in), clear of its
    /// outline.
    pub fn text_area(self, rect: Rect) -> Rect {
        let (left, top, right, bottom) = match self {
            Self::Terminal => {
                let r = end_radius(rect) / 2.0;
                (r, 0.0, r, 0.0)
            }
            Self::Process => (0.0, 0.0, 0.0, 0.0),
            // The middle of the diamond, where a line or two fits between its slants.
            Self::Decision => (
                rect.width * 0.2 - PADDING_X,
                rect.height * 0.2,
                rect.width * 0.2 - PADDING_X,
                rect.height * 0.2,
            ),
            Self::InputOutput | Self::Manual => {
                let s = slant(rect);
                (s, 0.0, s, 0.0)
            }
            Self::Subprocess => (SUBPROCESS_INSET, 0.0, SUBPROCESS_INSET, 0.0),
            Self::Document => (0.0, 0.0, 0.0, wave(rect) * 2.0),
            Self::DataStore => {
                let ry = cylinder_ry(rect);
                (0.0, ry * 2.0, 0.0, ry)
            }
            Self::Delay => (0.0, 0.0, end_radius(rect) / 2.0, 0.0),
            Self::Connector => (-PADDING_X + 2.0, 0.0, -PADDING_X + 2.0, 0.0),
            Self::Note => (-2.0, 4.0, note_fold(rect) - PADDING_X + 4.0, 4.0),
        };
        Rect::new(
            rect.x + PADDING_X + left,
            rect.y + 4.0 + top,
            (rect.width - PADDING_X * 2.0 - left - right).max(0.0),
            (rect.height - 8.0 - top - bottom).max(0.0),
        )
    }

    /// Where an arrow ending at `point`, on `side` of the shape filling `rect`, meets its
    /// outline: the point moved straight in until it reaches it. A decision's arrows meet it
    /// at the point of the diamond on `side`.
    pub fn edge_point(self, rect: Rect, side: Side, point: Point) -> Point {
        let middle = rect.center();
        if self == Self::Decision {
            return match side {
                Side::Left => Point::new(rect.x, middle.y),
                Side::Right => Point::new(rect.right(), middle.y),
                Side::Top => Point::new(middle.x, rect.y),
                Side::Bottom => Point::new(middle.x, rect.bottom()),
            };
        }
        let inward = |depth: f64| match side {
            Side::Left => Point::new(rect.x + depth, point.y),
            Side::Right => Point::new(rect.right() - depth, point.y),
            Side::Top => Point::new(point.x, rect.y + depth),
            Side::Bottom => Point::new(point.x, rect.bottom() - depth),
        };
        // How far the point is from the nearer end of its side.
        let from_end = if side.is_vertical() {
            (point.y - rect.y).min(rect.bottom() - point.y)
        } else {
            (point.x - rect.x).min(rect.right() - point.x)
        }
        .max(0.0);
        let depth = match self {
            // A decision's points are met above.
            Self::Process | Self::Subprocess | Self::Note | Self::Document | Self::Decision => 0.0,
            Self::Terminal => {
                let r = end_radius(rect);
                if side.is_vertical() {
                    round_depth(r, point.y - middle.y)
                } else if from_end < r {
                    round_depth(r, r - from_end)
                } else {
                    0.0
                }
            }
            Self::Connector => {
                let (rx, ry) = (rect.width / 2.0, rect.height / 2.0);
                if side.is_vertical() {
                    round_depth(ry, point.y - middle.y) * rx / ry.max(f64::EPSILON)
                } else {
                    round_depth(rx, point.x - middle.x) * ry / rx.max(f64::EPSILON)
                }
            }
            Self::Delay => {
                let r = end_radius(rect);
                match side {
                    Side::Left => 0.0,
                    Side::Right => round_depth(r, point.y - middle.y),
                    Side::Top | Side::Bottom => {
                        let from_right = (rect.right() - point.x).max(0.0);
                        if from_right < r {
                            round_depth(r, r - from_right)
                        } else {
                            0.0
                        }
                    }
                }
            }
            Self::InputOutput => {
                let s = slant(rect);
                let down = if rect.height > 0.0 {
                    (point.y - rect.y) / rect.height
                } else {
                    0.0
                };
                match side {
                    Side::Left => s * (1.0 - down),
                    Side::Right => s * down,
                    _ => 0.0,
                }
            }
            Self::Manual => {
                let s = slant(rect);
                let down = if rect.height > 0.0 {
                    (point.y - rect.y) / rect.height
                } else {
                    0.0
                };
                if side.is_vertical() { s * down } else { 0.0 }
            }
            Self::DataStore => {
                let ry = cylinder_ry(rect);
                let rx = rect.width / 2.0;
                match side {
                    // On the top ellipse's near half, or the bottom one's far half.
                    Side::Top | Side::Bottom => {
                        ry - ry * (1.0 - ((point.x - middle.x) / rx).powi(2)).max(0.0).sqrt()
                    }
                    _ => 0.0,
                }
            }
        };
        let p = inward(depth);
        Point::new(round2(p.x), round2(p.y))
    }

    /// The outline of the shape filling `rect`, as an SVG path.
    pub fn outline(self, rect: Rect) -> String {
        let Rect {
            x,
            y,
            width,
            height,
        } = rect;
        let (right, bottom) = (rect.right(), rect.bottom());
        let (cx, cy) = (x + width / 2.0, y + height / 2.0);
        match self {
            Self::Terminal => {
                let r = end_radius(rect);
                format!(
                    "M{} {}H{}A{r} {r} 0 0 1 {} {}H{}A{r} {r} 0 0 1 {} {}Z",
                    f(x + r),
                    f(y),
                    f(right - r),
                    f(right - r),
                    f(bottom),
                    f(x + r),
                    f(x + r),
                    f(y),
                    r = f(r)
                )
            }
            Self::Process | Self::Subprocess => {
                format!("M{} {}H{}V{}H{}Z", f(x), f(y), f(right), f(bottom), f(x))
            }
            Self::Decision => format!(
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
            Self::InputOutput => {
                let s = slant(rect);
                format!(
                    "M{} {}H{}L{} {}H{}Z",
                    f(x + s),
                    f(y),
                    f(right),
                    f(right - s),
                    f(bottom),
                    f(x)
                )
            }
            Self::Manual => {
                let s = slant(rect);
                format!(
                    "M{} {}H{}L{} {}H{}Z",
                    f(x),
                    f(y),
                    f(right),
                    f(right - s),
                    f(bottom),
                    f(x + s)
                )
            }
            Self::Document => {
                // A sheet whose bottom edge is one S-shaped wave: up near the right, down
                // to the bottom near the left. A cubic peaks at about 0.29 of its pull, so
                // pulling by 3.5 waves takes it one wave either side of the ends. (The
                // editor's path parser has no `T`, so this is a single `C`.)
                let a = wave(rect);
                let mid = bottom - a;
                let pull = a * 3.5;
                format!(
                    "M{} {}H{}V{}C{} {} {} {} {} {}Z",
                    f(x),
                    f(y),
                    f(right),
                    f(mid),
                    f(right - width / 3.0),
                    f(mid - pull),
                    f(x + width / 3.0),
                    f(mid + pull),
                    f(x),
                    f(mid)
                )
            }
            Self::DataStore => {
                let (rx, ry) = (width / 2.0, cylinder_ry(rect));
                format!(
                    "M{} {}A{} {} 0 0 1 {} {}V{}A{} {} 0 0 1 {} {}Z",
                    f(x),
                    f(y + ry),
                    f(rx),
                    f(ry),
                    f(right),
                    f(y + ry),
                    f(bottom - ry),
                    f(rx),
                    f(ry),
                    f(x),
                    f(bottom - ry)
                )
            }
            Self::Delay => {
                let r = end_radius(rect);
                format!(
                    "M{} {}H{}A{} {} 0 0 1 {} {}H{}Z",
                    f(x),
                    f(y),
                    f(right - r),
                    f(r),
                    f(height / 2.0),
                    f(right - r),
                    f(bottom),
                    f(x)
                )
            }
            Self::Connector => {
                let (rx, ry) = (width / 2.0, height / 2.0);
                format!(
                    "M{} {}A{} {} 0 0 1 {} {}A{} {} 0 0 1 {} {}Z",
                    f(x),
                    f(cy),
                    f(rx),
                    f(ry),
                    f(right),
                    f(cy),
                    f(rx),
                    f(ry),
                    f(x),
                    f(cy)
                )
            }
            Self::Note => {
                let fold = note_fold(rect);
                format!(
                    "M{} {}H{}L{} {}V{}H{}Z",
                    f(x),
                    f(y),
                    f(right - fold),
                    f(right),
                    f(y + fold),
                    f(bottom),
                    f(x)
                )
            }
        }
    }

    /// Lines drawn over the outline: a subprocess's inner sides, a data store's top's front,
    /// and a note's fold.
    fn details(self, rect: Rect) -> Option<String> {
        let Rect { x, y, width, .. } = rect;
        let (right, bottom) = (rect.right(), rect.bottom());
        match self {
            Self::Subprocess => {
                let inset = SUBPROCESS_INSET.min(width / 4.0);
                Some(format!(
                    "M{} {}V{}M{} {}V{}",
                    f(x + inset),
                    f(y),
                    f(bottom),
                    f(right - inset),
                    f(y),
                    f(bottom)
                ))
            }
            Self::DataStore => {
                let (rx, ry) = (width / 2.0, cylinder_ry(rect));
                Some(format!(
                    "M{} {}A{} {} 0 0 0 {} {}",
                    f(x),
                    f(y + ry),
                    f(rx),
                    f(ry),
                    f(right),
                    f(y + ry)
                ))
            }
            Self::Note => {
                let fold = note_fold(rect);
                Some(format!(
                    "M{} {}V{}H{}",
                    f(right - fold),
                    f(y),
                    f(y + fold),
                    f(right)
                ))
            }
            _ => None,
        }
    }

    /// The style of the element's name.
    const fn text_style(self) -> TextStyle {
        match self {
            Self::Note => NOTE_TEXT,
            Self::Connector => CONNECTOR_TEXT,
            _ => NAME,
        }
    }
}

/// The nodes that draw a flowchart element, with lines as thick as `weight`. `border` is used when the element sets no border colour.
pub fn draw(
    element: &LookElement,
    shape: FlowShape,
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
    let line = weight.width();
    let mut nodes = vec![Node::path(
        shape.outline(rect),
        Paint::fill_stroke(fill, border.clone(), line),
    )];
    if let Some(d) = shape.details(rect) {
        nodes.push(Node::path(
            d,
            Paint {
                fill: Some("none".into()),
                ..Paint::stroke(border, line)
            },
        ));
    }
    let area = shape.text_area(rect);
    let style = shape.text_style();
    let lines = (area.height / style.line_height).floor().max(1.0) as usize;
    let name = wrap_text(
        &element.label,
        area.width,
        style.with_max_lines(lines.min(style.max_lines)),
        measure,
    );
    let text = if shape == FlowShape::Note {
        text_lines(&name, area.x, area.y, style, Anchor::Start)
    } else {
        let height = name.len() as f64 * style.line_height;
        text_lines(
            &name,
            area.x + area.width / 2.0,
            area.y + ((area.height - height) / 2.0).max(0.0),
            style,
            Anchor::Middle,
        )
    };
    if !text.is_empty() {
        nodes.push(match &look.text_color {
            Some(color) => Node::group(None, Paint::fill(color.clone()), text),
            None => Node::group(None, Paint::default(), text),
        });
    }
    nodes
}

/// The draw.io cell for a flowchart element at `left`, `top` in `parent`.
pub fn drawio_cell(
    element: &LookElement,
    shape: FlowShape,
    (left, top): (f64, f64),
    parent: &str,
    border: &str,
    weight: LineWeight,
) -> String {
    let look = &element.look;
    let rect = element.rect;
    let border = look.border_color.as_deref().unwrap_or(border);
    let style = shape.text_style();
    let line = weight.width();
    let base = Style::new()
        .set("html", 1)
        .set("whiteSpace", "wrap")
        .set("strokeColor", border)
        .num("strokeWidth", line)
        .set("fillColor", look.fill.as_deref().unwrap_or("#ffffff"))
        .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
        .num("fontSize", style.size)
        .set("fontStyle", u8::from(style.weight != Weight::Regular));
    let style = match shape {
        FlowShape::Terminal => base.set("rounded", 1).set("arcSize", 50),
        FlowShape::Process => base
            .set("rounded", 1)
            .set("absoluteArcSize", 1)
            .num("arcSize", PROCESS_RADIUS * 2.0),
        FlowShape::Decision => base
            .set("shape", "rhombus")
            .set("perimeter", "rhombusPerimeter"),
        FlowShape::InputOutput => base
            .set("shape", "parallelogram")
            .set("perimeter", "parallelogramPerimeter")
            .set("fixedSize", 1)
            .num("size", slant(rect)),
        FlowShape::Subprocess => base
            .set("shape", "process")
            .set("backgroundOutline", 1)
            .set("fixedSize", 1)
            .num("size", SUBPROCESS_INSET.min(rect.width / 4.0)),
        FlowShape::Document => base.set("shape", "document").set("boundedLbl", 1).num(
            "size",
            round2(wave(rect) * 2.0 / rect.height.max(f64::EPSILON)),
        ),
        FlowShape::DataStore => base
            .set("shape", "cylinder3")
            .set("boundedLbl", 1)
            .set("backgroundOutline", 1)
            .num("size", cylinder_ry(rect)),
        // draw.io's trapezoid is wide at the bottom: turned to face west, it's wide at the top
        // and its text stays upright. A flip or a turn would move the arrows' ends with it (a
        // flip always does), so the turn leaves the anchor points where they are.
        FlowShape::Manual => base
            .set("shape", "trapezoid")
            .set("perimeter", "trapezoidPerimeter")
            .set("direction", "west")
            .set("anchorPointDirection", 0)
            .set("fixedSize", 1)
            .num("size", slant(rect)),
        FlowShape::Delay => base.set("shape", "delay"),
        FlowShape::Connector => base
            .set("shape", "ellipse")
            .set("perimeter", "ellipsePerimeter"),
        FlowShape::Note => base
            .set("shape", "note")
            .set("backgroundOutline", 1)
            .num("size", note_fold(rect))
            .set("align", "left")
            .set("verticalAlign", "top")
            .num("spacingLeft", PADDING_X - 4.0)
            .num("spacingTop", 4.0),
    };
    cell(
        element.id.as_str(),
        &escape_xml(&escape_xml(&element.label)),
        &style.build(),
        parent,
        &rect_attributes(Rect::new(left, top, rect.width, rect.height)),
    )
}

#[cfg(test)]
mod tests;
