//! The draw.io cells of an element, by its shape.

use super::super::{
    BACKGROUND, BOX_FILL, CLOUD_DROP, CLOUD_TEXT_INSET, FIGURE_NAME_GAP, LookElement, NameAt,
    PHYSICAL_FIGURE_NAME, PhysicalFigure, Rect, SECTION_NAME_GAP, Shape, Style, TEXT, base_style,
    cell, container_description, database, escape_xml, figure_style, fmt_num, font_metrics,
    physical_figure_stencil, rect_attributes, round2, rounded, rounded_by, with_spacing,
};
use super::Page;
use crate::export::stencils::{CLOUD_STENCIL, SECTION_STENCIL};
use crate::figures::figure_rect;
use crate::look::{CONTAINER_ICON, Look};

/// The cell of element `e`.
pub(in super::super) fn element_cell(page: &Page, e: &LookElement) -> String {
    let Page { colors, weight, .. } = *page;
    let look = &e.look;
    let borders = &colors.borders;
    let (left, top, parent) = page.place(e);
    match look.shape {
        Shape::Actor | Shape::Database | Shape::Storage | Shape::File => {
            page.cell(e, &e.label, &figure_style(look, colors, weight))
        }
        Shape::Physical(figure) => physical_cells(page, e, figure),
        Shape::C4(shape) => {
            crate::c4::drawio_cells(&e.view(), shape, (left, top), &parent, borders, weight)
                .join("\n")
        }
        Shape::Flow(shape) => {
            crate::flowchart::drawio_cell(&e.view(), shape, (left, top), &parent, borders, weight)
        }
        Shape::Archimate(figure) => {
            crate::archimate::drawio_cell(&e.view(), figure, (left, top), &parent, borders, weight)
        }
        Shape::Table => crate::table::drawio_cells(
            &e.view(),
            &look.attributes,
            (left, top),
            &parent,
            own_border(page, look),
        )
        .join("\n"),
        Shape::State(shape) => shape
            .drawio_cells(&e.view(), (left, top), &parent, weight)
            .join("\n"),
        Shape::Section => section_cell(page, e),
        Shape::Container => container_cell(page, e),
        Shape::Box if !look.attributes.is_empty() => attributes_cell(page, e),
        Shape::Box
            if look.divider && e.description.as_ref().is_some_and(|d| !d.trim().is_empty()) =>
        {
            divided_cell(page, e)
        }
        Shape::Box | Shape::Cloud => box_cell(page, e),
    }
}

/// The diagram's base style, with the element's own border colour when it has one.
fn own_border(page: &Page, look: &Look) -> Style {
    let style = base_style(page.colors, page.weight);
    match &look.border_color {
        Some(border) => style.set("strokeColor", border),
        None => style,
    }
}

/// A physical diagram's figure, its name under it, and any text on it in a cell of its own.
fn physical_cells(page: &Page, e: &LookElement, figure: PhysicalFigure) -> String {
    let look = &e.look;
    let (left, top, parent) = page.place(e);
    if let (PhysicalFigure::Icon, Some(icon)) = (figure, &look.icon) {
        return icon_figure_cells(page, e, figure, icon);
    }
    let style = own_border(page, look)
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
    let mut out = page.cell(e, &e.label, &style);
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

/// An element's icon, over a cell with its name under it.
fn icon_figure_cells(page: &Page, e: &LookElement, figure: PhysicalFigure, icon: &str) -> String {
    let (left, top, parent) = page.place(e);
    let style = base_style(page.colors, page.weight)
        .set("fillColor", "none")
        .set("strokeColor", "none")
        .set("align", "center")
        .set("verticalAlign", "top")
        .num("spacingTop", figure.size().height + FIGURE_NAME_GAP)
        .set("fontColor", e.look.text_color.as_deref().unwrap_or(TEXT))
        .set("fontStyle", 1)
        .num("fontSize", PHYSICAL_FIGURE_NAME.size);
    let area = Rect::new(left, top, e.rect.width, e.rect.height);
    format!(
        "{}\n{}",
        page.cell(e, &e.label, &style),
        icon_cell(e, icon, &parent, figure_rect(area, figure))
    )
}

/// The cell of element `e`'s icon, a Base64 data URI, at `rect` in `parent`. draw.io takes the
/// URI without ";base64", as ";" ends a style's entry.
fn icon_cell(e: &LookElement, icon: &str, parent: &str, rect: Rect) -> String {
    let style = Style::new()
        .set("shape", "image")
        .set("image", icon.replace(";base64", ""))
        .set("imageAspect", 1)
        .set("html", 1)
        .set("pointerEvents", 0);
    cell(
        &format!("{}-icon", e.id),
        "",
        &style.build(),
        parent,
        &rect_attributes(rect),
    )
}

/// A line broken by its name.
fn section_cell(page: &Page, e: &LookElement) -> String {
    let look = &e.look;
    let Page { weight, .. } = *page;
    let style = own_border(page, look)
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
    page.cell(e, &name, &style)
}

/// A frame with its name, and any description, along its top or bottom.
fn container_cell(page: &Page, e: &LookElement) -> String {
    let look = &e.look;
    let Page { colors, weight, .. } = *page;
    let mut style = base_style(colors, weight);
    style = if look.square {
        style.set("rounded", 0)
    } else {
        rounded_by(style, look.radius())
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
    if let Some(opacity) = look.fill_opacity {
        style = style.num("fillOpacity", round2(opacity * 100.0));
    }
    // A name in a corner, such as a network's or a zone's, as in the editor.
    if matches!(look.name_at, NameAt::TopLeft | NameAt::BottomLeft) {
        // Beside an icon in the same corner.
        let beside_icon = look.icon.is_some() && look.name_at == NameAt::TopLeft;
        style = style
            .set("align", "left")
            .set("spacingLeft", if beside_icon { 40 } else { 10 });
    }
    if matches!(look.name_at, NameAt::TopRight | NameAt::BottomRight) {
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
    let usual_size = if matches!(look.name_at, NameAt::BottomLeft | NameAt::BottomRight) {
        16.0
    } else {
        20.0
    };
    let style = style
        .set(
            "verticalAlign",
            if matches!(
                look.name_at,
                NameAt::BottomLeft | NameAt::BottomRight | NameAt::BottomCenter
            ) {
                "bottom"
            } else {
                "top"
            },
        )
        .set("fontStyle", 1)
        .num("fontSize", look.name_size.unwrap_or(usual_size));
    let label = container_label(e);
    let container = page.cell(e, &label, &style);
    match &look.icon {
        Some(icon) => {
            let icon = icon_cell(e, icon, &escape_xml(e.id.as_str()), CONTAINER_ICON);
            format!("{container}\n{icon}")
        }
        None => container,
    }
}

/// A container's name, and any description under it in a smaller regular font, at the size the
/// editor draws it, keeping its line breaks for draw.io to wrap.
fn container_label(e: &LookElement) -> String {
    let look = &e.look;
    let description = container_description(
        e.description.as_deref(),
        e.rect.width,
        font_metrics(),
        look.description_size,
    );
    if description.lines.is_empty() {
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
    }
}

/// A box with its name and description over a line, then a row for each attribute.
fn attributes_cell(page: &Page, e: &LookElement) -> String {
    let look = &e.look;
    let Page { colors, .. } = *page;
    let border = look.border_color.as_deref().unwrap_or(&colors.borders);
    let html = crate::entity_attributes::drawio_html(&e.view(), &look.attributes, border);
    let style = rounded(own_border(page, look))
        .set("verticalAlign", "top")
        .set("align", "left")
        .num("spacing", 0.0)
        .num("spacingTop", 2.0)
        .num("spacingBottom", 2.0)
        .set("fillColor", look.fill.as_deref().unwrap_or(BOX_FILL))
        .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
        .num("fontSize", look.name_size.unwrap_or(16.0));
    page.cell(e, &html, &style)
}

/// A box with its name in its upper half and its description in its lower, a line between them:
/// a table of two rows, as draw.io's own text can't be parted.
fn divided_cell(page: &Page, e: &LookElement) -> String {
    let look = &e.look;
    let Page { colors, weight, .. } = *page;
    let border = look.border_color.as_deref().unwrap_or(&colors.borders);
    let name_size = look.name_size.unwrap_or(16.0);
    let description_size = look
        .description_size
        .unwrap_or(crate::look::DESCRIPTION.size);
    let upper = (e.rect.height / 2.0).round();
    let description = e.description.as_deref().map(str::trim).unwrap_or_default();
    let lines: Vec<String> = description.lines().map(escape_xml).collect();
    let row = |height: f64, extra: &str, size: f64, text: &str| {
        format!(
            r#"<tr><td style="height:{}px;padding:4px 8px;text-align:center;vertical-align:middle;{extra}font-size:{}px">{text}</td></tr>"#,
            fmt_num(height),
            fmt_num(size),
        )
    };
    let html = format!(
        r#"<table style="width:100%;height:{}px;border-collapse:collapse;table-layout:fixed">{}{}</table>"#,
        fmt_num(e.rect.height),
        row(
            upper,
            &format!(
                "border-bottom:{}px solid {};",
                fmt_num(weight.width()),
                escape_xml(border)
            ),
            name_size,
            &format!("<b>{}</b>", escape_xml(&e.label)),
        ),
        row(
            e.rect.height - upper,
            "",
            description_size,
            &lines.join("<br>"),
        ),
    );
    let style = rounded_by(own_border(page, look), look.radius())
        .set("verticalAlign", "middle")
        .set("align", "center")
        .set("spacing", 0)
        .set("fillColor", look.fill.as_deref().unwrap_or(BOX_FILL))
        .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
        .num("fontSize", name_size);
    page.cell(e, &html, &style)
}

/// A box or a cloud, with its name and any description inside it.
fn box_cell(page: &Page, e: &LookElement) -> String {
    let look = &e.look;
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
    let mut style = own_border(page, look);
    style = if look.shape == Shape::Cloud {
        with_spacing(style.set("shape", format!("stencil({CLOUD_STENCIL})")))
            .num("spacingLeft", inset)
            .num("spacingRight", inset)
            .num("spacingTop", round2(6.0 + e.rect.height * CLOUD_DROP * 2.0))
    } else {
        with_spacing(rounded_by(style, look.radius()))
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
    page.cell(e, &label, &style)
}
