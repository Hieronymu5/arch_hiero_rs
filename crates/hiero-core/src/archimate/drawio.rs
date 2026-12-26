//! Exporting ArchiMate 4 shapes and symbols to draw.io.

use crate::export::drawio::{Style, cell, rect_attributes};
use crate::export::svg::escape_xml;
use crate::geometry::Rect;
use crate::look::{LookElement, TEXT};
use crate::model::LineWeight;

use super::{ArchimateFigure, ArchimateShape, Symbol};

/// The draw.io cells for an element at `left`, `top` in `parent`: one of draw.io's ArchiMate 3
/// shapes, and its domain letter in a cell of its own inside it.
pub fn drawio_cell(
    element: &LookElement,
    figure: ArchimateFigure,
    (left, top): (f64, f64),
    parent: &str,
    border: &str,
    weight: LineWeight,
) -> String {
    let look = &element.look;
    let rect = element.rect;
    let stroke = look.border_color.as_deref().unwrap_or(border);
    let width = look.stroke_width.unwrap_or_else(|| weight.width());
    let geometry = rect_attributes(Rect::new(left, top, rect.width, rect.height));
    if figure.shape.is_junction() {
        let style = Style::new()
            .set("ellipse", 1)
            .set("html", 1)
            .set("outlineConnect", 0)
            .set(
                "fillColor",
                if figure.shape == ArchimateShape::JunctionAnd {
                    stroke
                } else {
                    "#ffffff"
                },
            )
            .set("strokeColor", stroke)
            .num("strokeWidth", width);
        return cell(element.id.as_str(), "", &style.build(), parent, &geometry);
    }
    if let ArchimateShape::Symbol(symbol) = figure.shape {
        return drawio_symbol_cell(element, figure, symbol, &geometry, parent, stroke, width);
    }
    let grouping = figure.shape == ArchimateShape::Grouping;
    let mut style = Style::new()
        .set("html", 1)
        .set("outlineConnect", 0)
        .set("whiteSpace", "wrap")
        .set("shape", "mxgraph.archimate3.application")
        .set("appType", figure.app_type)
        .set(
            "archiType",
            match figure.shape {
                ArchimateShape::Rounded => "rounded",
                ArchimateShape::Chamfered => "oct",
                _ => "square",
            },
        );
    if grouping {
        style = style.set("dashed", 1);
    }
    if figure.holds {
        style = style
            .set("container", 1)
            .set("collapsible", 0)
            .set("verticalAlign", "top")
            .set("align", "center")
            .set("spacingTop", 4);
    }
    let fill = if grouping {
        "none"
    } else {
        look.fill.as_deref().unwrap_or("#ffffff")
    };
    let style = style
        .set("fillColor", fill)
        .set("strokeColor", stroke)
        .num("strokeWidth", width)
        .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
        .set("fontSize", 13);
    let mut out = cell(
        element.id.as_str(),
        &escape_xml(&escape_xml(&element.label)),
        &style.build(),
        parent,
        &geometry,
    );
    out.push_str(&letter_cell(element, figure, stroke));
    out
}

/// A symbol's draw.io cell: draw.io's own ArchiMate 3 symbol where it has one, with its name
/// under the small ones.
fn drawio_symbol_cell(
    element: &LookElement,
    figure: ArchimateFigure,
    symbol: Symbol,
    geometry: &str,
    parent: &str,
    stroke: &str,
    width: f64,
) -> String {
    let look = &element.look;
    let mut style = Style::new()
        .set("html", 1)
        .set("outlineConnect", 0)
        .set("whiteSpace", "wrap");
    let archimate = |name: &str| format!("mxgraph.archimate3.{name}");
    style = match symbol {
        Symbol::Grouping => style
            .set("shape", archimate("grouping"))
            .set("dashed", 1)
            .set("dashPattern", "6 4")
            .set("verticalAlign", "top")
            .set("align", "left")
            .set("spacingTop", 4)
            .set("spacingLeft", 8),
        Symbol::Oval => style.set("ellipse", 1),
        Symbol::Cloud => style.set("shape", "cloud"),
        Symbol::Service => style.set("rounded", 1).set("arcSize", 50),
        Symbol::Artifact => style.set("shape", "note").set("size", 16),
        Symbol::Deliverable => style.set("shape", "document"),
        _ => {
            let name = match symbol {
                Symbol::Event => "event",
                Symbol::ValueStream => "valueStream",
                Symbol::Process => "process",
                Symbol::Function => "function",
                Symbol::Role => "role",
                Symbol::Object => "businessObject",
                Symbol::Product => "product",
                Symbol::Component => "component",
                Symbol::Node => "node",
                Symbol::Device => "device",
                Symbol::Facility => "facility",
                Symbol::Actor => "actor",
                Symbol::Interface => "interface",
                Symbol::Location => "location",
                Symbol::Collaboration => "collaboration",
                _ => "systemSoftware",
            };
            style.set("shape", archimate(name))
        }
    };
    if symbol.label_below() {
        style = style
            .set("verticalLabelPosition", "bottom")
            .set("verticalAlign", "top");
    }
    let style = style
        .set("fillColor", look.fill.as_deref().unwrap_or("#ffffff"))
        .set("strokeColor", stroke)
        .num("strokeWidth", width)
        .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
        .set("fontSize", 13);
    let style = match (figure.holds, symbol) {
        (false, _) => style,
        (true, Symbol::Grouping) => style.set("container", 1).set("collapsible", 0),
        (true, _) => style
            .set("container", 1)
            .set("collapsible", 0)
            .set("verticalAlign", "top")
            .set("align", "center")
            .set("spacingTop", 4),
    };
    let mut out = cell(
        element.id.as_str(),
        &escape_xml(&escape_xml(&element.label)),
        &style.build(),
        parent,
        geometry,
    );
    out.push_str(&letter_cell(element, figure, stroke));
    out
}

/// The cell of an element's domain letter, inside it, after a line break; nothing without one.
fn letter_cell(element: &LookElement, figure: ArchimateFigure, stroke: &str) -> String {
    let mut out = String::new();
    if let Some(letter) = figure.letter {
        let style = Style::new()
            .set("text", 1)
            .set("html", 1)
            .set("align", "left")
            .set("verticalAlign", "top")
            .set("strokeColor", "none")
            .set("fillColor", "none")
            .set("fontColor", stroke)
            .set("fontSize", 11)
            .set("fontStyle", 1)
            .set("spacing", 0)
            .set("spacingLeft", 2)
            .set("spacingTop", 1);
        let x = if figure.shape == ArchimateShape::Chamfered {
            8.0
        } else {
            4.0
        };
        out.push('\n');
        out.push_str(&cell(
            &format!("{}-domain-letter", element.id),
            &letter.to_string(),
            &style.build(),
            element.id.as_str(),
            &rect_attributes(Rect::new(x, 2.0, 16.0, 16.0)),
        ));
    }
    out
}
