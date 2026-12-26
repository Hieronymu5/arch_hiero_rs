//! Exporting C4 shapes to draw.io cells.

use super::{
    BOUNDARY_TEXT_BOTTOM, BROWSER_BAR, BUCKET_STENCIL, C4Shape, COMPONENT_TAB_HEIGHT,
    COMPONENT_TAB_TOPS, COMPONENT_TAB_WIDTH, CORNER_RADIUS, CYLINDER_RY, FOLDER_TAB_HEIGHT,
    MOBILE_CORNER, MOBILE_FRAME_END, MOBILE_FRAME_SIDE, PERSON_CIRCLE_RADIUS, PERSON_STENCIL,
    ROBOT_STENCIL, folder_tab_width, hexagon_point, pipe_rx,
};
use crate::export::drawio::{Style, cell, rect_attributes};
use crate::export::svg::escape_xml;
use crate::geometry::{Rect, round2};
use crate::look::{LookElement, NAME, PADDING_X};
use crate::model::LineWeight;

/// An element's text as draw.io HTML: the name in bold, then the type and description in
/// smaller text, each line break kept.
pub fn drawio_label(element: &LookElement) -> String {
    let mut out = format!("<b>{}</b>", escape_xml(&element.label));
    if let Some(t) = &element.look.type_line {
        out.push_str(&format!(
            r#"<br><span style="font-size: 11px">{}</span>"#,
            escape_xml(t)
        ));
    }
    if let Some(d) = element
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
    {
        let lines: Vec<String> = d.lines().map(escape_xml).collect();
        out.push_str(&format!(
            r#"<br><span style="font-size: 13px">{}</span>"#,
            lines.join("<br>")
        ));
    }
    out
}

/// The draw.io cells for a C4 element at `left`, `top` in `parent`: its own cell, which
/// arrows attach to, then any details drawn over it as its children, such as a browser's bar.
pub fn drawio_cells(
    element: &LookElement,
    shape: C4Shape,
    (left, top): (f64, f64),
    parent: &str,
    border: &str,
    weight: LineWeight,
) -> Vec<String> {
    let look = &element.look;
    let rect = element.rect;
    let border = look.border_color.as_deref().unwrap_or(border);
    let fill = look
        .fill
        .as_deref()
        .unwrap_or(if shape == C4Shape::Boundary {
            "none"
        } else {
            "#ffffff"
        });
    let text = look.text_color.as_deref().unwrap_or(crate::look::TEXT);
    let area = shape.text_area_with_icon(
        Rect::new(0.0, 0.0, rect.width, rect.height),
        look.icon.is_some(),
    );
    // A dashed or dotted border, and how see-through it is, on its outline and its details.
    let with_look = |s: Style| {
        let s = if look.dashed || look.dotted {
            s.set("dashed", 1)
        } else {
            s
        };
        let s = if look.dotted {
            s.set("dashPattern", "1 2")
        } else {
            s
        };
        match look.opacity.filter(|o| *o < 1.0) {
            Some(o) => s.num("opacity", round2(o * 100.0)),
            None => s,
        }
    };
    let mut style = Style::new()
        .set("html", 1)
        .set("whiteSpace", "wrap")
        .set("strokeColor", border)
        .num("strokeWidth", weight.width())
        .set("fillColor", fill)
        .set("fontColor", text)
        .num("fontSize", look.name_size.unwrap_or(NAME.size))
        .num("spacingLeft", area.x)
        .num("spacingRight", rect.width - area.right())
        .num("spacingTop", area.y)
        .num("spacingBottom", rect.height - area.bottom());
    let rounded = |s: Style| {
        s.set("rounded", 1)
            .set("absoluteArcSize", 1)
            .num("arcSize", CORNER_RADIUS * 2.0)
    };
    // A person's text is in their box, a child drawn over their own cell.
    let person_box = shape.has_figure_circle().then(|| {
        rounded(style.clone())
            .set("verticalAlign", "top")
            .num("spacingTop", area.y)
    });
    style = match shape {
        C4Shape::Box
        | C4Shape::Component
        | C4Shape::Browser
        | C4Shape::Terminal
        | C4Shape::Window
        | C4Shape::Shell => rounded(style),
        C4Shape::Square => style,
        C4Shape::Ellipse => style
            .set("shape", "ellipse")
            .set("perimeter", "ellipsePerimeter"),
        // Drawn by its circle, a detail on a cell of its own that holds its text and arrows.
        C4Shape::Circle => style.set("fillColor", "none").set("strokeColor", "none"),
        C4Shape::Diamond => style
            .set("shape", "rhombus")
            .set("perimeter", "rhombusPerimeter"),
        // The frame is the cell, in the border colour; the screen is a detail over it.
        C4Shape::MobilePortrait | C4Shape::MobileLandscape => style
            .set("rounded", 1)
            .set("absoluteArcSize", 1)
            .num("arcSize", MOBILE_CORNER * 2.0)
            .set("fillColor", border),
        C4Shape::Folder => style
            .set("shape", "folder")
            .set("tabPosition", "left")
            .num("tabWidth", folder_tab_width(rect.width))
            .num("tabHeight", FOLDER_TAB_HEIGHT),
        C4Shape::Cylinder => style
            .set("shape", "cylinder3")
            .set("boundedLbl", 1)
            .set("backgroundOutline", 1)
            .num("size", CYLINDER_RY),
        C4Shape::Bucket => style.set("shape", format!("stencil({BUCKET_STENCIL})")),
        // draw.io's cylinder turned so its top faces left; its text stays level. The turn leaves
        // the anchor points alone, or draw.io would turn the arrows' ends with it.
        C4Shape::Pipe => style
            .set("shape", "cylinder3")
            .set("direction", "north")
            .set("anchorPointDirection", 0)
            .set("boundedLbl", 1)
            .set("backgroundOutline", 1)
            .num("size", pipe_rx(rect)),
        C4Shape::Hexagon => style
            .set("shape", "hexagon")
            .set("perimeter", "hexagonPerimeter2")
            .set("fixedSize", 1)
            .num("size", round2(hexagon_point(rect))),
        // Nothing of its own: its box and circle are details on top of it.
        C4Shape::Person | C4Shape::Robot => {
            style.set("fillColor", "none").set("strokeColor", "none")
        }
        C4Shape::Boundary => rounded(style)
            .set("container", 1)
            .set("collapsible", 0)
            .set("align", "left")
            .set("verticalAlign", "bottom")
            .num("spacingLeft", PADDING_X)
            .num("spacingBottom", BOUNDARY_TEXT_BOTTOM),
    };
    let style = with_look(style);
    let id = element.id.as_str();
    let label = escape_xml(&drawio_label(element));
    let mut cells = vec![cell(
        id,
        if person_box.is_some() { "" } else { &label },
        &style.build(),
        parent,
        &rect_attributes(Rect::new(left, top, rect.width, rect.height)),
    )];
    // Details, placed in the element: they don't take arrows.
    let detail = |name: &str, style: Style, r: Rect| {
        cell(
            &format!("{id}-{name}"),
            "",
            &with_look(style)
                .set("connectable", 0)
                .set("pointerEvents", 0)
                .set("resizable", 0)
                .build(),
            &escape_xml(id),
            &rect_attributes(r),
        )
    };
    let solid = |color: &str| {
        Style::new()
            .set("html", 1)
            .set("fillColor", color)
            .set("strokeColor", "none")
    };
    match shape {
        C4Shape::Person => {
            let r = PERSON_CIRCLE_RADIUS;
            if let Some(style) = person_box {
                cells.push(cell(
                    &format!("{id}-box"),
                    &label,
                    &style
                        .set("connectable", 0)
                        .set("pointerEvents", 0)
                        .set("resizable", 0)
                        .build(),
                    &escape_xml(id),
                    &rect_attributes(Rect::new(0.0, 0.0, rect.width, rect.height)),
                ));
            }
            // With an icon, which goes in the circle in place of the figure, only the circle.
            let figure = if look.icon.is_some() {
                Style::new()
                    .set("html", 1)
                    .set("shape", "ellipse")
                    .set("fillColor", "#ffffff")
            } else {
                let stencil = if shape == C4Shape::Robot {
                    ROBOT_STENCIL
                } else {
                    PERSON_STENCIL
                };
                Style::new()
                    .set("shape", format!("stencil({stencil})"))
                    .set("html", 1)
                    .set("fillColor", fill)
            };
            cells.push(detail(
                "figure",
                figure
                    .set("strokeColor", border)
                    .num("strokeWidth", weight.width()),
                // Centred on the box's top edge, half of it above.
                Rect::new(rect.width / 2.0 - r, -r, r * 2.0, r * 2.0),
            ));
        }
        C4Shape::Circle => {
            let r = rect.width.min(rect.height) / 2.0;
            cells.push(detail(
                "circle",
                Style::new()
                    .set("html", 1)
                    .set("shape", "ellipse")
                    .set("fillColor", fill)
                    .set("strokeColor", border)
                    .num("strokeWidth", weight.width()),
                Rect::new(
                    rect.width / 2.0 - r,
                    rect.height / 2.0 - r,
                    r * 2.0,
                    r * 2.0,
                ),
            ));
        }
        C4Shape::MobilePortrait | C4Shape::MobileLandscape => {
            let upright = shape == C4Shape::MobilePortrait;
            let (side_x, side_y) = if upright {
                (MOBILE_FRAME_SIDE, MOBILE_FRAME_END)
            } else {
                (MOBILE_FRAME_END, MOBILE_FRAME_SIDE)
            };
            let (bx, by) = if upright {
                (
                    rect.width / 2.0 - 5.0,
                    rect.height - MOBILE_FRAME_END / 2.0 - 5.0,
                )
            } else {
                (
                    rect.width - MOBILE_FRAME_END / 2.0 - 5.0,
                    rect.height / 2.0 - 5.0,
                )
            };
            cells.push(detail(
                "screen",
                Style::new()
                    .set("html", 1)
                    .set("rounded", 1)
                    .set("absoluteArcSize", 1)
                    .set("arcSize", 6)
                    .set("fillColor", fill)
                    .set("strokeColor", "none"),
                Rect::new(
                    side_x,
                    side_y,
                    (rect.width - side_x * 2.0).max(0.0),
                    (rect.height - side_y * 2.0).max(0.0),
                ),
            ));
            cells.push(detail(
                "button",
                solid(fill).set("shape", "ellipse"),
                Rect::new(bx, by, 10.0, 10.0),
            ));
        }
        C4Shape::Browser | C4Shape::Window | C4Shape::Shell => {
            cells.push(detail(
                "bar",
                rounded(solid(border))
                    .set("strokeColor", border)
                    .num("strokeWidth", weight.width()),
                Rect::new(0.0, 0.0, rect.width, BROWSER_BAR),
            ));
            for (i, dx) in [10.0, 20.0, 30.0].into_iter().enumerate() {
                cells.push(detail(
                    &format!("dot-{i}"),
                    solid("#ffffff").set("shape", "ellipse"),
                    Rect::new(dx - 3.5, BROWSER_BAR / 2.0 - 3.5, 7.0, 7.0),
                ));
            }
            if shape == C4Shape::Browser && rect.width > 60.0 {
                cells.push(detail(
                    "address",
                    solid("#ffffff").set("rounded", 1).set("arcSize", 50),
                    Rect::new(40.0, BROWSER_BAR / 2.0 - 4.5, rect.width - 48.0, 9.0),
                ));
            }
        }
        C4Shape::Component => {
            for (i, tab_top) in COMPONENT_TAB_TOPS.into_iter().enumerate() {
                cells.push(detail(
                    &format!("tab-{i}"),
                    Style::new()
                        .set("html", 1)
                        .set("rounded", 1)
                        .set("absoluteArcSize", 1)
                        .set("arcSize", 4)
                        .set("fillColor", fill)
                        .set("strokeColor", border)
                        .num("strokeWidth", weight.width()),
                    Rect::new(
                        -COMPONENT_TAB_WIDTH / 2.0,
                        tab_top,
                        COMPONENT_TAB_WIDTH,
                        COMPONENT_TAB_HEIGHT,
                    ),
                ));
            }
        }
        _ => {}
    }
    // A terminal's prompt, and a shell's, under its bar.
    if matches!(shape, C4Shape::Terminal | C4Shape::Shell) {
        let top = if shape == C4Shape::Shell {
            BROWSER_BAR
        } else {
            0.0
        };
        cells.push(
            detail(
                "prompt",
                Style::new()
                    .set("text", 1)
                    .set("html", 1)
                    .set("fillColor", "none")
                    .set("strokeColor", "none")
                    .set("fontColor", border)
                    .set("fontStyle", 1)
                    .set("fontSize", 18)
                    .set("align", "left")
                    .set("verticalAlign", "top")
                    .set("spacing", 0)
                    .set("whiteSpace", "nowrap"),
                Rect::new(10.0, top + 4.0, 30.0, 24.0),
            )
            .replace(r#"value="""#, r#"value="&amp;gt;_""#),
        );
    }
    // Over the shape's details, such as a person's box. draw.io takes a data URI without
    // ";base64", as ";" ends a style's entry.
    if let Some(icon) = &look.icon {
        cells.push(detail(
            "icon",
            Style::new()
                .set("shape", "image")
                .set("image", icon.replace(";base64", ""))
                .set("imageAspect", 1)
                .set("html", 1),
            shape.icon_rect(Rect::new(0.0, 0.0, rect.width, rect.height)),
        ));
    }
    cells
}
