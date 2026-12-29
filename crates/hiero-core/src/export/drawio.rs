//! Renders a diagram as an uncompressed draw.io (diagrams.net) file. Containers become draw.io
//! containers holding their children, and arrows become connectors attached to their elements
//! at the same points as in the editor. A port of the prototype's `utils/diagram-drawio.ts`.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::arrow_labels::{
    Align, CONNECTOR_BOX_FONT_SIZE, RETURN_ARROW_LENGTH, Vertical, payload_icon_placement,
    return_arrow_placement,
};
use crate::arrow_path::{Routing, point_along_polyline};
use crate::base64;
use crate::color::readable_text;
use crate::engine::{DiagramType, Engine};
use crate::figures::{CLOUD_DROP, CLOUD_TEXT_INSET, FIGURE_NAME_GAP, PhysicalFigure, database};
use crate::geometry::{Point, Rect, Size, fmt_num, js_round, round2};
use crate::legend::{
    LEGEND_BAND, LEGEND_BORDER, LEGEND_FOOTER, LEGEND_GAP, LEGEND_HEADER, LEGEND_ICON,
    LEGEND_MUTED, LEGEND_PADDING,
};
pub use crate::legend::{Legend, LegendBeside, LegendIcon, LegendLine, Stamp, Swatch};
use crate::look::{
    ArrowLook, DiagramColors, LookElement, NameAt, PHYSICAL_FIGURE_NAME, Shape, arrow_label_lines,
    container_description,
};
use crate::model::{ArrowPayload, ConnectionId, ElementId, LineWeight};
use crate::text::{MeasureText, font_metrics};

#[allow(clippy::wildcard_imports, reason = "the stencil table")]
use super::stencils::*;
use super::svg::escape_xml;

const TEXT: &str = "#1b1f24";
const BACKGROUND: &str = "#ffffff";
const BOX_FILL: &str = "#ffffff";
/// Where the drawing starts in draw.io, so it isn't against the edge of the page.
pub const ORIGIN: f64 = 40.0;
const RETURN_ARROW_HEIGHT: f64 = 6.0;
/// Space above an actor's name: the figure, a little way down the area, and the gap under it,
/// so the name sits under the figure and a second line goes below the first.
const ACTOR_NAME_TOP: f64 = 55.0;
/// Space above a database's, storage's, or file's name. Their figures sit at the top of the
/// area, so the name sits right under the figure.
const COMPONENT_NAME_TOP: f64 = 50.0;
const SECTION_NAME_GAP: &str = "&nbsp;&nbsp;";

/// The heading's text sizes and line heights, and the gap below it.
pub const HEADING_NAME_SIZE: f64 = 20.0;
pub const HEADING_NAME_LINE: f64 = 28.0;
pub const HEADING_DESCRIPTION_SIZE: f64 = 14.0;
pub const HEADING_DESCRIPTION_LINE: f64 = 20.0;
pub const HEADING_GLYPH_WIDTH: f64 = 7.5;
pub const HEADING_MIN_WIDTH: f64 = 400.0;
pub const HEADING_GAP: f64 = 20.0;

/// A diagram's name and description, shown in the top-left corner above the drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub name: String,
    pub description: Option<String>,
}

/// An arrow to export, between two elements.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawioArrow {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    pub look: ArrowLook,
    /// Its text as wrapped on the canvas, a line each, which draw.io can't work out itself.
    /// Empty leaves the text on one line.
    pub label_lines: Vec<String>,
}

impl DrawioArrow {
    /// The arrow `id` from `source_id` to `target_id`, drawn as `look`, its text wrapped as on
    /// the canvas.
    pub fn new(
        id: ConnectionId,
        (source_id, target_id): (ElementId, ElementId),
        look: ArrowLook,
        measure: &dyn MeasureText,
    ) -> Self {
        let label_lines = look
            .label
            .as_deref()
            .map(|l| arrow_label_lines(l, measure))
            .unwrap_or_default();
        Self {
            id,
            source_id,
            target_id,
            look,
            label_lines,
        }
    }
}

/// A draw.io style: key-value pairs in order. Setting a key again keeps its place, as a
/// JavaScript object spread does.
#[derive(Debug, Clone, Default)]
pub struct Style(Vec<(&'static str, String)>);

impl Style {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(mut self, key: &'static str, value: impl ToString) -> Self {
        let value = value.to_string();
        if let Some(entry) = self.0.iter_mut().find(|(k, _)| *k == key) {
            entry.1 = value;
        } else {
            self.0.push((key, value));
        }
        self
    }

    pub fn num(self, key: &'static str, value: f64) -> Self {
        self.set(key, fmt_num(value))
    }

    pub fn build(&self) -> String {
        self.0
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(";")
    }
}

fn base_style(colors: &DiagramColors, weight: LineWeight) -> Style {
    Style::new()
        .set("html", 1)
        .set("whiteSpace", "wrap")
        .set("strokeColor", &colors.borders)
        .num("strokeWidth", weight.width())
        .set("fontColor", TEXT)
}

fn rounded(style: Style) -> Style {
    style
        .set("rounded", 1)
        .set("absoluteArcSize", 1)
        .set("arcSize", 12)
}

fn with_spacing(style: Style) -> Style {
    style
        .set("spacingLeft", 10)
        .set("spacingRight", 10)
        .set("spacingTop", 6)
        .set("spacingBottom", 6)
}

/// The style of an actor, database, storage, or file figure with its name under it, in
/// `look`'s fill and border, as both the diagram export and a sequence diagram's use.
pub fn figure_style(look: &crate::look::Look, colors: &DiagramColors, weight: LineWeight) -> Style {
    let stencil = match look.shape {
        Shape::Actor if look.group => actor_group_stencil(look.agent),
        Shape::Actor if look.agent => AGENT_STENCIL,
        Shape::Actor => ACTOR_STENCIL,
        Shape::Database => DATABASE_STENCIL,
        Shape::File => FILE_STENCIL,
        _ => STORAGE_STENCIL,
    };
    let style = base_style(colors, weight);
    let style = match &look.border_color {
        Some(border) => style.set("strokeColor", border),
        None => style,
    };
    style
        .set("shape", format!("stencil({stencil})"))
        .set("fillColor", look.fill.as_deref().unwrap_or(BOX_FILL))
        .set("align", "center")
        .set("verticalAlign", "top")
        .num(
            "spacingTop",
            if look.shape == Shape::Actor {
                ACTOR_NAME_TOP
            } else {
                COMPONENT_NAME_TOP
            },
        )
        .set("fontStyle", 1)
        .set("fontSize", 16)
}

/// `xml` packed as draw.io stores a stencil: URL-encoded, as JavaScript's `encodeURIComponent`
/// does, deflated, and in base64.
fn pack_stencil(xml: &str) -> String {
    use std::io::Write as _;
    let mut encoded = String::with_capacity(xml.len() * 2);
    for byte in xml.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    // Writing to a Vec can't fail.
    let packed = encoder
        .write_all(encoded.as_bytes())
        .and_then(|()| encoder.finish())
        .unwrap_or_default();
    base64::encode(&packed)
}

/// A file's payload icon as a draw.io stencil, drawn as in the editor (see
/// `payload_icon_paths`): a page with a folded corner and three lines of text. Its colours come
/// from the cell's style.
fn file_icon_stencil() -> String {
    let lines: String = ["7.5", "10.5", "12.75"]
        .iter()
        .map(|y| format!(r#"<path><move x="2.5" y="{y}"/><line x="9.5" y="{y}"/></path><stroke/>"#))
        .collect();
    pack_stencil(&format!(
        concat!(
            r#"<shape name="ArchHiero file" w="12" h="15" aspect="variable" strokewidth="inherit">"#,
            "<connections/>",
            r#"<background><path><move x="0" y="0"/><line x="8" y="0"/><line x="12" y="4"/>"#,
            r#"<line x="12" y="15"/><line x="0" y="15"/><close/></path></background>"#,
            "<foreground><fillstroke/>",
            r#"<path><move x="8" y="0"/><line x="8" y="4"/><line x="12" y="4"/></path><stroke/>"#,
            "{}</foreground></shape>"
        ),
        lines
    ))
}

/// A group of three actors, as a draw.io stencil the size of `ACTOR_STENCIL`'s area: three
/// people, or three bots for `agent`, one in front of two, scaled to stand as tall as one actor
/// and centred where it stands, so the name sits where it does under one. The same as
/// `look::actor_group_figure`.
fn actor_group_stencil(agent: bool) -> &'static str {
    use crate::figures::{actor, actors};
    use std::sync::LazyLock;
    static STENCILS: LazyLock<[String; 2]> = LazyLock::new(|| {
        [false, true].map(|agent| {
            // Where one actor's 48 × 46 figure sits in the 120 × 80 area, as in ACTOR_STENCIL.
            let left = 36.0 + (actor::WIDTH - actors::GROUP_WIDTH) / 2.0;
            let top = 5.0;
            let k = actors::GROUP_SCALE;
            let n = |v: f64| fmt_num(round2(v));
            let mut shapes = String::new();
            for p in actors::PLACES {
                let x = |fx: f64| n(left + (p.x + fx) * k);
                let y = |fy: f64| n(top + (p.y + fy) * k);
                let size = |v: f64| n(v * k);
                let round_rect = |r: Rect, corner: f64| {
                    format!(
                        r#"<roundrect x="{}" y="{}" w="{}" h="{}" arcsize="{}"/><fillstroke/>"#,
                        x(r.x),
                        y(r.y),
                        size(r.width),
                        size(r.height),
                        n(corner / r.height * 100.0)
                    )
                };
                if agent {
                    let tip = actor::ANTENNA_TIP_RADIUS;
                    shapes.push_str(&round_rect(actor::BOT_HEAD, actor::BOT_CORNER));
                    let _ = write!(
                        shapes,
                        r#"<path><move x="{0}" y="{1}"/><line x="{0}" y="{2}"/></path><stroke/><ellipse x="{3}" y="{4}" w="{5}" h="{5}"/><fillstroke/>"#,
                        x(actor::ANTENNA_X),
                        y(actor::ANTENNA_Y1),
                        y(actor::ANTENNA_Y2),
                        x(actor::ANTENNA_X - tip),
                        y(actor::ANTENNA_TIP_Y - tip),
                        size(tip * 2.0)
                    );
                    shapes.push_str(&round_rect(actor::BOT_BODY, actor::BOT_CORNER));
                } else {
                    let r = actor::HEAD_RADIUS;
                    let _ = write!(
                        shapes,
                        // The shoulders: a half circle of radius 20 from (4, 45) to (44, 45).
                        r#"<ellipse x="{}" y="{}" w="{2}" h="{2}"/><fillstroke/><path><move x="{3}" y="{5}"/><arc rx="{6}" ry="{6}" x-axis-rotation="0" large-arc-flag="0" sweep-flag="1" x="{4}" y="{5}"/><close/></path><fillstroke/>"#,
                        x(actor::HEAD_CENTER.x - r),
                        y(actor::HEAD_CENTER.y - r),
                        size(r * 2.0),
                        x(4.0),
                        x(44.0),
                        y(45.0),
                        size(20.0)
                    );
                }
            }
            pack_stencil(&format!(
                r#"<shape name="ArchHiero {} group" w="120" h="80" aspect="variable" strokewidth="inherit"><connections/><foreground>{shapes}</foreground></shape>"#,
                if agent { "agent" } else { "actor" }
            ))
        })
    });
    &STENCILS[usize::from(agent)]
}

/// A person on their own, without the room for a name the actor stencil has: the actor figure
/// in its own 48 × 46 box, `figures::actor`, with its proportions kept. Compressed as draw.io
/// stores stencils, from:
///
/// ```xml
/// <shape name="ArchHiero person" w="48" h="46" aspect="fixed" strokewidth="inherit">
///   <connections/><background><ellipse x="14" y="2" w="20" h="20"/></background>
///   <foreground><fillstroke/><path><move x="4" y="45"/><arc rx="20" ry="20"
///   x-axis-rotation="0" large-arc-flag="0" sweep-flag="1" x="44" y="45"/><close/></path>
///   <fillstroke/></foreground></shape>
/// ```
const PERSON_STENCIL: &str = "fZLBbsMgEES/hqOlBNyq1ypNld+geG2jEBYttCZ/X9Ci1kRVbzszZnisLNQprjqAkAevbyDUm5Dylcx6sUBY3AAU0RezzBvH4wvLtclnljoGMIm92WaY2I6J8AqbnVL73voVyKaaqrNQJ4Pel4MWfRTynb0Pba4L4aefWINzNsRKmbnkOHL7naXsAOWhA2yyVZfhsX1Ggk5b5xj751TQFb9ON/zacfQY49P+Jk2mRJR7KLr3Og862zgQJl13wGHLnKYFhtIzzE4vXRQ3gLCzj62tgfzHZRxG2O/j93F/vLwMj/spFv806vwN";

/// The draw.io shape of a person drawn in a cell the size of `figures::actor`, as `shape=`
/// takes it, such as each of a high level diagram's actors.
pub fn person_shape() -> String {
    format!("stencil({PERSON_STENCIL})")
}

/// The geometry attributes of a rectangle.
pub fn rect_attributes(r: Rect) -> String {
    format!(
        r#"x="{}" y="{}" width="{}" height="{}""#,
        fmt_num(round2(r.x)),
        fmt_num(round2(r.y)),
        fmt_num(round2(r.width)),
        fmt_num(round2(r.height))
    )
}

/// A vertex cell. `value` is already escaped for the attribute.
pub fn cell(id: &str, value: &str, style: &str, parent: &str, geometry: &str) -> String {
    format!(
        "        <mxCell id=\"{}\" value=\"{value}\" style=\"{style}\" vertex=\"1\" parent=\"{parent}\">\n          <mxGeometry {geometry} as=\"geometry\" />\n        </mxCell>",
        escape_xml(id)
    )
}

/// The file around `cells`, a drawing `size` big starting at the origin. draw.io's page view is
/// on, with one page holding the drawing and a margin as wide as the origin all round, so
/// zooming out shows the page rather than an endless canvas.
pub fn wrap(title: &str, size: Size, cells: &[String]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, r#"<mxfile host="ArchHiero" type="device">"#);
    let _ = writeln!(
        out,
        r#"  <diagram id="{FIRST_PAGE_ID}" name="{}">"#,
        escape_xml(title)
    );
    let _ = writeln!(
        out,
        r#"    <mxGraphModel grid="1" gridSize="20" guides="1" tooltips="1" connect="1" arrows="1" fold="1" page="1" pageScale="1" pageWidth="{}" pageHeight="{}" math="0" shadow="0">"#,
        fmt_num((size.width + ORIGIN * 2.0).ceil()),
        fmt_num((size.height + ORIGIN * 2.0).ceil()),
    );
    let _ = writeln!(out, "      <root>");
    let _ = writeln!(out, r#"        <mxCell id="0" />"#);
    let _ = writeln!(out, r#"        <mxCell id="1" parent="0" />"#);
    for c in cells {
        let _ = writeln!(out, "{c}");
    }
    let _ = writeln!(out, "      </root>");
    let _ = writeln!(out, "    </mxGraphModel>");
    let _ = writeln!(out, "  </diagram>");
    let _ = writeln!(out, "</mxfile>");
    out
}

/// The id of a single diagram's page, and of the first page of a file with several.
pub const FIRST_PAGE_ID: &str = "archhiero-diagram";

/// A page of a draw.io file with several: a whole file from [`wrap`], its page's id, and the
/// elements that link to another page, with that page's id.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawioPage {
    pub id: String,
    pub file: String,
    pub links: Vec<(ElementId, String)>,
}

/// One draw.io file holding each page in turn, with the links made: each linked element
/// links to its page.
pub fn combine_pages(pages: &[DrawioPage]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, r#"<mxfile host="ArchHiero" type="device">"#);
    for page in pages {
        let start = page.file.find("  <diagram ").unwrap_or(0);
        let end = page
            .file
            .rfind("  </diagram>")
            .map_or(page.file.len(), |i| i + "  </diagram>\n".len());
        let mut body = page.file[start..end.min(page.file.len())].replacen(
            &format!(r#"id="{FIRST_PAGE_ID}""#),
            &format!(r#"id="{}""#, escape_xml(&page.id)),
            1,
        );
        for (element, target) in &page.links {
            body = link_cell(&body, element, target);
        }
        out.push_str(&body);
    }
    let _ = writeln!(out, "</mxfile>");
    out
}

/// Links an element to the page `target`: its cell becomes a draw.io `UserObject` with the
/// link. Its text stays as it is, so draw.io offers the one link.
fn link_cell(body: &str, element: &ElementId, target: &str) -> String {
    let own = format!(r#"<mxCell id="{}" value=""#, escape_xml(element.as_str()));
    let Some(start) = body.find(&own) else {
        return body.to_owned();
    };
    let Some(end) = body[start..].find("</mxCell>").map(|i| start + i) else {
        return body.to_owned();
    };
    let cell = &body[start..end];
    let attribute = |name: &str| -> Option<(usize, usize)> {
        let key = format!(r#" {name}=""#);
        let from = cell.find(&key)? + key.len();
        Some((from, from + cell[from..].find('"')?))
    };
    let (Some((id_from, id_to)), Some((value_from, value_to)), Some((style_from, style_to))) =
        (attribute("id"), attribute("value"), attribute("style"))
    else {
        return body.to_owned();
    };
    let link = format!("data:page/id,{target}");
    let label = &cell[value_from..value_to];
    let style = &cell[style_from..style_to];
    let rest = &cell[style_to + 1..];
    format!(
        r#"{}<UserObject id="{}" label="{label}" link="{}">
          <mxCell style="{style}"{rest}</mxCell>
        </UserObject>{}"#,
        &body[..start],
        &cell[id_from..id_to],
        escape_xml(&link),
        &body[end + "</mxCell>".len()..]
    )
}

/// The heading as a text cell at the origin, `width` wide, and its height.
pub fn heading_cell(heading: &Heading, width: f64) -> (String, f64) {
    let paragraphs: Vec<&str> = heading
        .description
        .as_deref()
        .map(|d| d.split('\n').collect())
        .unwrap_or_default();
    let lines: f64 = paragraphs
        .iter()
        .map(|p| {
            ((p.chars().count() as f64 * HEADING_GLYPH_WIDTH) / width)
                .ceil()
                .max(1.0)
        })
        .sum();
    let height = HEADING_NAME_LINE + lines * HEADING_DESCRIPTION_LINE;
    let name = format!(
        r#"<b style="font-size: {}px">{}</b>"#,
        fmt_num(HEADING_NAME_SIZE),
        escape_xml(&heading.name)
    );
    let label = if paragraphs.is_empty() {
        name
    } else {
        format!(
            "{name}<br>{}",
            paragraphs
                .iter()
                .map(|p| escape_xml(p))
                .collect::<Vec<_>>()
                .join("<br>")
        )
    };
    let style = Style::new()
        .set("text", 1)
        .set("html", 1)
        .set("whiteSpace", "wrap")
        .set("align", "left")
        .set("verticalAlign", "top")
        .set("spacing", 0)
        .set("strokeColor", "none")
        .set("fillColor", "none")
        .set("fontColor", TEXT)
        .num("fontSize", HEADING_DESCRIPTION_SIZE);
    (
        cell(
            "archhiero-heading",
            &escape_xml(&label),
            &style.build(),
            "1",
            &rect_attributes(Rect::new(ORIGIN, ORIGIN, width, height)),
        ),
        height,
    )
}

/// Where an arrow meets an element, as draw.io's connection constraint: `(x, y, dx, dy)`, for
/// `exitX`, `exitY`, `exitDx`, and `exitDy` (or the `entry` ones). A point off the element's
/// sides is kept as an offset from its top-left corner.
pub fn constraint(point: Point, element: Rect) -> (f64, f64, f64, f64) {
    let on_side = |v: f64, edge: f64| (v - edge).abs() < 0.01;
    let along = Point::new(round2(point.x) - element.x, round2(point.y) - element.y);
    if on_side(point.x, element.x) || on_side(point.x, element.right()) {
        return (
            if on_side(point.x, element.x) {
                0.0
            } else {
                1.0
            },
            0.0,
            0.0,
            round2(along.y),
        );
    }
    if on_side(point.y, element.y) || on_side(point.y, element.bottom()) {
        return (
            0.0,
            if on_side(point.y, element.y) {
                0.0
            } else {
                1.0
            },
            round2(along.x),
            0.0,
        );
    }
    (0.0, 0.0, round2(along.x), round2(along.y))
}

fn physical_stencil(figure: PhysicalFigure, detail: Option<&str>) -> &'static str {
    let white = detail.is_some_and(|d| d.eq_ignore_ascii_case("#ffffff"));
    let pick = |black: &'static str, w: &'static str| if white { w } else { black };
    match figure {
        PhysicalFigure::User => USER_STENCIL,
        PhysicalFigure::Server => pick(SERVER_STENCIL_BLACK, SERVER_STENCIL_WHITE),
        PhysicalFigure::DatabaseCylinder => PHYSICAL_DATABASE_STENCIL,
        PhysicalFigure::Firewall => pick(FIREWALL_STENCIL_BLACK, FIREWALL_STENCIL_WHITE),
        PhysicalFigure::LowFirewall => pick(LOW_FIREWALL_STENCIL_BLACK, LOW_FIREWALL_STENCIL_WHITE),
        PhysicalFigure::LoadBalancer => {
            pick(LOAD_BALANCER_STENCIL_BLACK, LOAD_BALANCER_STENCIL_WHITE)
        }
        PhysicalFigure::Gateway => pick(GATEWAY_STENCIL_BLACK, GATEWAY_STENCIL_WHITE),
        PhysicalFigure::StorageArray => STORAGE_ARRAY_STENCIL,
        PhysicalFigure::VirtualMachine => VIRTUAL_MACHINE_STENCIL,
        PhysicalFigure::ContainerStack => CONTAINER_STENCIL,
        PhysicalFigure::Icon => ICON_STENCIL,
    }
}

/// `stencil`, a draw.io stencil with black details, with its details in `color` instead. A
/// stencil is its shape's XML, URL-encoded, deflated, and in base64.
fn recolored_stencil(stencil: &str, color: &str) -> String {
    use std::io::{Read as _, Write as _};
    let Ok(packed) = base64::decode(stencil) else {
        return stencil.to_owned();
    };
    let mut xml = String::new();
    if flate2::read::DeflateDecoder::new(packed.as_slice())
        .read_to_string(&mut xml)
        .is_err()
    {
        return stencil.to_owned();
    }
    // `#` is `%23` in the URL-encoded XML.
    let xml = xml.replace(
        "%23000000",
        &format!("%23{}", color.trim_start_matches('#')),
    );
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    match encoder
        .write_all(xml.as_bytes())
        .and_then(|()| encoder.finish())
    {
        Ok(packed) => base64::encode(&packed),
        Err(_) => stencil.to_owned(),
    }
}

/// A physical figure's stencil: its details in `border` when it has one, else black or white
/// by `detail`.
fn physical_figure_stencil(
    figure: PhysicalFigure,
    detail: Option<&str>,
    border: Option<&str>,
) -> String {
    let black = physical_stencil(figure, None);
    match border {
        Some(border) if black != physical_stencil(figure, Some("#ffffff")) => {
            recolored_stencil(black, border)
        }
        _ => physical_stencil(figure, detail).to_owned(),
    }
}

fn box_on_arrow_style(colors: &DiagramColors, weight: LineWeight) -> String {
    rounded(base_style(colors, weight))
        .set("arcSize", 6)
        .set("whiteSpace", "nowrap")
        .set("spacing", 0)
        .num("strokeWidth", weight.width())
        .set("fillColor", &colors.connectors)
        .set("fontColor", readable_text(&colors.connectors))
        .set("fontStyle", 1)
        .num("fontSize", CONNECTOR_BOX_FONT_SIZE)
        .set("resizable", 0)
        .build()
}

/// `eng`'s diagram as a draw.io file, its `elements` and `arrows` as its type draws them: what
/// a type's `to_drawio` comes down to when the shared writer draws all it has.
pub fn engine_to_drawio<T: DiagramType>(
    eng: &Engine<T>,
    (title, heading): (&str, Option<&Heading>),
    elements: &[LookElement],
    arrows: impl IntoIterator<Item = (ConnectionId, (ElementId, ElementId), ArrowLook)>,
    colors: &DiagramColors,
    legend: Option<&Legend>,
) -> String {
    let arrows: Vec<DrawioArrow> = arrows
        .into_iter()
        .map(|(id, ends, look)| DrawioArrow::new(id, ends, look, eng.measure()))
        .collect();
    let weight = eng.line_weight();
    diagram_to_drawio(title, elements, &arrows, heading, legend, colors, weight)
}

/// Renders the diagram, with elements' lines as thick as `weight`. Elements should come before
/// the elements they contain. A `heading`, when given, goes in the top-left corner with the
/// drawing below it.
pub fn diagram_to_drawio(
    title: &str,
    elements: &[LookElement],
    arrows: &[DrawioArrow],
    heading: Option<&Heading>,
    legend: Option<&Legend>,
    colors: &DiagramColors,
    weight: LineWeight,
) -> String {
    let by_id: HashMap<&ElementId, &LookElement> = elements.iter().map(|e| (&e.id, e)).collect();
    let top_level: Vec<&LookElement> = elements
        .iter()
        .filter(|e| e.parent_id.as_ref().is_none_or(|p| !by_id.contains_key(p)))
        .collect();
    // Arrows' corners count too, as they can reach past the elements.
    let waypoints: Vec<Rect> = arrows
        .iter()
        .filter_map(|a| a.look.geometry.as_ref())
        .flat_map(|g| {
            g.export_waypoints()
                .iter()
                .map(|p| Rect::new(p.x, p.y, 0.0, 0.0))
        })
        .collect();
    let bounds = || {
        top_level
            .iter()
            .map(|e| e.rect)
            .chain(waypoints.iter().copied())
    };
    let min_x = bounds().map(|r| r.x).fold(f64::INFINITY, f64::min);
    let max_x = bounds()
        .map(|r| r.right())
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = bounds().map(|r| r.y).fold(f64::INFINITY, f64::min);
    let bottom = bounds()
        .map(|r| r.bottom())
        .fold(f64::NEG_INFINITY, f64::max);
    let (min_x, max_x, min_y, bottom) = if top_level.is_empty() {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        (min_x, max_x, min_y, bottom)
    };
    let heading = heading.map(|h| heading_cell(h, (max_x - min_x).max(HEADING_MIN_WIDTH)));
    let offset_x = ORIGIN - min_x;
    let offset_y = ORIGIN + heading.as_ref().map_or(0.0, |(_, h)| h + HEADING_GAP) - min_y;

    let page = Page {
        by_id,
        offset_x,
        offset_y,
        colors,
        weight,
    };
    let place = |e: &LookElement| page.place(e);
    let element_cell = |e: &LookElement| element_cell(&page, e);

    let mut cells: Vec<String> = Vec::new();
    if let Some((xml, _)) = &heading {
        cells.push(xml.clone());
    }
    cells.extend(elements.iter().filter(|e| !e.look.on_top).map(element_cell));
    for e in elements.iter().filter(|e| e.look.outline_on_top) {
        let (left, top, parent) = place(e);
        let style = if e.look.square {
            Style::new().set("rounded", 0)
        } else {
            rounded(Style::new())
        }
        .set("fillColor", "none")
        .set("strokeColor", &colors.borders)
        .num("strokeWidth", e.look.stroke_width.unwrap_or(weight.width()))
        .set("pointerEvents", 0);
        cells.push(cell(
            &format!("{}-outline", e.id),
            "",
            &style.build(),
            &parent,
            &rect_attributes(Rect::new(left, top, e.rect.width, e.rect.height)),
        ));
    }
    cells.extend(elements.iter().filter(|e| e.look.on_top).map(element_cell));

    let box_style = box_on_arrow_style(colors, weight);
    for arrow in arrows {
        arrow_cells(&page, arrows, arrow, &box_style, &mut cells);
    }
    // Over the arrows, so they don't move to make room. A box on the figure, as an arrow's tag
    // but with round ends.
    for e in elements {
        let (Some(badge), Shape::Physical(_)) = (&e.look.figure_badge, e.look.shape) else {
            continue;
        };
        let (left, top, parent) = place(e);
        let mut style = rounded(Style::new().set("html", 1))
            .set("arcSize", 50)
            .set("whiteSpace", "nowrap")
            .set("spacing", 0);
        style = match &badge.border {
            Some(b) => style
                .set("strokeColor", b)
                .num("strokeWidth", weight.width()),
            None => style.set("strokeColor", "none"),
        };
        let style = style
            .set("fillColor", &badge.fill)
            .set("fontColor", &badge.text_color)
            .set("fontStyle", 1)
            .num("fontSize", CONNECTOR_BOX_FONT_SIZE)
            .set("resizable", 0)
            .set("connectable", 0);
        cells.push(cell(
            &format!("{}-badge", e.id),
            &escape_xml(&badge.label),
            &style.build(),
            &parent,
            &rect_attributes(Rect::new(
                left + badge.rect.x - e.rect.x,
                top + badge.rect.y - e.rect.y,
                badge.rect.width,
                badge.rect.height,
            )),
        ));
    }
    let mut page = Size::new(
        (max_x - min_x).max(if heading.is_some() {
            HEADING_MIN_WIDTH
        } else {
            0.0
        }),
        bottom + offset_y - ORIGIN,
    );
    // To the right of the drawing, lined up with its bottom, below any heading, and the page
    // big enough for it.
    if let Some(legend) = legend {
        let top = min_y + offset_y;
        let drawing = Rect::new(ORIGIN, top, max_x - min_x, bottom + offset_y - top);
        let at = legend.beside(drawing, LEGEND_GAP);
        cells.extend(legend.cells(at, &colors.lines, weight.width()));
        page.width = page.width.max(at.x + legend.width - ORIGIN);
        page.height = page.height.max(at.y + legend.height() - ORIGIN);
    }
    wrap(title, page, &cells)
}

mod cells;
mod legend;

use cells::{Page, arrow_cells, element_cell};

#[cfg(test)]
mod tests;
