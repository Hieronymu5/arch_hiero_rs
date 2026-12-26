//! How a database table is drawn, on the canvas and in the exports: a band with its name, then
//! a row for each attribute, with its keys, name, and type each in a column. A port of the
//! prototype's `utils/erd/table-drawing.ts` and `utils/diagram-drawio/table.ts`.

use crate::entity_attributes::EntityAttribute;
use crate::export::drawio::{Style, cell, rect_attributes};
use crate::export::svg::escape_xml;
use crate::geometry::{Point, Rect, Size, round2};
use crate::look::{BOX_FILL, LookElement, TEXT};
use crate::model::LineWeight;
use crate::scene::{Anchor, Node, Paint};
use crate::text::{EstimateText, MeasureText, Weight};

/// The height of the band with its name, of each row, and of the space under the last.
pub const HEADER: f64 = 34.0;
pub const ROW: f64 = 20.0;
const BOTTOM: f64 = 6.0;
const NAME_SIZE: f64 = 15.0;
const TEXT_SIZE: f64 = 13.0;
const KEY_SIZE: f64 = 11.0;
const PADDING: f64 = 10.0;
/// Between the widest name and the types.
const GAP: f64 = 12.0;
/// Kept free on either side of the name, for the mark of a linked diagram.
const NAME_MARGIN: f64 = 26.0;
const MIN_WIDTH: f64 = 120.0;
/// How strong an optional attribute's text is: dimmed a little, and still easy to read (AA).
const OPTIONAL_OPACITY: f64 = 0.7;

/// draw.io's bits for a cell's bold and underlined text.
const BOLD: u8 = 1;
const UNDERLINE: u8 = 4;

/// An attribute's name as drawn, with "?" after an optional one.
fn name_of(attribute: &EntityAttribute) -> String {
    let optional = if attribute.is_required() { "" } else { "?" };
    format!("{}{optional}", attribute.name)
}

fn name_weight(attribute: &EntityAttribute) -> Weight {
    if attribute.is_required() {
        Weight::SemiBold
    } else {
        Weight::Regular
    }
}

fn widest(widths: impl Iterator<Item = f64>) -> f64 {
    widths.fold(0.0, f64::max)
}

/// How wide the column with the keys is: none when no attribute is one.
fn key_column_width(attributes: &[EntityAttribute], measure: &dyn MeasureText) -> f64 {
    let widest = widest(
        attributes
            .iter()
            .map(|a| measure.width(a.key_label(), KEY_SIZE, Weight::Bold)),
    );
    if widest > 0.0 {
        widest.ceil() + PADDING * 2.0
    } else {
        0.0
    }
}

/// How wide the widest name, with the space before it, and the widest type are.
fn column_widths(attributes: &[EntityAttribute], measure: &dyn MeasureText) -> (f64, f64) {
    let names = attributes
        .iter()
        .map(|a| measure.width(&name_of(a), TEXT_SIZE, name_weight(a)));
    let types = attributes
        .iter()
        .filter_map(|a| a.data_type.as_deref())
        .map(|t| measure.width(t, TEXT_SIZE, Weight::Regular));
    (PADDING + widest(names), widest(types))
}

/// Where the types start in a table `width` wide: halfway across it, unless a long name pushes
/// them right, or a long type needs them further left.
fn type_column_x(attributes: &[EntityAttribute], width: f64, measure: &dyn MeasureText) -> f64 {
    let (name, data_type) = column_widths(attributes, measure);
    let after_names = key_column_width(attributes, measure) + name + GAP;
    after_names
        .max((width / 2.0).min(width - PADDING - data_type))
        .round()
}

/// The smallest size that shows a table's name and attributes whole, on the grid.
pub fn size(label: &str, attributes: &[EntityAttribute], measure: &dyn MeasureText) -> Size {
    let (name, data_type) = column_widths(attributes, measure);
    let types = if data_type > 0.0 {
        GAP + data_type
    } else {
        0.0
    };
    let width = MIN_WIDTH
        .max(measure.width(label, NAME_SIZE, Weight::Bold) + NAME_MARGIN * 2.0)
        .max(key_column_width(attributes, measure) + name + types + PADDING);
    Size::new(
        (width / 20.0).ceil() * 20.0,
        HEADER + attributes.len().max(1) as f64 * ROW + BOTTOM,
    )
}

/// `nodes` dimmed, for an optional attribute's text.
fn dimmed(nodes: Vec<Node>) -> Node {
    Node::group(
        None,
        Paint {
            opacity: Some(OPTIONAL_OPACITY),
            ..Paint::default()
        },
        nodes,
    )
}

/// The nodes of a table, its outline as thick as `weight`: its name in a band of its fill, and
/// its look's attributes in rows under it.
pub fn draw(
    element: &LookElement,
    measure: &dyn MeasureText,
    borders: &str,
    weight: LineWeight,
) -> Vec<Node> {
    let Rect { width, height, .. } = element.rect;
    let look = &element.look;
    let attributes = &look.attributes;
    let border = look.border_color.as_deref().unwrap_or(borders);
    let fill = look.fill.as_deref().unwrap_or(BOX_FILL);
    let key_width = key_column_width(attributes, measure);
    let type_x = type_column_x(attributes, width, measure);
    let line = |from: (f64, f64), to: (f64, f64)| {
        Node::line(
            Point::new(from.0, from.1),
            Point::new(to.0, to.1),
            Paint::stroke(border, 1.0),
        )
    };
    let whole = Rect::new(0.0, 0.0, width, height);
    let mut nodes = vec![
        Node::rect(whole, 0.0, Paint::fill(BOX_FILL)),
        Node::rect(Rect::new(0.0, 0.0, width, HEADER), 0.0, Paint::fill(fill)),
        line((0.0, HEADER), (width, HEADER)),
    ];
    if key_width > 0.0 {
        nodes.push(line((key_width, HEADER), (key_width, height)));
    }
    nodes.push(Node::rect(
        whole,
        0.0,
        Paint::fill_stroke("none", border, weight.width())
            .dashed(look.dashed.then_some((6.0, 4.0))),
    ));
    let text = |x: f64, y: f64, size: f64, weight: Weight, text: &str| {
        Node::text(Point::new(round2(x), y), Anchor::Start, size, weight, text)
    };
    nodes.push(Node::text(
        Point::new(round2(width / 2.0), 22.0),
        Anchor::Middle,
        NAME_SIZE,
        Weight::Bold,
        element.label.clone(),
    ));
    for (i, attribute) in attributes.iter().enumerate() {
        let y = HEADER + i as f64 * ROW + 16.0;
        let mut row = Vec::new();
        let key = attribute.key_label();
        if !key.is_empty() {
            row.push(text(PADDING, y, KEY_SIZE, Weight::Bold, key));
        }
        let (name, name_x) = (name_of(attribute), key_width + PADDING);
        let weight = name_weight(attribute);
        row.push(text(name_x, y, TEXT_SIZE, weight, &name));
        if attribute.primary_key {
            let end = name_x + measure.width(&name, TEXT_SIZE, weight);
            row.push(Node::line(
                Point::new(round2(name_x), y + 2.0),
                Point::new(round2(end), y + 2.0),
                Paint::stroke(TEXT, 1.0),
            ));
        }
        if let Some(data_type) = &attribute.data_type {
            row.push(text(type_x, y, TEXT_SIZE, Weight::Regular, data_type));
        }
        if attribute.is_required() {
            nodes.extend(row);
        } else {
            nodes.push(dimmed(row));
        }
    }
    vec![Node::group(
        Some(Point::new(round2(element.rect.x), round2(element.rect.y))),
        Paint::default(),
        nodes,
    )]
}

/// A table as draw.io's own table: its name in the header, and a row for each attribute with a
/// cell for its keys, when the table has any, its name, and its type, so it can be edited there
/// as any other. `style` is the diagram's base style, with the table's border colour.
pub(crate) fn drawio_cells(
    element: &LookElement,
    (left, top): (f64, f64),
    parent: &str,
    style: Style,
) -> Vec<String> {
    let Rect { width, height, .. } = element.rect;
    let look = &element.look;
    let attributes = &look.attributes;
    let id = element.id.as_str();
    let html = |text: &str| escape_xml(&escape_xml(text));
    let border = look.border_color.as_deref().unwrap_or("inherit");
    let mut table = style
        .set("shape", "table")
        .num("startSize", HEADER)
        .set("container", 1)
        .set("collapsible", 0)
        .set("childLayout", "tableLayout")
        .set("fixedRows", 1)
        .set("rowLines", 0)
        .set("columnLines", 0)
        .set("align", "center")
        .set("fontStyle", BOLD)
        .num("fontSize", NAME_SIZE)
        .set("fillColor", look.fill.as_deref().unwrap_or(BOX_FILL))
        .set("swimlaneFillColor", BOX_FILL);
    if look.dashed {
        table = table.set("dashed", 1);
    }
    let mut cells = vec![cell(
        id,
        &html(&element.label),
        &table.build(),
        parent,
        &rect_attributes(Rect::new(left, top, width, height)),
    )];
    // No lines of its own: the table's border and header line are enough.
    let no_sides = |style: Style| {
        style
            .set("top", 0)
            .set("left", 0)
            .set("bottom", 0)
            .set("right", 0)
    };
    let key_width = key_column_width(attributes, &EstimateText);
    let name_width = type_column_x(attributes, width, &EstimateText) - key_width;
    for (i, attribute) in attributes.iter().enumerate() {
        let row_id = format!("{id}-row-{i}");
        let row = no_sides(
            Style::new()
                .set("shape", "tableRow")
                .set("horizontal", 0)
                .set("startSize", 0)
                .set("swimlaneHead", 0)
                .set("swimlaneBody", 0)
                .set("fillColor", "none")
                .set("collapsible", 0)
                .set("dropTarget", 0)
                .set("points", "[[0,0.5],[1,0.5]]")
                .set("portConstraint", "eastwest"),
        );
        cells.push(cell(
            &row_id,
            "",
            &row.build(),
            &escape_xml(id),
            &rect_attributes(Rect::new(0.0, HEADER + i as f64 * ROW, width, ROW)),
        ));
        let required = attribute.is_required();
        let base = || {
            let style = no_sides(
                Style::new()
                    .set("shape", "partialRectangle")
                    .set("html", 1)
                    .set("whiteSpace", "nowrap")
                    .set("connectable", 0)
                    .set("fillColor", "none")
                    .set("strokeColor", "inherit"),
            )
            .set("fontColor", TEXT)
            .num("fontSize", TEXT_SIZE);
            if required {
                style
            } else {
                style.num("textOpacity", OPTIONAL_OPACITY * 100.0)
            }
        };
        let mut part = |name: &str, text: &str, x: f64, part_width: f64, style: &Style| {
            cells.push(cell(
                &format!("{row_id}-{name}"),
                &html(text),
                &style.build(),
                &escape_xml(&row_id),
                &rect_attributes(Rect::new(x, 0.0, part_width, ROW)),
            ));
        };
        if key_width > 0.0 {
            let style = base()
                .set("right", 1)
                .set("strokeColor", border)
                .set("fontStyle", BOLD)
                .num("fontSize", KEY_SIZE);
            part("key", attribute.key_label(), 0.0, key_width, &style);
        }
        let bold = if required { BOLD } else { 0 };
        let underline = if attribute.primary_key { UNDERLINE } else { 0 };
        let style = base()
            .set("align", "left")
            .set("spacingLeft", 8)
            .set("fontStyle", bold + underline);
        part("name", &name_of(attribute), key_width, name_width, &style);
        // draw.io keeps 2 pixels clear around a cell's text itself.
        let style = base().set("align", "left").set("spacingLeft", -2);
        let type_x = key_width + name_width;
        let data_type = attribute.data_type.as_deref().unwrap_or_default();
        part("type", data_type, type_x, width - type_x, &style);
    }
    cells
}

#[cfg(test)]
mod tests;
