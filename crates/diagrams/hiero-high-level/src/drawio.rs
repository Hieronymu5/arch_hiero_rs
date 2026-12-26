//! Exporting a high level conceptual diagram to draw.io.

use std::collections::HashMap;

use hiero_core::engine::{Engine, Laid};
use hiero_core::export::drawio::{
    HEADING_GAP, HEADING_MIN_WIDTH, Heading, ORIGIN, Style, cell, constraint, heading_cell,
    person_shape, rect_attributes, wrap,
};
use hiero_core::export::svg::escape_xml;
use hiero_core::figures::{actor, actors};
use hiero_core::geometry::{Point, Rect, Size, fmt_num, round2};
use hiero_core::look::{PADDING_X, TEXT};
use hiero_core::model::ElementId;
use hiero_core::text::MeasureText;

use crate::model::{HighLevel, HighLevelKind};
use crate::scene::{
    ARROW_BORDER, ARROW_FILL, DASH, DrawnArrow, HEAD_LENGTH, HEAD_WIDTH, NamePlace, RADIUS,
    SHAFT_WIDTH, actors_at, bounds, description_of, drawn_arrows, element_text, name_place,
    name_style, names_top,
};

/// An element's draw.io style: its box, colours, border, and name, at the top of a group that
/// holds something and in the middle otherwise. A group is a draw.io container, so what it
/// holds moves with it. Actors are a container too, with no box, holding their figures, and
/// their text under them.
fn element_style(element: &Laid<HighLevel>, width: f64, measure: &dyn MeasureText) -> Style {
    let props = &element.el.props;
    if element.el.kind == HighLevelKind::Actors {
        return Style::new()
            .set("html", 1)
            .set("whiteSpace", "wrap")
            .set("fillColor", "none")
            .set("strokeColor", "none")
            .set("fontColor", TEXT)
            .num("fontSize", name_style(element).size)
            .set("verticalAlign", "top")
            .set("spacing", 0)
            .num("spacingTop", names_top(element.rect) - element.rect.y)
            .num("spacingLeft", PADDING_X)
            .num("spacingRight", PADDING_X)
            .set("container", 1)
            .set("collapsible", 0);
    }
    let colors = props.color_of(element.el.kind).colors();
    let style = name_style(element);
    let mut out = Style::new()
        .set("rounded", 1)
        .set("absoluteArcSize", 1)
        .num("arcSize", RADIUS * 2.0)
        .set("html", 1)
        .set("whiteSpace", "wrap")
        .set("fillColor", colors.fill)
        .set("strokeColor", colors.border)
        .num("strokeWidth", width)
        .set("fontColor", TEXT)
        .num("fontSize", style.size)
        // The name is bold in its value, so a description can be regular.
        .set("fontStyle", 0)
        .num("spacingLeft", PADDING_X)
        .num("spacingRight", PADDING_X);
    if props.dashed {
        out = out.set("dashed", 1).set(
            "dashPattern",
            format!("{} {}", fmt_num(DASH.0), fmt_num(DASH.1)),
        );
    }
    if element.el.kind == HighLevelKind::Group {
        out = out.set("container", 1).set("collapsible", 0);
    }
    match name_place(element) {
        NamePlace::Top => {
            let height = element_text(element, measure).height(style);
            out.set("verticalAlign", "top")
                .set("spacing", 0)
                .num("spacingTop", round2((element.header - height) / 2.0))
        }
        NamePlace::Middle | NamePlace::Under => out.set("verticalAlign", "middle"),
    }
}

/// Actors' three figures, as draw.io cells inside actors' own, `rect` being their area.
fn actors_cells(element: &Laid<HighLevel>, width: f64) -> Vec<String> {
    let colors = element.el.props.color_of(element.el.kind).colors();
    let at = actors_at(element.rect);
    let style = Style::new()
        .set("shape", person_shape())
        .set("html", 1)
        .set("fillColor", colors.fill)
        .set("strokeColor", colors.border)
        .num("strokeWidth", width)
        .build();
    actors::PLACES
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let rect = Rect::new(
                round2(at.x - element.rect.x + p.x),
                round2(at.y - element.rect.y + p.y),
                actor::WIDTH,
                actor::HEIGHT,
            );
            cell(
                &format!("{}-person-{}", element.id().as_str(), i + 1),
                "",
                &style,
                &escape_xml(element.id().as_str()),
                &rect_attributes(rect),
            )
        })
        .collect()
}

/// An element's draw.io value, as HTML: its name in bold with any description under it in its
/// smaller regular font, keeping its line breaks, at the size the editor draws it.
fn drawio_value(element: &Laid<HighLevel>, measure: &dyn MeasureText) -> String {
    let name = format!("<b>{}</b>", escape_xml(&element.el.label));
    match description_of(element) {
        Some(text) => {
            // A group leaves out blank lines, as the editor does.
            let in_header = element.el.kind == HighLevelKind::Group;
            let lines: Vec<String> = text
                .lines()
                .filter(|line| !in_header || !line.trim().is_empty())
                .map(|line| escape_xml(if in_header { line.trim() } else { line }))
                .collect();
            format!(
                r#"{name}<br><span style="font-size: {}px">{}</span>"#,
                fmt_num(element_text(element, measure).small.size),
                lines.join("<br>")
            )
        }
        None => name,
    }
}

/// The style numbers of a draw.io `flexArrow` that draws an arrow as `arrow_outline` does.
/// draw.io adds the stroke width `s` to what the style gives: the shaft is `width + s - 1`
/// wide, a head `s` wider than the shaft and `endWidth`, and `3 × endSize + s` long from a
/// tip `s / 2` in from the end. So these take it off again, and a head on a short arrow is
/// shortened as the scene's is, keeping the same bit of shaft between two heads.
pub(crate) struct FlexArrow {
    pub(crate) width: f64,
    pub(crate) head_width: f64,
    pub(crate) head_size: f64,
}

impl FlexArrow {
    pub(crate) fn new(arrow: &DrawnArrow, stroke: f64) -> Self {
        let length = (arrow.to.x - arrow.from.x).hypot(arrow.to.y - arrow.from.y);
        let heads = if arrow.two_way { 2.0 } else { 1.0 };
        let head = HEAD_LENGTH.min(length / heads);
        Self {
            width: round2(SHAFT_WIDTH - (stroke - 1.0).max(0.0)),
            head_width: round2(HEAD_WIDTH - SHAFT_WIDTH - stroke),
            head_size: round2(((head - stroke * 1.5) / 3.0).max(0.0)),
        }
    }
}

/// The diagram as a draw.io file, with `heading` above it: groups as containers holding what
/// they hold, blocks as boxes, and arrows as wide arrows attached to their elements.
pub fn to_drawio(eng: &Engine<HighLevel>, title: &str, heading: Option<&Heading>) -> String {
    let layout = eng.layout();
    let arrows = drawn_arrows(eng, layout);
    let area = bounds(layout, &arrows);
    let width = eng.line_weight().width();
    let heading = heading.map(|h| heading_cell(h, area.width.max(HEADING_MIN_WIDTH)));
    let shift = Point::new(
        ORIGIN - area.x,
        ORIGIN + heading.as_ref().map_or(0.0, |(_, h)| h + HEADING_GAP) - area.y,
    );
    let by_id: HashMap<&ElementId, &Laid<HighLevel>> = layout.iter().map(|e| (e.id(), e)).collect();
    let mut cells = Vec::new();
    if let Some((xml, _)) = &heading {
        cells.push(xml.clone());
    }
    for e in layout {
        let (rect, parent) = match e.el.parent_id.as_ref().and_then(|p| by_id.get(p)) {
            Some(group) => (
                Rect {
                    x: e.rect.x - group.rect.x,
                    y: e.rect.y - group.rect.y,
                    ..e.rect
                },
                group.id().as_str().to_owned(),
            ),
            None => (
                Rect {
                    x: e.rect.x + shift.x,
                    y: e.rect.y + shift.y,
                    ..e.rect
                },
                "1".to_owned(),
            ),
        };
        cells.push(cell(
            e.id().as_str(),
            &escape_xml(&drawio_value(e, eng.measure())),
            &element_style(e, width, eng.measure()).build(),
            &escape_xml(&parent),
            &rect_attributes(rect),
        ));
        if e.el.kind == HighLevelKind::Actors {
            cells.extend(actors_cells(e, width));
        }
    }
    for a in &arrows {
        let (Some(source), Some(target)) = (by_id.get(&a.source_id), by_id.get(&a.target_id))
        else {
            continue;
        };
        let exit = constraint(a.from, source.rect);
        let entry = constraint(a.to, target.rect);
        let shape = FlexArrow::new(a, width);
        let style = Style::new()
            .set("shape", "flexArrow")
            .set("html", 1)
            .set("rounded", 0)
            .num("width", shape.width)
            .num("endWidth", shape.head_width)
            .num("endSize", shape.head_size)
            .set("endArrow", "block")
            .set("startArrow", if a.two_way { "block" } else { "none" })
            .num("startWidth", shape.head_width)
            .num("startSize", shape.head_size)
            .set("fillColor", ARROW_FILL)
            .set("strokeColor", ARROW_BORDER)
            .num("strokeWidth", width)
            .num("exitX", exit.0)
            .num("exitY", exit.1)
            .num("exitDx", exit.2)
            .num("exitDy", exit.3)
            .set("exitPerimeter", 0)
            .num("entryX", entry.0)
            .num("entryY", entry.1)
            .num("entryDx", entry.2)
            .num("entryDy", entry.3)
            .set("entryPerimeter", 0);
        cells.push(format!(
            "        <mxCell id=\"{}\" style=\"{}\" edge=\"1\" parent=\"1\" source=\"{}\" target=\"{}\">\n          <mxGeometry relative=\"1\" as=\"geometry\" />\n        </mxCell>",
            escape_xml(a.id.as_str()),
            style.build(),
            escape_xml(a.source_id.as_str()),
            escape_xml(a.target_id.as_str()),
        ));
    }
    let height = area.height + heading.as_ref().map_or(0.0, |(_, h)| h + HEADING_GAP);
    wrap(title, Size::new(area.width, height), &cells)
}
