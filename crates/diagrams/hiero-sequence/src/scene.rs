//! How a sequence diagram is drawn: each participant in its colour, its lifeline running down
//! from it in the same colour with its activations on it, the messages across between the
//! lifelines with their text, and the notes, folded boxes of text, beside and over them.

use hiero_core::color::readable_text;
use hiero_core::engine::{Engine, Laid};
use hiero_core::geometry::{Point, Rect, fmt_num, round2};
use hiero_core::look::{ARROWS, BACKGROUND, DiagramColors, Look, LookElement, TEXT, draw_element};
use hiero_core::model::LineWeight;
use hiero_core::scene::{Anchor, Node, Paint, Scene, Tone};
use hiero_core::text::MeasureText;

use crate::model::{MessageKind, Sequence};
use crate::timeline::{
    LABEL_SIZE, LABEL_WEIGHT, Moving, NOTE_COLORS, NOTE_FOLD, Placed, PlacedNote, SELF_HEIGHT,
    SELF_WIDTH, TOP, Timeline, colors_of, head_bottom, head_shape, ordered, shown_description,
    timeline, widest_line,
};

/// A lifeline's dashes and gaps.
pub const LIFELINE_DASH: (f64, f64) = (6.0, 4.0);
/// A return's dashes and gaps.
pub const RETURN_DASH: (f64, f64) = (8.0, 4.0);
/// A message's line width, as every type's arrows are.
pub const MESSAGE_WIDTH: f64 = 2.0;
/// A message's head: how long it is, and half how wide.
pub const HEAD_LENGTH: f64 = 12.0;
pub const HEAD_HALF_WIDTH: f64 = 5.0;
/// The outline under a message's text, in the paper's colour, so it reads over lifelines.
const HALO: f64 = 3.0;

/// How a participant looks.
pub fn look_of(element: &Laid<Sequence>) -> LookElement {
    let colors = colors_of(element);
    LookElement {
        id: element.el.id.clone(),
        parent_id: None,
        label: element.el.label.clone(),
        description: shown_description(&element.el).map(str::to_owned),
        look: Look {
            agent: element.el.props.agent,
            fill: Some(colors.fill.into()),
            border_color: Some(colors.border.into()),
            text_color: Some(readable_text(colors.fill).into()),
            ..Look::new(head_shape(element.el.kind, element.el.props.component_type))
        },
        rect: element.rect,
    }
}

/// The area a participant is drawn in: a figure's reaches down to the end of its name.
pub fn drawn_rect(eng: &Engine<Sequence>, element: &Laid<Sequence>) -> Rect {
    Rect {
        height: head_bottom(eng, element) - element.rect.y,
        ..element.rect
    }
}

/// The diagram's lifelines, activations, messages, and notes, with the message or note
/// `moving` drawn where it's being dragged to.
pub fn timeline_of(
    eng: &Engine<Sequence>,
    layout: &[Laid<Sequence>],
    moving: Option<Moving<'_>>,
) -> Timeline {
    timeline(eng, layout, &ordered(eng, layout, moving))
}

fn p(point: Point) -> String {
    format!("{} {}", fmt_num(round2(point.x)), fmt_num(round2(point.y)))
}

/// A message's head at `tip`, pointing along `dir` (1 for right, -1 for left), and where its
/// line ends: at the back of a filled head, or at an open one's tip.
fn head(tip: Point, dir: f64, filled: bool) -> (Node, Point) {
    let back = Point::new(tip.x - dir * HEAD_LENGTH, tip.y);
    let (top, bottom) = (
        Point::new(back.x, back.y - HEAD_HALF_WIDTH),
        Point::new(back.x, back.y + HEAD_HALF_WIDTH),
    );
    if filled {
        (
            Node::path(
                format!("M{}L{}L{}Z", p(tip), p(top), p(bottom)),
                Paint::fill_stroke(ARROWS, ARROWS, 1.0),
            ),
            back,
        )
    } else {
        (
            Node::path(
                format!("M{}L{}L{}", p(top), p(tip), p(bottom)),
                Paint {
                    fill: Some("none".into()),
                    ..Paint::stroke(ARROWS, MESSAGE_WIDTH)
                },
            ),
            tip,
        )
    }
}

/// The nodes that draw a message: its line, its head, and its text, over a box in the
/// paper's colour so lifelines it crosses don't show through it.
fn message_nodes(m: &Placed, measure: &dyn MeasureText) -> Vec<Node> {
    let filled = m.kind.is_none();
    let dash = (m.kind == Some(MessageKind::Return)).then_some(RETURN_DASH);
    let line_paint = Paint {
        fill: Some("none".into()),
        ..Paint::stroke(ARROWS, MESSAGE_WIDTH).dashed(dash)
    };
    let mut nodes = Vec::new();
    if m.to_self {
        let (head, end) = head(m.to, -1.0, filled);
        let right = m.from.x + SELF_WIDTH;
        nodes.push(Node::path(
            format!(
                "M{}H{}V{}H{}",
                p(m.from),
                fmt_num(round2(right)),
                fmt_num(round2(m.to.y)),
                fmt_num(round2(end.x))
            ),
            line_paint,
        ));
        nodes.push(head);
    } else {
        let dir = if m.to.x >= m.from.x { 1.0 } else { -1.0 };
        let (head, end) = head(m.to, dir, filled);
        nodes.push(Node::line(m.from, end, line_paint));
        nodes.push(head);
    }
    // Its text, each line on the paper behind them all.
    if let Some(paper) = m.label_box(measure) {
        nodes.push(Node::rect(
            Rect::new(
                round2(paper.x),
                round2(paper.y),
                round2(paper.width),
                round2(paper.height),
            ),
            0.0,
            Paint::fill(BACKGROUND).toned(Tone::Paper),
        ));
        let (lines, centred) = m.label_lines();
        for (line, at) in lines.into_iter().filter(|(l, _)| !l.is_empty()) {
            nodes.push(Node::Text {
                at: Point::new(round2(at.x), round2(at.y)),
                anchor: if centred {
                    Anchor::Middle
                } else {
                    Anchor::Start
                },
                size: LABEL_SIZE,
                weight: LABEL_WEIGHT,
                text: line.to_owned(),
                fill: None,
                halo: Some((BACKGROUND.into(), HALO)),
            });
        }
    }
    nodes
}

/// A note's box, its corner folded down at the top right, and the fold.
pub fn note_paths(rect: Rect) -> (String, String) {
    let n = |v: f64| fmt_num(round2(v));
    let (x, y, right, bottom) = (rect.x, rect.y, rect.right(), rect.bottom());
    (
        format!(
            "M{} {}H{}L{} {}V{}H{}Z",
            n(x),
            n(y),
            n(right - NOTE_FOLD),
            n(right),
            n(y + NOTE_FOLD),
            n(bottom),
            n(x)
        ),
        format!(
            "M{} {}V{}H{}",
            n(right - NOTE_FOLD),
            n(y),
            n(y + NOTE_FOLD),
            n(right)
        ),
    )
}

/// The nodes that draw a note: its folded box, and its text centred in it.
fn note_nodes(note: &PlacedNote, weight: LineWeight) -> Vec<Node> {
    let (outline, fold) = note_paths(note.rect);
    let mut nodes = vec![
        Node::path(
            outline,
            Paint::fill_stroke(NOTE_COLORS.fill, NOTE_COLORS.border, weight.width()),
        ),
        Node::path(
            fold,
            Paint {
                fill: Some("none".into()),
                ..Paint::stroke(NOTE_COLORS.border, weight.width())
            },
        ),
    ];
    let ink = readable_text(NOTE_COLORS.fill);
    for (i, line) in note.lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let at = note.line_at(i);
        nodes.push(Node::Text {
            at: Point::new(round2(at.x), round2(at.y)),
            anchor: Anchor::Middle,
            size: LABEL_SIZE,
            weight: LABEL_WEIGHT,
            text: line.clone(),
            fill: Some(ink.into()),
            halo: None,
        });
    }
    nodes
}

/// The area a message covers, its text too.
fn message_rect(eng: &Engine<Sequence>, m: &Placed) -> Rect {
    let width = widest_line(eng.measure(), m.label.as_deref());
    let (lines, centred) = m.label_lines();
    let at = lines.first().map_or_else(|| m.label_at().0, |(_, at)| *at);
    let (left, right) = if centred {
        (at.x - width / 2.0, at.x + width / 2.0)
    } else {
        (at.x, at.x + width)
    };
    let left = left.min(m.from.x).min(m.to.x);
    let right = right.max(m.from.x).max(m.to.x).max(if m.to_self {
        m.from.x + SELF_WIDTH
    } else {
        0.0
    });
    let top = at.y - LABEL_SIZE;
    let text_bottom = lines.last().map_or(f64::NEG_INFINITY, |(_, at)| at.y + 4.0);
    let bottom = (if m.to_self {
        m.from.y + SELF_HEIGHT
    } else {
        m.from.y
    } + HEAD_HALF_WIDTH)
        .max(text_bottom);
    Rect::new(left, top, right - left, bottom - top)
}

/// The area everything is drawn in.
pub(crate) fn bounds(
    eng: &Engine<Sequence>,
    layout: &[Laid<Sequence>],
    timeline: &Timeline,
) -> Rect {
    let rects: Vec<Rect> = layout
        .iter()
        .map(|e| drawn_rect(eng, e))
        .chain(timeline.messages.iter().map(|m| message_rect(eng, m)))
        .chain(timeline.bars.iter().map(|b| b.rect))
        .chain(timeline.notes.iter().map(|n| n.rect))
        .collect();
    if rects.is_empty() {
        return Rect::default();
    }
    let left = rects.iter().map(|r| r.x).fold(f64::INFINITY, f64::min);
    let top = rects.iter().map(|r| r.y).fold(TOP, f64::min);
    let right = rects
        .iter()
        .map(Rect::right)
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = rects
        .iter()
        .map(Rect::bottom)
        .fold(timeline.bottom(), f64::max);
    Rect::new(left, top, right - left, bottom - top)
}

/// The diagram drawn from `layout`, with the message or note `moving` where it's being
/// dragged to.
pub fn scene_of(
    eng: &Engine<Sequence>,
    layout: &[Laid<Sequence>],
    moving: Option<Moving<'_>>,
) -> Scene {
    let timeline = timeline_of(eng, layout, moving);
    let weight = eng.line_weight();
    let mut nodes = Vec::new();
    for l in &timeline.lifelines {
        nodes.push(Node::line(
            Point::new(round2(l.x), round2(l.top)),
            Point::new(round2(l.x), round2(l.bottom)),
            Paint::stroke(l.colors.border, weight.width()).dashed(Some(LIFELINE_DASH)),
        ));
    }
    for b in &timeline.bars {
        nodes.push(Node::rect(
            b.rect,
            0.0,
            Paint::fill_stroke(b.colors.fill, b.colors.border, weight.width()),
        ));
    }
    let colors = DiagramColors::default();
    for e in layout {
        nodes.extend(draw_element(&look_of(e), eng.measure(), &colors, weight));
    }
    for m in timeline.messages.iter().filter(|m| eng.draws_arrow(&m.id)) {
        nodes.extend(message_nodes(m, eng.measure()));
    }
    for n in timeline.notes.iter().filter(|n| eng.draws_arrow(&n.id)) {
        nodes.extend(note_nodes(n, weight));
    }
    Scene {
        nodes,
        bounds: bounds(eng, layout, &timeline),
        text_color: TEXT.into(),
        marker_color: ARROWS.into(),
        background: BACKGROUND.into(),
    }
}

/// The diagram as it's stored, drawn.
pub fn scene(eng: &Engine<Sequence>) -> Scene {
    scene_of(eng, eng.layout(), None)
}

#[cfg(test)]
mod tests;
