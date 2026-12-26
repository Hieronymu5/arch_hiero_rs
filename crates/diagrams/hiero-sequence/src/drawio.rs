//! Exporting a sequence diagram to draw.io.

use hiero_core::engine::Engine;
use hiero_core::export::drawio::{
    HEADING_GAP, HEADING_MIN_WIDTH, Heading, ORIGIN, Style, cell, figure_style, heading_cell,
    rect_attributes, wrap,
};
use hiero_core::export::svg::escape_xml;
use hiero_core::geometry::{Point, Rect, Size, fmt_num, round2};
use hiero_core::look::{ARROWS, BACKGROUND, DESCRIPTION, DiagramColors, LookElement, Shape, TEXT};
use hiero_core::model::LineWeight;

use crate::model::{MessageKind, Sequence};
use crate::scene::{LIFELINE_DASH, MESSAGE_WIDTH, RETURN_DASH, bounds, look_of, timeline_of};
use crate::timeline::{
    LABEL_LINE_HEIGHT, LABEL_SIZE, NOTE_COLORS, NOTE_FOLD, SELF_WIDTH, is_figure, message_lines,
};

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
