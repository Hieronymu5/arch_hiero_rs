//! A conceptual entity's or a database table's attributes: in order, each with a name, a type of
//! any text, whether it's required, and, for a table's, whether it's a key ([`crate::table`]
//! draws those). While the diagram shows them, an entity draws them as rows under its
//! name, below a line, growing to fit them without changing its stored size.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::export::svg::escape_xml;
use crate::file_check::{Fields, chars, must_be};
use crate::geometry::{Point, Rect, Size, fmt_num, round2};
use crate::look::{
    DESCRIPTION_GAP, LookElement, NAME, PADDING_X, box_text_height, description_style, text_lines,
};
use crate::name_size::on_grid;
use crate::scene::{Anchor, Node, Paint};
use crate::text::{EstimateText, MeasureText, TextStyle, Weight, wrap_text};

/// The diagram field that shows entities' attributes, left out when they're hidden.
pub const SHOW_ENTITY_ATTRIBUTES: &str = "showEntityAttributes";
/// The most characters an attribute's name can have.
pub const NAME_MAX: usize = 80;
/// The most characters an attribute's type can have.
pub const TYPE_MAX: usize = 80;
/// The widest an entity grows to fit its attributes, so long names and types stay tidy.
pub const MAX_AUTO_WIDTH: f64 = 400.0;

/// The message for an attribute's name that's too long.
pub fn name_too_long() -> String {
    format!("An attribute’s name must be {NAME_MAX} characters or fewer.")
}

/// The message for an attribute's type that's too long.
pub fn type_too_long() -> String {
    format!("An attribute’s type must be {TYPE_MAX} characters or fewer.")
}

/// One of an entity's or a table's attributes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityAttribute {
    pub name: String,
    /// Its type, in any words, such as `string`, `uuid`, or `DiagramTag[]`. Unset means none.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub data_type: Option<String>,
    /// Left out when it's optional.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    /// Whether it's in a table's primary key, which makes it required without saying so. Only a
    /// table's or view's attributes have keys.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub primary_key: bool,
    /// Whether it refers to another table's row.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub foreign_key: bool,
}

impl EntityAttribute {
    /// An optional attribute called `name`, with no type.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Whether every row has a value for it: it's required, or in the primary key.
    pub const fn is_required(&self) -> bool {
        self.required || self.primary_key
    }

    /// "PK", "FK", "PK, FK", or nothing for one that's no key.
    pub const fn key_label(&self) -> &'static str {
        match (self.primary_key, self.foreign_key) {
            (true, true) => "PK, FK",
            (true, false) => "PK",
            (false, true) => "FK",
            (false, false) => "",
        }
    }

    /// Its name as drawn, with "?" after an optional one.
    pub fn shown_name(&self) -> String {
        let optional = if self.is_required() { "" } else { "?" };
        format!("{}{optional}", self.name)
    }

    /// How its name is drawn: bold when it's required.
    pub const fn name_weight(&self) -> Weight {
        if self.is_required() {
            Weight::SemiBold
        } else {
            Weight::Regular
        }
    }
}

/// `attributes` as they're kept: names and types trimmed, an empty type left out, any
/// without a name dropped, and a primary key not said to be required, as it always is.
pub fn tidy(attributes: Vec<EntityAttribute>) -> Vec<EntityAttribute> {
    attributes
        .into_iter()
        .filter_map(|a| {
            let name = a.name.trim();
            (!name.is_empty()).then(|| EntityAttribute {
                name: name.to_owned(),
                data_type: a
                    .data_type
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned),
                required: a.required && !a.primary_key,
                primary_key: a.primary_key,
                foreign_key: a.foreign_key,
            })
        })
        .collect()
}

/// Why `attributes` can't be kept, as the Properties panel says, or nothing: a row with a type
/// or ticked Required or as a key needs a name, and names and types have their limits. Blank rows are
/// left out.
pub fn problem(attributes: &[EntityAttribute]) -> Option<String> {
    for a in attributes {
        let name = a.name.trim();
        let data_type = a.data_type.as_deref().map_or("", str::trim);
        if name.is_empty() && (!data_type.is_empty() || a.is_required() || a.foreign_key) {
            return Some("Enter a name for every attribute.".into());
        }
        if chars(name) > NAME_MAX {
            return Some(name_too_long());
        }
        if chars(data_type) > TYPE_MAX {
            return Some(type_too_long());
        }
    }
    None
}

/// Checks a file's entity's or table's `attributes`: a list, left out when empty, of objects with
/// a name, any type, and `required` only when true. When `keyed`, as a table's, they can have
/// `primaryKey` and `foreignKey` too, only when true.
pub fn check_attributes(at: &Fields<'_>, keyed: bool) -> Result<(), String> {
    const FLAGS: [&str; 3] = ["required", "primaryKey", "foreignKey"];
    let flags = if keyed { &FLAGS[..] } else { &FLAGS[..1] };
    let known = [&["name", "type"], flags].concat();
    let Some(attributes) = at.optional("attributes")? else {
        return Ok(());
    };
    let Some(attributes) = attributes.as_array() else {
        return at.fail(must_be("attributes", "a list"));
    };
    for (i, attribute) in attributes.iter().enumerate() {
        let Some(object) = attribute.as_object() else {
            return at.fail("An attribute must be an object.");
        };
        let one = Fields::new(format!("{} attribute {}", at.at, i + 1), object);
        one.no_unknown(&known, "an attribute")?;
        match object.get("name") {
            Some(Value::String(name)) if !name.trim().is_empty() => {
                if chars(name) > NAME_MAX {
                    return one.fail(name_too_long());
                }
            }
            None | Some(Value::Null | Value::String(_)) => {
                return one.fail("Enter the attribute’s name.");
            }
            Some(_) => return one.fail(must_be("name", "text")),
        }
        one.optional_text("type", TYPE_MAX, &type_too_long())?;
        for flag in flags {
            if let Some(value) = one.optional(flag)?
                && *value != Value::Bool(true)
            {
                return one.fail(must_be(flag, "true"));
            }
        }
    }
    Ok(())
}

/// The size of an entity's attribute rows, from its name's: smaller, and never under 10.
pub fn font_size(name_size: f64) -> f64 {
    (name_size * 0.78).round().max(10.0)
}

/// How tall each attribute row is, for rows of `size`.
pub fn row_height(size: f64) -> f64 {
    (size * 1.45).round()
}

/// The name's style, in its own size, as `draw_element` sets it.
fn name_style(name_size: f64) -> TextStyle {
    TextStyle {
        size: name_size,
        line_height: (name_size * 1.5).round(),
        ..NAME
    }
}

/// Between the widest name and the types.
const COLUMN_GAP: f64 = 12.0;
/// Between a name that's cut short and its type.
const CUT_GAP: f64 = 6.0;
/// The space on each side of the rows in draw.io's HTML.
const DRAWIO_PADDING: f64 = 8.0;

/// Where an entity's attributes' names and types go: names on the left, and types in a column
/// of their own, as a table's are.
struct Columns {
    /// Whether any attribute has a type.
    has_types: bool,
    /// The narrowest box that shows every name and type whole.
    min_width: f64,
    /// Where the types start, from the box's left: halfway across it, unless a long name pushes
    /// them right, or a long type needs them further left.
    type_x: f64,
}

/// The columns of `attributes` in rows of `size`, in a box `width` wide with `padding` on each
/// side.
fn columns(
    attributes: &[EntityAttribute],
    width: f64,
    size: f64,
    padding: f64,
    measure: &dyn MeasureText,
) -> Columns {
    let names = attributes
        .iter()
        .map(|a| measure.width(&a.shown_name(), size, a.name_weight()))
        .fold(0.0, f64::max);
    let types = attributes
        .iter()
        .filter_map(|a| a.data_type.as_deref())
        .map(|t| measure.width(t, size, Weight::Regular))
        .fold(0.0, f64::max);
    let has_types = attributes.iter().any(|a| a.data_type.is_some());
    let text = if has_types {
        names + COLUMN_GAP + types
    } else {
        names
    };
    // In a box too narrow for them all, the types keep their room up to halfway across, and
    // the names are cut short.
    let furthest = (width - padding - types).max(width / 2.0);
    let type_x = (padding + names + COLUMN_GAP)
        .max((width / 2.0).min(width - padding - types))
        .min(furthest)
        .round();
    Columns {
        has_types,
        min_width: text.ceil() + padding * 2.0,
        type_x,
    }
}

/// The text of an entity showing its attributes, and its size.
pub struct EntityText<'a> {
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub name_size: f64,
    pub description_size: f64,
    pub attributes: &'a [EntityAttribute],
}

/// The size an entity needs to show its name and description, a line under them, and its
/// attributes, at least `base` and on the grid: as wide as its widest name and type, to
/// [`MAX_AUTO_WIDTH`], and as tall as all of it, its text wrapped in the wider of that width
/// and its stored `width`.
pub fn size_for(
    text: &EntityText<'_>,
    base: Size,
    width: Option<f64>,
    measure: &dyn MeasureText,
) -> Size {
    let size = font_size(text.name_size);
    let needed = columns(text.attributes, base.width, size, PADDING_X, measure).min_width;
    // With 4px for the border on both sides.
    let grown = MAX_AUTO_WIDTH.min(on_grid(base.width.max(needed + 4.0)));
    let header = box_text_height(
        text.label,
        text.description.map(str::trim),
        width.unwrap_or(base.width).max(grown),
        measure,
        Some(text.name_size),
        Some(text.description_size),
    );
    // 12px of padding around the header, the 1px line, 13px around the rows, and 4px of
    // border.
    let rows = text.attributes.len() as f64 * row_height(size);
    let height = on_grid(base.height.max(header + 12.0 + 1.0 + 13.0 + rows + 4.0));
    Size::new(grown, height)
}

/// `text` cut to fit `width` at `size` and `weight`, ending with "…" when it's cut.
fn fitted(text: &str, width: f64, size: f64, weight: Weight, measure: &dyn MeasureText) -> String {
    if measure.width(text, size, weight) <= width {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let cut = format!("{}…", chars.iter().collect::<String>().trim_end());
        if measure.width(&cut, size, weight) <= width {
            return cut;
        }
    }
    "…".into()
}

/// The text of a box showing `attributes`: its name and description centred along the top, a
/// line in a lighter shade of `border` under them, then a row for each attribute, its name on
/// the left and its type in a column, the name bold when it's required and the whole row lighter
/// when it isn't, each cut short with "…" when it doesn't fit.
pub fn draw_rows(
    element: &LookElement,
    attributes: &[EntityAttribute],
    border: &str,
    measure: &dyn MeasureText,
) -> (Node, Vec<Node>) {
    let Rect { x, y, width, .. } = element.rect;
    let look = &element.look;
    let center_x = x + width / 2.0;
    let inner = width - PADDING_X * 2.0;
    let name_style = look.name_size.map_or(NAME, name_style);
    let name = wrap_text(&element.label, inner, name_style, measure);
    let description_style = description_style(look.description_size);
    let description = match element.description.as_deref().map(str::trim) {
        Some(d) if !d.is_empty() => wrap_text(d, inner, description_style, measure),
        _ => Vec::new(),
    };
    let gap = if description.is_empty() {
        0.0
    } else {
        DESCRIPTION_GAP
    };
    let content = name.len() as f64 * name_style.line_height
        + gap
        + description.len() as f64 * description_style.line_height;
    let top = y + 6.0;
    let divider_y = round2(top + content + 6.0);
    let divider = Node::group(
        None,
        Paint {
            opacity: Some(0.55),
            ..Paint::default()
        },
        vec![Node::line(
            Point::new(x, divider_y),
            Point::new(x + width, divider_y),
            Paint::stroke(border, 1.0),
        )],
    );
    let mut text = text_lines(&name, center_x, top, name_style, Anchor::Middle);
    text.extend(text_lines(
        &description,
        center_x,
        top + name.len() as f64 * name_style.line_height + gap,
        description_style,
        Anchor::Middle,
    ));
    let size = font_size(name_style.size);
    let row = row_height(size);
    let left = x + PADDING_X;
    let Columns {
        has_types, type_x, ..
    } = columns(attributes, width, size, PADDING_X, measure);
    let name_room = if has_types {
        type_x - PADDING_X - CUT_GAP
    } else {
        inner
    };
    for (i, attribute) in attributes.iter().enumerate() {
        let baseline = round2(divider_y + 6.0 + i as f64 * row + (row + size * 0.72) / 2.0);
        let cell = |at: f64, room: f64, weight, text: &str| {
            Node::text(
                Point::new(round2(at), baseline),
                Anchor::Start,
                size,
                weight,
                fitted(text, room, size, weight, measure),
            )
        };
        let name = attribute.shown_name();
        let mut nodes = vec![cell(left, name_room, attribute.name_weight(), &name)];
        if let Some(data_type) = &attribute.data_type {
            let room = width - PADDING_X - type_x;
            nodes.push(cell(x + type_x, room, Weight::Regular, data_type));
        }
        if attribute.required {
            text.extend(nodes);
        } else {
            text.push(Node::group(
                None,
                Paint {
                    opacity: Some(0.78),
                    ..Paint::default()
                },
                nodes,
            ));
        }
    }
    (divider, text)
}

/// A box showing `attributes` as draw.io's HTML: its name and description centred over a line,
/// then a row for each, its name bold when it's required and lighter when it isn't, and any types
/// in a column.
pub fn drawio_html(element: &LookElement, attributes: &[EntityAttribute], border: &str) -> String {
    let look = &element.look;
    let name = format!("<b>{}</b>", escape_xml(&element.label));
    let description = element
        .description
        .as_deref()
        .map(str::trim)
        .unwrap_or_default();
    let header = if description.is_empty() {
        name
    } else {
        let lines: Vec<String> = description.lines().map(escape_xml).collect();
        format!(
            r#"{name}<br><span style="font-size: {}px; font-weight: normal">{}</span>"#,
            fmt_num(
                look.description_size
                    .unwrap_or(crate::look::DESCRIPTION.size)
            ),
            lines.join("<br>")
        )
    };
    let size = font_size(look.name_size.unwrap_or(NAME.size));
    let rows = drawio_rows(attributes, element.rect.width, size);
    format!(
        r#"<div style="text-align: center; padding: 4px 8px 5px; border-bottom: 1px solid {}">{header}</div><div style="text-align: left; padding: 5px 8px; font-size: {}px; line-height: 1.45">{rows}</div>"#,
        escape_xml(border),
        fmt_num(size)
    )
}

/// The rows of `attributes` in a box `width` wide as draw.io's HTML: a table when any has a type.
fn drawio_rows(attributes: &[EntityAttribute], width: f64, size: f64) -> String {
    let Columns {
        has_types, type_x, ..
    } = columns(attributes, width, size, DRAWIO_PADDING, &EstimateText);
    let name = |a: &EntityAttribute| {
        let name = escape_xml(&a.shown_name());
        if a.is_required() {
            format!("<b>{name}</b>")
        } else {
            name
        }
    };
    let faint = |a: &EntityAttribute| {
        if a.is_required() {
            ""
        } else {
            r#" style="opacity: 0.78""#
        }
    };
    if !has_types {
        return attributes
            .iter()
            .map(|a| format!("<div{}>{}</div>", faint(a), name(a)))
            .collect();
    }
    let name_width = fmt_num((type_x - DRAWIO_PADDING).max(0.0));
    let rows: String = attributes
        .iter()
        .map(|a| {
            format!(
                r#"<tr{}><td style="width: {name_width}px; padding: 0 6px 0 0; text-align: left; white-space: nowrap">{}</td><td style="padding: 0; text-align: left; white-space: nowrap">{}</td></tr>"#,
                faint(a),
                name(a),
                escape_xml(a.data_type.as_deref().unwrap_or_default())
            )
        })
        .collect();
    format!(
        r#"<table style="width: 100%; border-collapse: collapse; font-size: {}px; line-height: 1.45">{rows}</table>"#,
        fmt_num(size)
    )
}

#[cfg(test)]
mod tests;
