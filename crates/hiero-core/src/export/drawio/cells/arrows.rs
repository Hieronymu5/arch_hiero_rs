//! An arrow's own draw.io cell: its line, its ends, and its text.

use super::super::{
    Align, BACKGROUND, DiagramColors, DrawioArrow, ElementId, Rect, Routing, Style, TEXT, Vertical,
    cell, constraint, escape_xml, fmt_num, rect_attributes, round2,
};
use super::Page;
use super::on_line::{arrow_children, drawio_along};
use crate::arrow_style::RelationEnd;
use crate::look::{ArrowLook, Caption};
use std::fmt::Write;

/// The cells of `arrow`, one of `arrows`, added to `cells`: the edge, and its label, tags, and
/// return arrow. An arrow with an end on neither an element nor another arrow is left out.
pub(in super::super) fn arrow_cells(
    page: &Page,
    arrows: &[DrawioArrow],
    arrow: &DrawioArrow,
    box_style: &str,
    cells: &mut Vec<String>,
) {
    let by_id = &page.by_id;
    // An end on another arrow, where a type allows it, is a point on that one's line.
    let on_arrow = |id: &ElementId| arrows.iter().any(|other| other.id.0 == id.0);
    let (source, target) = (by_id.get(&arrow.source_id), by_id.get(&arrow.target_id));
    if (source.is_none() && !on_arrow(&arrow.source_id))
        || (target.is_none() && !on_arrow(&arrow.target_id))
    {
        return;
    }
    let a = &arrow.look;
    let mut style = line_style(a, page.colors);
    if let Some(ends) = a.ends {
        style = with_ends(style, ends);
    }
    // An arrow with a connector at its target ends at its box; one with a connector on the
    // line runs on through it to the target.
    let at_target = target.and_then(|t| {
        a.connector
            .as_ref()
            .filter(|_| a.connector_along.is_none())
            .map(|c| (c, *t))
    });
    let connector_id = format!("{}-connector", arrow.id);
    if let Some(source) = source {
        let exit = constraint(a.from, source.rect);
        style = style
            .num("exitX", exit.0)
            .num("exitY", exit.1)
            .num("exitDx", exit.2)
            .num("exitDy", exit.3)
            .set("exitPerimeter", 0);
    }
    if let Some(target) = target {
        let entry = constraint(a.to, at_target.map_or(target.rect, |((_, r), _)| *r));
        style = style
            .num("entryX", entry.0)
            .num("entryY", entry.1)
            .num("entryDx", entry.2)
            .num("entryDy", entry.3)
            .set("entryPerimeter", 0);
    }
    let target_id = match (at_target, target) {
        (Some(_), _) => Some(connector_id.clone()),
        (None, Some(target)) => Some(target.id.0.clone()),
        (None, None) => None,
    };
    let points = line_points(page, a, (source.is_none(), target.is_none()));
    let mut text = EdgeText {
        style,
        value: String::new(),
        geometry: edge_geometry("", &points),
    };
    if let Some(label) = a.label.as_ref().filter(|l| !l.is_empty()) {
        text = labelled(text.style, arrow, label, &points);
    }
    if let Some(caption) = a.caption.as_ref().filter(|c| !c.is_empty()) {
        text = captioned(text, a, caption, &points);
    }
    let EdgeText {
        style,
        value,
        geometry,
    } = text;
    if let Some(((label, r), target)) = at_target {
        cells.push(cell(
            &connector_id,
            &escape_xml(&escape_xml(label)),
            box_style,
            &escape_xml(target.id.as_str()),
            &rect_attributes(Rect::new(
                r.x - target.rect.x,
                r.y - target.rect.y,
                r.width,
                r.height,
            )),
        ));
    }
    let end_attribute = |name: &str, id: Option<&str>| {
        id.map_or_else(String::new, |id| format!(" {name}=\"{}\"", escape_xml(id)))
    };
    cells.push(format!(
        "        <mxCell id=\"{}\"{value} style=\"{}\" edge=\"1\" parent=\"1\"{}{}>\n          {geometry}\n        </mxCell>",
        escape_xml(arrow.id.as_str()),
        style.build(),
        end_attribute("source", source.map(|s| s.id.as_str())),
        end_attribute("target", target_id.as_deref()),
    ));
    arrow_children(page, arrow, box_style, cells);
}

/// An arrow's style for its text, the text itself, and the geometry that places it.
struct EdgeText {
    style: Style,
    value: String,
    geometry: String,
}

/// An edge's geometry through `points`, its text at `along` it when that isn't empty.
fn edge_geometry(along: &str, points: &str) -> String {
    let x = if along.is_empty() {
        String::new()
    } else {
        format!(r#"x="{along}" "#)
    };
    if points.is_empty() {
        format!(r#"<mxGeometry {x}relative="1" as="geometry" />"#)
    } else {
        format!(r#"<mxGeometry {x}relative="1" as="geometry">{points}</mxGeometry>"#)
    }
}

/// How an arrow's line and its usual heads are drawn.
fn line_style(a: &ArrowLook, colors: &DiagramColors) -> Style {
    let routing = a.geometry.as_ref().map_or(Routing::Straight, |g| g.routing);
    let style = Style::new().set("html", 1);
    let style = match routing {
        Routing::Elbow => style
            .set("edgeStyle", "orthogonalEdgeStyle")
            .set("rounded", 1)
            .set("arcSize", 12),
        Routing::Curved => style.set("curved", 1),
        Routing::Straight => style.set("rounded", 0),
    };
    let mut style = style
        .set("endArrow", "block")
        .set("endFill", 1)
        .set("strokeColor", &colors.lines)
        .num("strokeWidth", a.stroke_width.unwrap_or(2.0))
        .set("jumpStyle", "arc")
        .num("jumpSize", crate::arrow_jumps::JUMP_RADIUS);
    if a.dashed {
        style = style.set("dashed", 1).set("dashPattern", "4 2 4 2");
    }
    if a.dotted {
        style = style.set("dashed", 1).set("dashPattern", "1 2");
    }
    if a.annotation {
        style = style
            .set("dashed", 1)
            .set("dashPattern", "1 2")
            .set("endArrow", "none");
    }
    if a.two_heads {
        style = style.set("startArrow", "block").set("startFill", 1);
    }
    style
}

/// `style` with an arrow's own shapes at its ends, such as an ArchiMate composition's diamond.
fn with_ends(mut style: Style, (start, end): (Option<RelationEnd>, Option<RelationEnd>)) -> Style {
    let arrow = |end: Option<RelationEnd>| end.map_or(("none", false), RelationEnd::drawio);
    let size = |end: Option<RelationEnd>| end.and_then(RelationEnd::drawio_size);
    let (start_size, end_size) = (size(start), size(end));
    let ((start, start_fill), (end, end_fill)) = (arrow(start), arrow(end));
    style = style
        .set("startArrow", start)
        .set("startFill", u8::from(start_fill));
    if let Some(size) = start_size {
        style = style.set("startSize", size);
    }
    style = style
        .set("endArrow", end)
        .set("endFill", u8::from(end_fill));
    if let Some(size) = end_size {
        style = style.set("endSize", size);
    }
    style
}

/// The points an arrow's line goes by: its start and its end, where it's `loose` there from
/// any element, and the corners it passes through.
fn line_points(page: &Page, a: &ArrowLook, loose: (bool, bool)) -> String {
    let mut points = String::new();
    for (is_loose, at, role) in [
        (loose.0, a.from, "sourcePoint"),
        (loose.1, a.to, "targetPoint"),
    ] {
        if is_loose {
            let (x, y) = page.point(at);
            let _ = write!(points, r#"<mxPoint x="{x}" y="{y}" as="{role}" />"#);
        }
    }
    let corners = a
        .geometry
        .as_ref()
        .map(crate::arrow_path::ArrowGeometry::export_waypoints)
        .unwrap_or_default();
    if !corners.is_empty() {
        points.push_str(r#"<Array as="points">"#);
        for &corner in corners {
            let (x, y) = page.point(corner);
            let _ = write!(points, r#"<mxPoint x="{x}" y="{y}" />"#);
        }
        points.push_str("</Array>");
    }
    points
}

/// An arrow's label: beside its start, or along the line where it's been moved to.
fn labelled(style: Style, arrow: &DrawioArrow, label: &str, points: &str) -> EdgeText {
    let a = &arrow.look;
    // An edge's start is at -1.
    let p = a.label_place();
    let (origin, along) = a
        .label_position
        .map_or((a.from, -1.0), |at| (a.point_at(at), drawio_along(at)));
    let style = style
        .num("fontSize", a.text_size())
        .set("fontColor", TEXT)
        .set("labelBackgroundColor", "none")
        .set(
            "align",
            match p.align {
                Align::Start => "left",
                Align::Middle => "center",
                Align::End => "right",
            },
        )
        .set(
            "verticalAlign",
            if p.vertical == Vertical::Top {
                "top"
            } else {
                "bottom"
            },
        );
    let lines: Vec<String> = if arrow.label_lines.is_empty() {
        vec![escape_xml(label)]
    } else {
        arrow.label_lines.iter().map(|l| escape_xml(l)).collect()
    };
    let value = format!(r#" value="{}""#, escape_xml(&lines.join("<br>")));
    let geometry = format!(
        r#"<mxGeometry x="{}" relative="1" as="geometry">{points}<mxPoint x="{}" y="{}" as="offset" /></mxGeometry>"#,
        fmt_num(along),
        fmt_num(round2(p.anchor.x - origin.x)),
        fmt_num(round2(p.anchor.y - origin.y))
    );
    EdgeText {
        style,
        value,
        geometry,
    }
}

/// An arrow's caption, on the middle of the line, where draw.io puts an edge's label, or
/// where it's been moved to.
fn captioned(text: EdgeText, a: &ArrowLook, caption: &Caption, points: &str) -> EdgeText {
    let mut html: Vec<String> = caption.lines.iter().map(|l| escape_xml(l)).collect();
    if let Some(t) = &caption.technology {
        html.push(format!(
            r#"<span style="font-size: 11px">{}</span>"#,
            escape_xml(t)
        ));
    }
    let style = text
        .style
        .set("fontSize", 13)
        .set("fontColor", TEXT)
        .set("labelBackgroundColor", BACKGROUND);
    let value = format!(r#" value="{}""#, escape_xml(&html.join("<br>")));
    let geometry = match a.label_position.filter(|p| *p != 50) {
        Some(at) => edge_geometry(&fmt_num(drawio_along(at)), points),
        None => text.geometry,
    };
    EdgeText {
        style,
        value,
        geometry,
    }
}
