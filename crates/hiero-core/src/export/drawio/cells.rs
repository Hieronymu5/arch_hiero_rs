//! Rendering element, arrow, and arrow-child draw.io cells.

use super::{
    Align, ArrowPayload, BACKGROUND, BOX_FILL, CLOUD_DROP, CLOUD_STENCIL, CLOUD_TEXT_INSET,
    CONNECTOR_BOX_FONT_SIZE, DiagramColors, DrawioArrow, ElementId, FIGURE_NAME_GAP, HashMap,
    LineWeight, LookElement, NameAt, PHYSICAL_FIGURE_NAME, PhysicalFigure, Point,
    RETURN_ARROW_HEIGHT, RETURN_ARROW_LENGTH, RETURN_ARROW_STENCIL, Rect, Routing,
    SECTION_NAME_GAP, SECTION_STENCIL, Shape, Style, TEXT, Vertical, base_style, cell, constraint,
    container_description, database, escape_xml, figure_style, file_icon_stencil, fmt_num,
    font_metrics, js_round, payload_icon_placement, physical_figure_stencil, point_along_polyline,
    rect_attributes, return_arrow_placement, round2, rounded, with_spacing,
};

/// What placing a cell needs: the elements by id, how far the top-level ones move to make room
/// for the heading and the page margin, and the diagram's colours and line weight.
pub(super) struct Page<'a> {
    pub(super) by_id: HashMap<&'a ElementId, &'a LookElement>,
    pub(super) offset_x: f64,
    pub(super) offset_y: f64,
    pub(super) colors: &'a DiagramColors,
    pub(super) weight: LineWeight,
}

impl Page<'_> {
    /// Where `e` goes: its corner, relative to its parent's when it has one, and its parent's
    /// cell id ("1", the page, when it has none).
    pub(super) fn place(&self, e: &LookElement) -> (f64, f64, String) {
        let Page {
            ref by_id,
            offset_x,
            offset_y,
            ..
        } = *self;
        match e.parent_id.as_ref().and_then(|p| by_id.get(p)) {
            Some(parent) => (
                e.rect.x - parent.rect.x,
                e.rect.y - parent.rect.y,
                escape_xml(parent.id.as_str()),
            ),
            None => (e.rect.x + offset_x, e.rect.y + offset_y, "1".into()),
        }
    }
}

/// The cell of element `e`.
pub(super) fn element_cell(page: &Page, e: &LookElement) -> String {
    let Page { colors, weight, .. } = *page;
    let place = |e: &LookElement| page.place(e);
    let (left, top, parent) = place(e);
    let geometry = rect_attributes(Rect::new(left, top, e.rect.width, e.rect.height));
    let look = &e.look;
    // The diagram's base style, with the element's own border colour when it has one.
    let own_border = || {
        let style = base_style(colors, weight);
        match &look.border_color {
            Some(border) => style.set("strokeColor", border),
            None => style,
        }
    };
    match look.shape {
        Shape::Actor | Shape::Database | Shape::Storage | Shape::File => {
            let style = figure_style(look, colors, weight);
            cell(
                e.id.as_str(),
                &escape_xml(&e.label),
                &style.build(),
                &parent,
                &geometry,
            )
        }
        Shape::Physical(figure) => {
            let style = own_border()
                .set(
                    "shape",
                    format!(
                        "stencil({})",
                        physical_figure_stencil(
                            figure,
                            look.detail_color.as_deref(),
                            look.border_color.as_deref()
                        )
                    ),
                )
                .set("fillColor", look.fill.as_deref().unwrap_or(BOX_FILL))
                .set("align", "center")
                .set("verticalAlign", "top")
                .num("spacingTop", figure.size().height + FIGURE_NAME_GAP)
                .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
                .set("fontStyle", 1)
                .num("fontSize", PHYSICAL_FIGURE_NAME.size);
            let mut out = cell(
                e.id.as_str(),
                &escape_xml(&e.label),
                &style.build(),
                &parent,
                &geometry,
            );
            if let (Some(text), PhysicalFigure::DatabaseCylinder) = (&look.figure_text, figure) {
                let side_top = database::CYLINDER_TOP_CENTER.y + database::CYLINDER_TOP_RY;
                let size = figure.size();
                let text_style = Style::new()
                    .set("text", "")
                    .set("html", 1)
                    .set("align", "center")
                    .set("verticalAlign", "middle")
                    .set("fillColor", "none")
                    .set("strokeColor", "none")
                    .set(
                        "fontColor",
                        look.detail_color.as_deref().unwrap_or("#000000"),
                    )
                    .set("fontStyle", 1)
                    .num("fontSize", database::TEXT_SIZE)
                    .set("spacing", 0)
                    .set("pointerEvents", 0);
                out.push('\n');
                out.push_str(&cell(
                    &format!("{}-text", e.id),
                    &escape_xml(text),
                    &text_style.build(),
                    &parent,
                    &rect_attributes(Rect::new(
                        left + (e.rect.width - size.width) / 2.0,
                        top + side_top,
                        size.width,
                        size.height - side_top,
                    )),
                ));
            }
            out
        }
        Shape::C4(shape) => {
            crate::c4::drawio_cells(e, shape, (left, top), &parent, &colors.borders, weight)
                .join("\n")
        }
        Shape::Flow(shape) => {
            crate::flowchart::drawio_cell(e, shape, (left, top), &parent, &colors.borders, weight)
        }
        Shape::Archimate(figure) => {
            crate::archimate::drawio_cell(e, figure, (left, top), &parent, &colors.borders, weight)
        }
        Shape::Table => {
            crate::table::drawio_cells(e, (left, top), &parent, own_border()).join("\n")
        }
        Shape::Section => {
            let mut style = base_style(colors, weight);
            if let Some(border) = &look.border_color {
                style = style.set("strokeColor", border);
            }
            let style = style
                .set("shape", format!("stencil({SECTION_STENCIL})"))
                .num("strokeWidth", weight.width())
                .set("fillColor", "none")
                .set("labelBackgroundColor", BACKGROUND)
                .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
                .set("fontStyle", 1)
                .set("fontSize", 20)
                .set("whiteSpace", "nowrap");
            let name = format!(
                "{SECTION_NAME_GAP}{}{SECTION_NAME_GAP}",
                escape_xml(&e.label)
            );
            cell(
                e.id.as_str(),
                &escape_xml(&name),
                &style.build(),
                &parent,
                &geometry,
            )
        }
        Shape::Container => {
            let mut style = base_style(colors, weight);
            style = if look.square {
                style.set("rounded", 0)
            } else {
                rounded(style)
            };
            style = style
                .set("container", 1)
                .set("collapsible", 0)
                .num("strokeWidth", look.stroke_width.unwrap_or(weight.width()));
            if let Some(border) = &look.border_color {
                style = style.set("strokeColor", border);
            }
            if look.dashed {
                style = style.set("dashed", 1).set("dashPattern", "4 2");
            }
            style = style
                .set("fillColor", look.fill.as_deref().unwrap_or(&colors.domains))
                .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT));
            // A name in a corner, such as a network's or a zone's, as in the editor.
            if matches!(look.name_at, NameAt::TopLeft | NameAt::BottomLeft) {
                style = style.set("align", "left").set("spacingLeft", 10);
            }
            if look.name_at == NameAt::TopRight {
                style = style.set("align", "right").set("spacingRight", 10);
            }
            // Centred in its header, past draw.io's own 2 px of spacing.
            let across_top = matches!(
                look.name_at,
                NameAt::TopLeft | NameAt::TopMiddle | NameAt::TopRight
            );
            if let (true, Some(band)) = (across_top, look.name_band) {
                let line = (look.name_size.unwrap_or(20.0) * 1.3).round();
                style = style.num("spacingTop", round2(((band - line) / 2.0 - 2.0).max(0.0)));
            }
            let usual_size = if look.name_at == NameAt::BottomLeft {
                16.0
            } else {
                20.0
            };
            let style = style
                .set(
                    "verticalAlign",
                    if matches!(look.name_at, NameAt::BottomLeft | NameAt::BottomCenter) {
                        "bottom"
                    } else {
                        "top"
                    },
                )
                .set("fontStyle", 1)
                .num("fontSize", look.name_size.unwrap_or(usual_size));
            // Any description under the name in a smaller regular font, at the size the
            // editor draws it, keeping its line breaks for draw.io to wrap.
            let description = container_description(
                e.description.as_deref(),
                e.rect.width,
                font_metrics(),
                look.description_size,
            );
            let label = if description.lines.is_empty() {
                escape_xml(&e.label)
            } else {
                let lines: Vec<String> = e
                    .description
                    .as_deref()
                    .unwrap_or_default()
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(escape_xml)
                    .collect();
                format!(
                    r#"{}<br><span style="font-size: {}px; font-weight: normal">{}</span>"#,
                    escape_xml(&e.label),
                    fmt_num(description.style.size),
                    lines.join("<br>")
                )
            };
            cell(
                e.id.as_str(),
                &escape_xml(&label),
                &style.build(),
                &parent,
                &geometry,
            )
        }
        Shape::Box if !look.attributes.is_empty() => {
            // Its name and description over a line, then a row for each attribute.
            let border = look.border_color.as_deref().unwrap_or(&colors.borders);
            let html = crate::entity_attributes::drawio_html(e, &look.attributes, border);
            let style = rounded(own_border())
                .set("verticalAlign", "top")
                .set("align", "left")
                .num("spacing", 0.0)
                .num("spacingTop", 2.0)
                .num("spacingBottom", 2.0)
                .set("fillColor", look.fill.as_deref().unwrap_or(BOX_FILL))
                .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
                .num("fontSize", look.name_size.unwrap_or(16.0));
            cell(
                e.id.as_str(),
                &escape_xml(&html),
                &style.build(),
                &parent,
                &geometry,
            )
        }
        Shape::Box | Shape::Cloud => {
            // A bold name, with any description under it in a smaller regular font, keeping
            // its line breaks.
            let name = format!("<b>{}</b>", escape_xml(&e.label));
            let description = e.description.as_deref().map(str::trim).unwrap_or_default();
            let label = if description.is_empty() {
                name
            } else {
                let lines: Vec<String> = description.lines().map(escape_xml).collect();
                format!(
                    r#"{name}<br><span style="font-size: {}px">{}</span>"#,
                    fmt_num(
                        look.description_size
                            .unwrap_or(crate::look::DESCRIPTION.size)
                    ),
                    lines.join("<br>")
                )
            };
            let inset = round2(e.rect.width * CLOUD_TEXT_INSET);
            let mut style = own_border();
            style = if look.shape == Shape::Cloud {
                with_spacing(style.set("shape", format!("stencil({CLOUD_STENCIL})")))
                    .num("spacingLeft", inset)
                    .num("spacingRight", inset)
                    .num("spacingTop", round2(6.0 + e.rect.height * CLOUD_DROP * 2.0))
            } else {
                with_spacing(rounded(style))
            };
            if look.text_at_top {
                style = style
                    .set("container", 1)
                    .set("collapsible", 0)
                    .set("verticalAlign", "top");
            }
            let style = style
                .set("fillColor", look.fill.as_deref().unwrap_or(BOX_FILL))
                .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
                .num("fontSize", look.name_size.unwrap_or(16.0));
            cell(
                e.id.as_str(),
                &escape_xml(&label),
                &style.build(),
                &parent,
                &geometry,
            )
        }
    }
}

/// The cells of `arrow`, one of `arrows`, added to `cells`: the edge, and its label, tags, and
/// return arrow. An arrow with an end on neither an element nor another arrow is left out.
pub(super) fn arrow_cells(
    page: &Page,
    arrows: &[DrawioArrow],
    arrow: &DrawioArrow,
    box_style: &str,
    cells: &mut Vec<String>,
) {
    let Page {
        ref by_id,
        offset_x,
        offset_y,
        colors,
        ..
    } = *page;
    // An end on another arrow, where a type allows it, is a point on that one's line.
    let on_arrow = |id: &ElementId| arrows.iter().any(|other| other.id.0 == id.0);
    let (source, target) = (by_id.get(&arrow.source_id), by_id.get(&arrow.target_id));
    if (source.is_none() && !on_arrow(&arrow.source_id))
        || (target.is_none() && !on_arrow(&arrow.target_id))
    {
        return;
    }
    let a = &arrow.look;
    let routing = a.geometry.as_ref().map_or(Routing::Straight, |g| g.routing);
    let mut style = Style::new().set("html", 1);
    style = match routing {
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
    // Shapes of its own at its ends, such as an ArchiMate composition's diamond.
    if let Some((start, end)) = a.ends {
        let arrow = |end: Option<crate::arrow_style::RelationEnd>| {
            end.map_or(("none", false), crate::arrow_style::RelationEnd::drawio)
        };
        let size = |end: Option<crate::arrow_style::RelationEnd>| {
            end.and_then(crate::arrow_style::RelationEnd::drawio_size)
        };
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
    let end_point = |p: Point, role: &str| {
        format!(
            r#"<mxPoint x="{}" y="{}" as="{role}" />"#,
            fmt_num(round2(p.x + offset_x)),
            fmt_num(round2(p.y + offset_y))
        )
    };
    let mut end_points = String::new();
    if source.is_none() {
        end_points.push_str(&end_point(a.from, "sourcePoint"));
    }
    if target.is_none() {
        end_points.push_str(&end_point(a.to, "targetPoint"));
    }
    let mut value = String::new();
    // The corners it passes through, in the page's coordinates.
    let points = a
        .geometry
        .as_ref()
        .map(crate::arrow_path::ArrowGeometry::export_waypoints)
        .filter(|w| !w.is_empty())
        .map_or_else(String::new, |w| {
            let points: String = w
                .iter()
                .map(|p| {
                    format!(
                        r#"<mxPoint x="{}" y="{}" />"#,
                        fmt_num(round2(p.x + offset_x)),
                        fmt_num(round2(p.y + offset_y))
                    )
                })
                .collect();
            format!(r#"<Array as="points">{points}</Array>"#)
        });
    let points = end_points + &points;
    let mut geometry = if points.is_empty() {
        r#"<mxGeometry relative="1" as="geometry" />"#.to_owned()
    } else {
        format!(r#"<mxGeometry relative="1" as="geometry">{points}</mxGeometry>"#)
    };
    if let Some(label) = a.label.as_ref().filter(|l| !l.is_empty()) {
        // Beside the start (x="-1"), or along the line where it's been moved to.
        let p = a.label_place();
        let (origin, along) = a
            .label_position
            .map_or((a.from, -1.0), |at| (a.point_at(at), drawio_along(at)));
        style = style
            .set("fontSize", 13)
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
        value = format!(r#" value="{}""#, escape_xml(&lines.join("<br>")));
        geometry = format!(
            r#"<mxGeometry x="{}" relative="1" as="geometry">{points}<mxPoint x="{}" y="{}" as="offset" /></mxGeometry>"#,
            fmt_num(along),
            fmt_num(round2(p.anchor.x - origin.x)),
            fmt_num(round2(p.anchor.y - origin.y))
        );
    }
    if let Some(caption) = a.caption.as_ref().filter(|c| !c.is_empty()) {
        let mut html: Vec<String> = caption.lines.iter().map(|l| escape_xml(l)).collect();
        if let Some(t) = &caption.technology {
            html.push(format!(
                r#"<span style="font-size: 11px">{}</span>"#,
                escape_xml(t)
            ));
        }
        style = style
            .set("fontSize", 13)
            .set("fontColor", TEXT)
            .set("labelBackgroundColor", BACKGROUND);
        value = format!(r#" value="{}""#, escape_xml(&html.join("<br>")));
        // On the middle of the line, where draw.io puts an edge's label, or where it's been
        // moved to.
        if let Some(at) = a.label_position.filter(|p| *p != 50) {
            let along = fmt_num(drawio_along(at));
            geometry = if points.is_empty() {
                format!(r#"<mxGeometry x="{along}" relative="1" as="geometry" />"#)
            } else {
                format!(
                    r#"<mxGeometry x="{along}" relative="1" as="geometry">{points}</mxGeometry>"#
                )
            };
        }
    }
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

/// The cells attached to `arrow`, which move with it: the text beside its ends, the box on its
/// line, its return arrow, what it carries, and its tags.
pub(super) fn arrow_children(
    page: &Page,
    arrow: &DrawioArrow,
    box_style: &str,
    cells: &mut Vec<String>,
) {
    let Page { colors, weight, .. } = *page;
    let a = &arrow.look;
    let connector_id = format!("{}-connector", arrow.id);
    // Text beside its ends, such as multiplicities: its children, near each end.
    let level = (a.to.x - a.from.x).abs() >= (a.to.y - a.from.y).abs();
    let ends = [
        (&a.end_texts.0, "source", -0.75),
        (&a.end_texts.1, "target", 0.75),
    ];
    for (text, end, along) in ends {
        let Some(text) = text.as_ref().filter(|t| !t.is_empty()) else {
            continue;
        };
        let style = Style::new()
            .set("edgeLabel", 1)
            .set("html", 1)
            .set("align", "center")
            .set("verticalAlign", "middle")
            .set("resizable", 0)
            .set("points", "[]")
            .set("fontSize", 12)
            .set("fontColor", TEXT)
            .set("labelBackgroundColor", BACKGROUND);
        let (dx, dy) = if level { (0, 14) } else { (12, 0) };
        cells.push(format!(
            "        <mxCell id=\"{}-mult-{end}\" value=\"{}\" style=\"{}\" vertex=\"1\" connectable=\"0\" parent=\"{}\">\n          <mxGeometry x=\"{along}\" relative=\"1\" as=\"geometry\"><mxPoint x=\"{dx}\" y=\"{dy}\" as=\"offset\" /></mxGeometry>\n        </mxCell>",
            escape_xml(arrow.id.as_str()),
            escape_xml(&escape_xml(text)),
            style.build(),
            escape_xml(arrow.id.as_str()),
        ));
    }
    // A box on the line is the arrow's child, after it, so it's drawn over the line and
    // moves with it: x runs from -1 at the arrow's start to 1 at its end, and the offset
    // places its top-left corner.
    if let (Some((label, r)), Some(along)) = (&a.connector, a.connector_along) {
        let at = match &a.geometry {
            Some(g) => point_along_polyline(&g.polyline, along),
            None => Point::new(
                a.from.x + (a.to.x - a.from.x) * along,
                a.from.y + (a.to.y - a.from.y) * along,
            ),
        };
        cells.push(format!(
            "        <mxCell id=\"{}\" value=\"{}\" style=\"{box_style};connectable=0\" vertex=\"1\" parent=\"{}\">\n          <mxGeometry x=\"{}\" width=\"{}\" height=\"{}\" relative=\"1\" as=\"geometry\"><mxPoint x=\"{}\" y=\"{}\" as=\"offset\" /></mxGeometry>\n        </mxCell>",
            escape_xml(&connector_id),
            escape_xml(&escape_xml(label)),
            escape_xml(arrow.id.as_str()),
            fmt_num(js_round((along * 2.0 - 1.0) * 10_000.0) / 10_000.0),
            fmt_num(round2(r.width)),
            fmt_num(round2(r.height)),
            fmt_num(round2(r.x - at.x)),
            fmt_num(round2(r.y - at.y)),
        ));
    }
    let toward = a.start_toward();
    if a.bidirectional
        && let Some((from, to)) = return_arrow_placement(a.from, toward)
    {
        let center = Point::new(f64::midpoint(from.x, to.x), f64::midpoint(from.y, to.y));
        let rotation = round2(
            (toward.y - a.from.y)
                .atan2(toward.x - a.from.x)
                .to_degrees(),
        );
        let arrow_style = Style::new()
            .set("shape", format!("stencil({RETURN_ARROW_STENCIL})"))
            .num("rotation", rotation)
            .set("strokeColor", &colors.lines)
            .set("fillColor", &colors.lines)
            .num("strokeWidth", 1.5);
        cells.push(format!(
            "        <mxCell id=\"{}-return\" value=\"\" style=\"{}\" vertex=\"1\" connectable=\"0\" parent=\"{}\">\n          <mxGeometry x=\"-1\" width=\"{}\" height=\"{}\" relative=\"1\" as=\"geometry\"><mxPoint x=\"{}\" y=\"{}\" as=\"offset\" /></mxGeometry>\n        </mxCell>",
            escape_xml(arrow.id.as_str()),
            arrow_style.build(),
            escape_xml(arrow.id.as_str()),
            fmt_num(RETURN_ARROW_LENGTH),
            fmt_num(RETURN_ARROW_HEIGHT),
            fmt_num(round2(center.x - RETURN_ARROW_LENGTH / 2.0 - a.from.x)),
            fmt_num(round2(center.y - RETURN_ARROW_HEIGHT / 2.0 - a.from.y))
        ));
    }
    // What the arrow carries, attached to the connector so it moves with it: draw.io's
    // message shape, an envelope, for an e-mail, and a page with a folded corner and lines
    // of text, as in the editor, for a file. It's anchored at the connector's source end
    // (x="-1"), offset to where the editor draws it.
    if let Some(r) = payload_icon_placement(a.from, toward, a.payload, a.bidirectional) {
        let shape = if a.payload == ArrowPayload::Email {
            Style::new().set("shape", "message")
        } else {
            Style::new().set("shape", format!("stencil({})", file_icon_stencil()))
        };
        let icon_style = shape
            .set("strokeColor", &colors.lines)
            .set("fillColor", BACKGROUND)
            .num("strokeWidth", 1.25)
            .num("resizable", 0.0);
        cells.push(format!(
            "        <mxCell id=\"{}-payload\" value=\"\" style=\"{}\" vertex=\"1\" connectable=\"0\" parent=\"{}\">\n          <mxGeometry x=\"-1\" width=\"{}\" height=\"{}\" relative=\"1\" as=\"geometry\"><mxPoint x=\"{}\" y=\"{}\" as=\"offset\" /></mxGeometry>\n        </mxCell>",
            escape_xml(arrow.id.as_str()),
            icon_style.build(),
            escape_xml(arrow.id.as_str()),
            fmt_num(r.width),
            fmt_num(r.height),
            fmt_num(round2(r.x - a.from.x)),
            fmt_num(round2(r.y - a.from.y))
        ));
    }
    // On the middle of the line (x="0"), or where it's been moved to.
    let attached = |id: String, label: &str, style: &str, r: &Rect, at: Option<u8>| {
        format!(
            "        <mxCell id=\"{id}\" value=\"{}\" style=\"{style}\" vertex=\"1\" parent=\"{}\">\n          <mxGeometry x=\"{}\" width=\"{}\" height=\"{}\" relative=\"1\" as=\"geometry\"><mxPoint x=\"{}\" y=\"{}\" as=\"offset\" /></mxGeometry>\n        </mxCell>",
            escape_xml(&escape_xml(label)),
            escape_xml(arrow.id.as_str()),
            fmt_num(at.map_or(0.0, drawio_along)),
            fmt_num(r.width),
            fmt_num(r.height),
            fmt_num(round2(-r.width / 2.0)),
            fmt_num(round2(-r.height / 2.0))
        )
    };
    if let Some((label, r)) = &a.transformation {
        cells.push(attached(
            format!("{}-transformation", escape_xml(arrow.id.as_str())),
            label,
            &format!("{box_style};connectable=0"),
            r,
            a.transformation_position,
        ));
    }
    if let Some(tag) = &a.tag {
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
        let style = style
            .set("fillColor", &tag.fill)
            .set("fontColor", &tag.text_color)
            .set("fontStyle", u8::from(bold))
            .num("fontSize", tag.font_size.unwrap_or(CONNECTOR_BOX_FONT_SIZE))
            .set("resizable", 0)
            .set("connectable", 0);
        cells.push(attached(
            format!("{}-tag", escape_xml(arrow.id.as_str())),
            &tag.label,
            &style.build(),
            &tag.rect,
            a.label_position,
        ));
    }
}

/// Where `position` percent along an edge is in draw.io, whose edges run from -1 at their start
/// to 1 at their end.
fn drawio_along(position: u8) -> f64 {
    js_round((f64::from(position) / 100.0 * 2.0 - 1.0) * 10_000.0) / 10_000.0
}
