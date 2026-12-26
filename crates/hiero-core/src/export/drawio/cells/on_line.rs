//! What's on an arrow's line in draw.io, each a cell that moves with it.

use super::super::{
    ArrowPayload, BACKGROUND, CONNECTOR_BOX_FONT_SIZE, DrawioArrow, LineWeight, Point,
    RETURN_ARROW_HEIGHT, RETURN_ARROW_LENGTH, Rect, Style, TEXT, escape_xml, file_icon_stencil,
    fmt_num, js_round, payload_icon_placement, point_along_polyline, return_arrow_placement,
    round2, rounded,
};
use super::Page;
use crate::export::stencils::RETURN_ARROW_STENCIL;
use crate::look::ArrowTag;

/// The cells attached to `arrow`, which move with it: the text beside its ends, the box on its
/// line, its return arrow, what it carries, and its tags.
pub(super) fn arrow_children(
    page: &Page,
    arrow: &DrawioArrow,
    box_style: &str,
    cells: &mut Vec<String>,
) {
    let a = &arrow.look;
    let lines = &page.colors.lines;
    cells.extend(end_texts(arrow));
    let boxed = format!("{box_style};connectable=0");
    // A box on the line, drawn over it.
    if let (Some((label, r)), Some(along)) = (&a.connector, a.connector_along) {
        let at = match &a.geometry {
            Some(g) => point_along_polyline(&g.polyline, along),
            None => Point::new(
                a.from.x + (a.to.x - a.from.x) * along,
                a.from.y + (a.to.y - a.from.y) * along,
            ),
        };
        let along = js_round((along * 2.0 - 1.0) * 10_000.0) / 10_000.0;
        cells.push(
            Child::new("connector", along, (r.x - at.x, r.y - at.y))
                .sized(round2(r.width), round2(r.height))
                .cell(arrow, label, &boxed),
        );
    }
    cells.extend(return_arrow(arrow, lines));
    cells.extend(payload_icon(arrow, lines));
    if let Some((label, r)) = &a.transformation {
        let child = Child::centred("transformation", *r, a.transformation_position);
        cells.push(child.cell(arrow, label, &boxed));
    }
    if let Some(tag) = &a.tag {
        let child = Child::centred("tag", tag.rect, a.label_position);
        let style = tag_style(tag, page.weight);
        cells.push(child.cell(arrow, &tag.label, &style.build()));
    }
}

/// A cell on an arrow's line, which moves with it: a child of the arrow, after it, so it's
/// drawn over the line.
struct Child {
    /// What it is, which ends its id.
    name: &'static str,
    /// How far along the line it is, from -1 at the arrow's start to 1 at its end.
    along: f64,
    /// Where its top-left corner is from there.
    offset: (f64, f64),
    size: Option<(f64, f64)>,
    /// Whether the cell itself says it takes no arrows, rather than its style.
    unconnectable: bool,
}

impl Child {
    const fn new(name: &'static str, along: f64, offset: (f64, f64)) -> Self {
        Self {
            name,
            along,
            offset,
            size: None,
            unconnectable: false,
        }
    }

    /// One as large as `r`, its middle on the middle of the line, or `at` percent along it.
    fn centred(name: &'static str, r: Rect, at: Option<u8>) -> Self {
        let offset = (-r.width / 2.0, -r.height / 2.0);
        Self::new(name, at.map_or(0.0, drawio_along), offset).sized(r.width, r.height)
    }

    const fn sized(self, width: f64, height: f64) -> Self {
        Self {
            size: Some((width, height)),
            ..self
        }
    }

    const fn unconnectable(self) -> Self {
        Self {
            unconnectable: true,
            ..self
        }
    }

    fn cell(&self, arrow: &DrawioArrow, text: &str, style: &str) -> String {
        let id = escape_xml(arrow.id.as_str());
        let connectable = if self.unconnectable {
            r#" connectable="0""#
        } else {
            ""
        };
        let size = self.size.map_or_else(String::new, |(width, height)| {
            format!(
                r#" width="{}" height="{}""#,
                fmt_num(width),
                fmt_num(height)
            )
        });
        format!(
            "        <mxCell id=\"{id}-{}\" value=\"{}\" style=\"{style}\" vertex=\"1\"{connectable} parent=\"{id}\">\n          <mxGeometry x=\"{}\"{size} relative=\"1\" as=\"geometry\"><mxPoint x=\"{}\" y=\"{}\" as=\"offset\" /></mxGeometry>\n        </mxCell>",
            self.name,
            escape_xml(&escape_xml(text)),
            fmt_num(self.along),
            fmt_num(round2(self.offset.0)),
            fmt_num(round2(self.offset.1)),
        )
    }
}

/// The text beside an arrow's ends, such as multiplicities.
fn end_texts(arrow: &DrawioArrow) -> Vec<String> {
    let a = &arrow.look;
    let level = (a.to.x - a.from.x).abs() >= (a.to.y - a.from.y).abs();
    let offset = if level { (0.0, 14.0) } else { (12.0, 0.0) };
    let style = Style::new()
        .set("edgeLabel", 1)
        .set("html", 1)
        .set("align", "center")
        .set("verticalAlign", "middle")
        .set("resizable", 0)
        .set("points", "[]")
        .set("fontSize", 12)
        .set("fontColor", TEXT)
        .set("labelBackgroundColor", BACKGROUND)
        .build();
    [
        (&a.end_texts.0, "mult-source", -0.75),
        (&a.end_texts.1, "mult-target", 0.75),
    ]
    .into_iter()
    .filter_map(|(text, name, along)| {
        let text = text.as_ref().filter(|t| !t.is_empty())?;
        let child = Child::new(name, along, offset).unconnectable();
        Some(child.cell(arrow, text, &style))
    })
    .collect()
}

/// The small arrow back beside the start of one that goes both ways.
fn return_arrow(arrow: &DrawioArrow, lines: &str) -> Option<String> {
    let a = &arrow.look;
    let toward = a.start_toward();
    let (from, to) = return_arrow_placement(a.from, toward).filter(|_| a.bidirectional)?;
    let center = Point::new(f64::midpoint(from.x, to.x), f64::midpoint(from.y, to.y));
    let angle = (toward.y - a.from.y).atan2(toward.x - a.from.x);
    let style = Style::new()
        .set("shape", format!("stencil({RETURN_ARROW_STENCIL})"))
        .num("rotation", round2(angle.to_degrees()))
        .set("strokeColor", lines)
        .set("fillColor", lines)
        .num("strokeWidth", 1.5);
    let offset = (
        center.x - RETURN_ARROW_LENGTH / 2.0 - a.from.x,
        center.y - RETURN_ARROW_HEIGHT / 2.0 - a.from.y,
    );
    let child = Child::new("return", -1.0, offset)
        .sized(RETURN_ARROW_LENGTH, RETURN_ARROW_HEIGHT)
        .unconnectable();
    Some(child.cell(arrow, "", &style.build()))
}

/// What an arrow carries, at its start: draw.io's message shape, an envelope, for an e-mail,
/// and a page with a folded corner and lines of text, as in the editor, for a file.
fn payload_icon(arrow: &DrawioArrow, lines: &str) -> Option<String> {
    let a = &arrow.look;
    let r = payload_icon_placement(a.from, a.start_toward(), a.payload, a.bidirectional)?;
    let shape = if a.payload == ArrowPayload::Email {
        "message".to_owned()
    } else {
        format!("stencil({})", file_icon_stencil())
    };
    let style = Style::new()
        .set("shape", shape)
        .set("strokeColor", lines)
        .set("fillColor", BACKGROUND)
        .num("strokeWidth", 1.25)
        .num("resizable", 0.0);
    let child = Child::new("payload", -1.0, (r.x - a.from.x, r.y - a.from.y))
        .sized(r.width, r.height)
        .unconnectable();
    Some(child.cell(arrow, "", &style.build()))
}

/// The style of a tag on the line, such as a physical arrow's protocol and port.
fn tag_style(tag: &ArrowTag, weight: LineWeight) -> Style {
    let mut style = rounded(Style::new().set("html", 1))
        .set("arcSize", 6)
        .set("whiteSpace", "nowrap")
        .set("spacing", 0);
    style = match &tag.border {
        Some(b) => style
            .set("strokeColor", b)
            .num("strokeWidth", tag.border_width.unwrap_or(weight.width())),
        None => style.set("strokeColor", "none"),
    };
    // Bold unless its text is lighter than semibold, as a physical arrow's tag is.
    let bold = tag.font_weight.is_none_or(|w| w.css() >= 600);
    style
        .set("fillColor", &tag.fill)
        .set("fontColor", &tag.text_color)
        .set("fontStyle", u8::from(bold))
        .num("fontSize", tag.font_size.unwrap_or(CONNECTOR_BOX_FONT_SIZE))
        .set("resizable", 0)
        .set("connectable", 0)
}

/// Where `position` percent along an edge is in draw.io, whose edges run from -1 at their start
/// to 1 at their end.
pub(super) fn drawio_along(position: u8) -> f64 {
    js_round((f64::from(position) / 100.0 * 2.0 - 1.0) * 10_000.0) / 10_000.0
}
