//! How a sequence diagram is drawn: each participant in its colour, its lifeline running down
//! from it in the same colour with its activations on it, the messages across between the
//! lifelines with their text, and the notes, folded boxes of text, beside and over them. Also
//! its draw.io file.

use hiero_core::color::readable_text;
use hiero_core::engine::{Engine, Laid};
use hiero_core::export::drawio::{
    HEADING_GAP, HEADING_MIN_WIDTH, Heading, ORIGIN, Style, cell, figure_style, heading_cell,
    rect_attributes, wrap,
};
use hiero_core::export::svg::escape_xml;
use hiero_core::geometry::{Point, Rect, Size, fmt_num, round2};
use hiero_core::look::{
    ARROWS, BACKGROUND, DESCRIPTION, DiagramColors, Look, LookElement, Shape, TEXT, draw_element,
};
use hiero_core::model::LineWeight;
use hiero_core::scene::{Anchor, Node, Paint, Scene, Tone};
use hiero_core::text::MeasureText;

use crate::model::{MessageKind, Sequence};
use crate::timeline::{
    LABEL_LINE_HEIGHT, LABEL_SIZE, LABEL_WEIGHT, Moving, NOTE_COLORS, NOTE_FOLD, Placed,
    PlacedNote, SELF_HEIGHT, SELF_WIDTH, TOP, Timeline, colors_of, head_bottom, head_shape,
    is_figure, message_lines, ordered, shown_description, timeline, widest_line,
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

/// A box's draw.io value, as HTML: its name in bold, with any description under it in a
/// smaller regular font, keeping its line breaks.
fn box_value(look: &LookElement) -> String {
    let name = format!("<b>{}</b>", escape_xml(&look.label));
    match look.description.as_deref() {
        Some(description) => {
            let lines: Vec<String> = description.lines().map(escape_xml).collect();
            format!(
                r#"{name}<br><span style="font-size: {}px">{}</span>"#,
                fmt_num(DESCRIPTION.size),
                lines.join("<br>")
            )
        }
        None => name,
    }
}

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
fn bounds(eng: &Engine<Sequence>, layout: &[Laid<Sequence>], timeline: &Timeline) -> Rect {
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

/// An edge between two points, not attached to any cell, through `points`, with `value` (already
/// escaped) moved by `offset` from its usual place.
fn edge(
    id: &str,
    value: &str,
    style: &Style,
    ends: (Point, Point),
    points: &[Point],
    offset: Option<Point>,
) -> String {
    let point = |p: Point, role: &str| {
        format!(
            r#"<mxPoint x="{}" y="{}"{role} />"#,
            fmt_num(round2(p.x)),
            fmt_num(round2(p.y))
        )
    };
    let mut inner = vec![
        point(ends.0, r#" as="sourcePoint""#),
        point(ends.1, r#" as="targetPoint""#),
    ];
    if !points.is_empty() {
        inner.push(format!(
            r#"<Array as="points">{}</Array>"#,
            points.iter().map(|&p| point(p, "")).collect::<String>()
        ));
    }
    if let Some(o) = offset {
        inner.push(point(o, r#" as="offset""#));
    }
    format!(
        "        <mxCell id=\"{}\" value=\"{value}\" style=\"{}\" edge=\"1\" parent=\"1\">\n          <mxGeometry relative=\"1\" as=\"geometry\">{}</mxGeometry>\n        </mxCell>",
        escape_xml(id),
        style.build(),
        inner.concat()
    )
}

/// The diagram as a draw.io file, with `heading` above it: the participants, their lifelines
/// and activations, and the messages as lines between points on the lifelines.
pub fn to_drawio(eng: &Engine<Sequence>, title: &str, heading: Option<&Heading>) -> String {
    let layout = eng.layout();
    let timeline = timeline_of(eng, layout, None);
    let area = bounds(eng, layout, &timeline);
    let weight: LineWeight = eng.line_weight();
    let heading = heading.map(|h| heading_cell(h, area.width.max(HEADING_MIN_WIDTH)));
    let shift = Point::new(
        ORIGIN - area.x,
        ORIGIN + heading.as_ref().map_or(0.0, |(_, h)| h + HEADING_GAP) - area.y,
    );
    let at = |q: Point| Point::new(q.x + shift.x, q.y + shift.y);
    let moved = |r: Rect| Rect {
        x: r.x + shift.x,
        y: r.y + shift.y,
        ..r
    };
    let mut cells = Vec::new();
    if let Some((xml, _)) = &heading {
        cells.push(xml.clone());
    }
    for l in &timeline.lifelines {
        let style = Style::new()
            .set("html", 1)
            .set("endArrow", "none")
            .set("dashed", 1)
            .set(
                "dashPattern",
                format!("{} {}", fmt_num(LIFELINE_DASH.0), fmt_num(LIFELINE_DASH.1)),
            )
            .set("strokeColor", l.colors.border)
            .num("strokeWidth", weight.width());
        cells.push(edge(
            &format!("{}-lifeline", l.id),
            "",
            &style,
            (at(Point::new(l.x, l.top)), at(Point::new(l.x, l.bottom))),
            &[],
            None,
        ));
    }
    for (i, b) in timeline.bars.iter().enumerate() {
        let style = Style::new()
            .set("html", 1)
            .set("rounded", 0)
            .set("fillColor", b.colors.fill)
            .set("strokeColor", b.colors.border)
            .num("strokeWidth", weight.width());
        cells.push(cell(
            &format!("{}-activation-{i}", b.participant),
            "",
            &style.build(),
            "1",
            &rect_attributes(moved(b.rect)),
        ));
    }
    let colors = DiagramColors::default();
    for e in layout {
        let look = look_of(e);
        let geometry = rect_attributes(moved(e.rect));
        let (value, style) = if is_figure(look.look.shape) {
            (
                escape_xml(&look.label),
                figure_style(&look.look, &colors, weight),
            )
        } else {
            debug_assert_eq!(look.look.shape, Shape::Box);
            (
                escape_xml(&box_value(&look)),
                Style::new()
                    .set("rounded", 1)
                    .set("absoluteArcSize", 1)
                    .set("arcSize", 12)
                    .set("html", 1)
                    .set("whiteSpace", "wrap")
                    .set("fillColor", look.look.fill.clone().unwrap_or_default())
                    .set(
                        "strokeColor",
                        look.look.border_color.clone().unwrap_or_default(),
                    )
                    .num("strokeWidth", weight.width())
                    .set(
                        "fontColor",
                        look.look.text_color.clone().unwrap_or_default(),
                    )
                    .set("fontSize", 16)
                    .set("spacingLeft", 10)
                    .set("spacingRight", 10),
            )
        };
        cells.push(cell(
            e.id().as_str(),
            &value,
            &style.build(),
            "1",
            &geometry,
        ));
    }
    for m in &timeline.messages {
        let mut style = Style::new()
            .set("html", 1)
            .set("rounded", 0)
            .set("strokeColor", ARROWS)
            .num("strokeWidth", MESSAGE_WIDTH)
            .set("fontSize", 13)
            .set("fontColor", TEXT)
            .set("labelBackgroundColor", BACKGROUND);
        style = match m.kind {
            None => style.set("endArrow", "block").set("endFill", 1),
            Some(MessageKind::Async | MessageKind::Note) => {
                style.set("endArrow", "open").set("endFill", 0)
            }
            Some(MessageKind::Return) => style
                .set("endArrow", "open")
                .set("endFill", 0)
                .set("dashed", 1)
                .set(
                    "dashPattern",
                    format!("{} {}", fmt_num(RETURN_DASH.0), fmt_num(RETURN_DASH.1)),
                ),
        };
        // HTML in an XML attribute, so escaped twice, its lines broken by `<br>`.
        let value = m
            .label
            .as_deref()
            .map(|l| escape_xml(&escape_xml(l).replace("\r\n", "\n").replace('\n', "<br>")))
            .unwrap_or_default();
        // Raised by half of each line above the first, as draw.io centres the text.
        #[allow(clippy::cast_precision_loss, reason = "a few lines")]
        let raise = message_lines(m.label.as_deref()).len().saturating_sub(1) as f64
            * (LABEL_LINE_HEIGHT / 2.0);
        let (points, offset) = if m.to_self {
            let right = m.from.x + SELF_WIDTH;
            (
                vec![
                    at(Point::new(right, m.from.y)),
                    at(Point::new(right, m.to.y)),
                ],
                None,
            )
        } else {
            (
                Vec::new(),
                Some(Point::new(0.0, -(LABEL_SIZE / 2.0 + 6.0 + raise))),
            )
        };
        if m.to_self {
            style = style
                .set("align", "left")
                .num("spacingLeft", SELF_WIDTH / 2.0 + 6.0);
        }
        cells.push(edge(
            m.id.as_str(),
            &value,
            &style,
            (at(m.from), at(m.to)),
            &points,
            offset,
        ));
    }
    for n in &timeline.notes {
        let value = n
            .label
            .as_deref()
            .map(|l| escape_xml(&escape_xml(l).replace('\n', "<br>")))
            .unwrap_or_default();
        let style = Style::new()
            .set("shape", "note")
            .set("whiteSpace", "wrap")
            .set("html", 1)
            .set("backgroundOutline", 1)
            .num("size", NOTE_FOLD)
            .set("fillColor", NOTE_COLORS.fill)
            .set("strokeColor", NOTE_COLORS.border)
            .num("strokeWidth", weight.width())
            .num("fontSize", LABEL_SIZE)
            .set("fontColor", TEXT)
            .set("align", "center")
            .set("verticalAlign", "middle");
        cells.push(cell(
            n.id.as_str(),
            &value,
            &style.build(),
            "1",
            &rect_attributes(moved(n.rect)),
        ));
    }
    let height = area.height + heading.as_ref().map_or(0.0, |(_, h)| h + HEADING_GAP);
    wrap(title, Size::new(area.width, height), &cells)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ParticipantColor, SequenceMessage};
    use crate::test_engine as engine;
    use crate::timeline::{BAR_WIDTH, FIRST_MESSAGE, STEP};
    use hiero_core::export::svg::scene_to_svg;
    use hiero_core::model::ElementId;
    use hiero_core::palette::{BLUE, GREEN};

    fn message(
        eng: &mut Engine<Sequence>,
        from: &str,
        to: &str,
        kind: Option<MessageKind>,
        label: &str,
    ) {
        let id = eng.add_connection(&from.into(), &to.into()).unwrap();
        eng.set_connection_props(
            &id,
            SequenceMessage {
                kind,
                label: Some(label.into()),
                ..SequenceMessage::default()
            },
        );
    }

    /// A user, an application, and a database, with a call answered and a call left open.
    fn ordering() -> Engine<Sequence> {
        let mut eng = engine();
        eng.add_at_free_position(crate::model::SequenceKind::Component);
        message(&mut eng, "id1", "id2", None, "Place order");
        message(&mut eng, "id2", "id3", None, "Save order");
        message(
            &mut eng,
            "id3",
            "id2",
            Some(MessageKind::Return),
            "Order id",
        );
        message(&mut eng, "id2", "id2", None, "Send email");
        message(
            &mut eng,
            "id2",
            "id1",
            Some(MessageKind::Async),
            "Confirmation",
        );
        eng
    }

    /// Gives element `id` the description `text`, as its properties panel does.
    fn describe(eng: &mut Engine<Sequence>, id: &str, text: &str) {
        let id = ElementId::from(id);
        let mut with = eng.element(&id).unwrap().clone();
        with.description = Some(text.into());
        eng.apply_changes(&id, with, None);
    }

    #[test]
    fn a_box_shows_its_description_under_its_bold_name_and_grows_to_fit_it() {
        let mut eng = ordering();
        let height =
            |eng: &Engine<Sequence>, id: &str| eng.laid(&ElementId::from(id)).unwrap().rect.height;
        // One line under the name fits the usual 80 px.
        describe(&mut eng, "id2", "Takes orders");
        assert_eq!(eng.element(&"id2".into()).unwrap().height, None);
        let svg = scene_to_svg("Test", &scene(&eng));
        assert!(svg.contains(r#"font-size="16" font-weight="700">Application</text>"#));
        assert!(svg.contains(r#"font-size="13" font-weight="400">Takes orders</text>"#));
        // Three lines need 24 + 2 + 51 px, and 10 above and below: 100 on the grid.
        describe(&mut eng, "id2", "Takes orders\nSends emails\nKeeps stock");
        assert_eq!(height(&eng, "id2"), 100.0);
        assert_eq!(height(&eng, "id1"), 80.0);
        // The lifelines start under the tallest participant.
        let t = timeline_of(&eng, eng.layout(), None);
        assert_eq!(t.messages[0].y(), TOP + 100.0 + FIRST_MESSAGE);
        let xml = to_drawio(&eng, "Test", None);
        assert!(xml.contains(
            "&lt;b&gt;Application&lt;/b&gt;&lt;br&gt;&lt;span style=&quot;font-size: 13px&quot;&gt;Takes orders&lt;br&gt;Sends emails&lt;br&gt;Keeps stock&lt;/span&gt;"
        ));
        // A component drawn as a database shows only its name, at its figure's size.
        eng.replace(&"id3".into(), |mut e| {
            e.props.component_type = Some(crate::model::ComponentType::Database);
            e
        });
        describe(&mut eng, "id3", "Orders");
        assert!(!scene_to_svg("Test", &scene(&eng)).contains(">Orders</text>"));
        assert_eq!(eng.element(&"id3".into()).unwrap().height, None);
    }

    #[test]
    fn a_message_of_several_lines_is_lower_by_its_lines_above() {
        use crate::timeline::LABEL_LINE_HEIGHT;
        let mut eng = engine();
        message(&mut eng, "id1", "id2", None, "One");
        message(&mut eng, "id2", "id1", None, "Two\nlines\nhere");
        let t = timeline_of(&eng, eng.layout(), None);
        let (first, second) = (&t.messages[0], &t.messages[1]);
        // Two more lines above the second message's line put it two lines lower.
        assert_eq!(second.y(), first.y() + STEP + 2.0 * LABEL_LINE_HEIGHT);
        let (lines, centred) = second.label_lines();
        assert!(centred);
        let ys: Vec<f64> = lines.iter().map(|(_, at)| at.y).collect();
        let base = second.y() - crate::timeline::LABEL_LIFT;
        assert_eq!(
            ys,
            [
                base - 2.0 * LABEL_LINE_HEIGHT,
                base - LABEL_LINE_HEIGHT,
                base
            ]
        );
        // The paper behind them covers all three.
        let paper = second.label_box(eng.measure()).unwrap();
        assert_eq!(paper.height, 2.0 * LABEL_LINE_HEIGHT + LABEL_SIZE + 4.0);
        // Each line is its own text in the SVG, and draw.io breaks them with <br>.
        let svg = scene_to_svg("Test", &scene(&eng));
        for line in ["Two", "lines", "here"] {
            assert!(svg.contains(&format!(">{line}</text>")), "{line}");
        }
        let xml = to_drawio(&eng, "Test", None);
        assert!(xml.contains("Two&lt;br&gt;lines&lt;br&gt;here"));
        // A message to itself centres its lines on its loop.
        let mut eng = engine();
        message(&mut eng, "id1", "id1", None, "Loop\nback");
        let t = timeline_of(&eng, eng.layout(), None);
        let (lines, centred) = t.messages[0].label_lines();
        assert!(!centred);
        let middle = f64::midpoint(lines[0].1.y, lines[1].1.y);
        assert_eq!(middle, t.messages[0].label_at().0.y);
    }

    #[test]
    fn messages_go_down_in_order_between_the_lifelines() {
        let eng = ordering();
        let t = timeline_of(&eng, eng.layout(), None);
        let heads = eng
            .layout()
            .iter()
            .map(|e| head_bottom(&eng, e))
            .fold(0.0, f64::max);
        let ys: Vec<f64> = t.messages.iter().map(Placed::y).collect();
        let first = heads + FIRST_MESSAGE;
        assert_eq!(
            ys,
            [
                first,
                first + STEP,
                first + STEP * 2.0,
                first + STEP * 3.0,
                first + STEP * 4.0 + SELF_HEIGHT
            ]
        );
        let x = |id: &str| eng.laid(&ElementId::from(id)).unwrap().rect.center().x;
        // The call into the application ends on its activation's left side.
        assert_eq!(t.messages[0].from.x, x("id1"));
        assert_eq!(t.messages[0].to.x, x("id2") - BAR_WIDTH / 2.0);
        // The database answers from its activation, which ends there.
        let db_bar = t
            .bars
            .iter()
            .find(|b| b.participant.as_str() == "id3")
            .unwrap();
        assert_eq!(db_bar.rect.y, ys[1]);
        assert_eq!(db_bar.rect.bottom(), ys[2]);
        // The application's call is never answered: its activation lasts to its last message.
        let app_bar = t
            .bars
            .iter()
            .find(|b| b.participant.as_str() == "id2")
            .unwrap();
        assert_eq!(app_bar.rect.y, ys[0]);
        assert_eq!(app_bar.rect.bottom(), ys[4]);
        // The message to itself loops out from the activation's right side.
        assert!(t.messages[3].to_self);
        assert_eq!(t.messages[3].from.x, x("id2") + BAR_WIDTH / 2.0);
        assert!(t.lifelines.iter().all(|l| l.bottom > ys[4]));
    }

    #[test]
    fn a_dragged_message_goes_before_the_first_one_below_it() {
        let eng = ordering();
        let last = eng.connections()[4].id.clone();
        let t = timeline_of(&eng, eng.layout(), None);
        let between_first_two = f64::midpoint(t.messages[0].y(), t.messages[1].y());
        let start = Point::new(0.0, t.messages[4].y());
        let at = Point::new(0.0, between_first_two);
        let moving = Moving {
            id: &last,
            start,
            at,
        };
        let order = ordered(&eng, eng.layout(), Some(moving));
        assert_eq!(order[1].id, last);
        assert_eq!(
            crate::timeline::index_at(
                &eng,
                eng.layout(),
                eng.connections(),
                &last,
                between_first_two
            ),
            1
        );
    }

    #[test]
    fn notes_take_their_place_in_time_beside_and_over_lifelines() {
        use crate::model::NotePlacement;
        use crate::timeline::{LEFT, NOTE_SIDE_GAP};
        let mut eng = ordering();
        let over = eng.add_connection(&"id2".into(), &"id3".into()).unwrap();
        eng.set_connection_props(
            &over,
            SequenceMessage::note(None, Some("Checks the stock first".into())),
        );
        eng.move_connection(&over, 1);
        let left = eng.add_connection(&"id1".into(), &"id1".into()).unwrap();
        eng.set_connection_props(
            &left,
            SequenceMessage::note(Some(NotePlacement::Left), Some("Waits".into())),
        );
        let t = timeline_of(&eng, eng.layout(), None);
        let x = |id: &str| eng.laid(&ElementId::from(id)).unwrap().rect.center().x;
        let note = t.note(&over).unwrap();
        // A little above where the next message would be, which goes below it.
        assert_eq!(note.rect.y, t.messages[0].y() + STEP - 16.0);
        assert_eq!(t.messages[1].y(), note.rect.bottom() + 34.0);
        // Over both lifelines, centred between them, and past each.
        assert!((note.rect.center().x - f64::midpoint(x("id2"), x("id3"))).abs() < 0.01);
        assert!(note.rect.x < x("id2") && note.rect.right() > x("id3"));
        assert_eq!(note.lines, ["Checks the stock first"]);
        // Left of the user, whom the row moves right to make room.
        let beside = t.note(&left).unwrap();
        assert_eq!(beside.rect.right(), x("id1") - NOTE_SIDE_GAP);
        assert!(beside.rect.x >= LEFT);
        // Notes open no activation and aren't messages.
        assert_eq!(t.messages.len(), 5);
        let svg = scene_to_svg("Test", &scene(&eng));
        assert!(svg.contains(">Checks the stock first</text>"));
        assert!(svg.contains(crate::timeline::NOTE_COLORS.fill));
        let drawio = to_drawio(&eng, "Test", None);
        assert!(drawio.contains("shape=note"));
        assert!(drawio.contains("Waits"));
    }

    #[test]
    fn draws_participants_and_lifelines_in_their_colour() {
        let mut eng = ordering();
        eng.replace(&"id2".into(), |mut e| {
            e.props.color = Some(ParticipantColor::Green);
            e
        });
        let svg = scene_to_svg("Test", &scene(&eng));
        assert!(svg.contains(&format!(r#"stroke="{}""#, GREEN.border)));
        assert!(svg.contains(&format!(r#"fill="{}""#, GREEN.fill)));
        assert!(svg.contains(&format!(r#"stroke="{}""#, BLUE.border)));
        assert!(svg.contains("Place order"));
        assert!(svg.contains("stroke-dasharray"));
        let drawio = to_drawio(
            &eng,
            "Test",
            Some(&Heading {
                name: "Orders".into(),
                description: None,
            }),
        );
        assert!(drawio.contains("Place order"));
        assert!(drawio.contains("endArrow=open"));
        assert!(drawio.contains("id2-lifeline"));
        assert!(drawio.contains(GREEN.fill));
    }
}
