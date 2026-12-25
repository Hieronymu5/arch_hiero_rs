//! A conceptual entity's attributes: in order, each with a name, a type of any text, and
//! whether it's required. While the diagram shows them, an entity draws them as rows under its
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
use crate::text::{MeasureText, TextStyle, Weight, wrap_text};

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

/// One of an entity's attributes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityAttribute {
    pub name: String,
    /// Its type, in any words, such as `string`, `uuid`, or `DiagramTag[]`. Unset means none.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub data_type: Option<String>,
    /// Left out when it's optional.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
}

impl EntityAttribute {
    /// What follows its name: `?` when it's optional, then `: type` when it has one.
    pub fn suffix(&self) -> String {
        let optional = if self.required { "" } else { "?" };
        match self.data_type.as_deref() {
            Some(t) => format!("{optional}: {t}"),
            None => optional.to_owned(),
        }
    }

    /// The row as it's drawn: `name: type` when required, `name?: type` when not.
    pub fn line(&self) -> String {
        format!("{}{}", self.name, self.suffix())
    }
}

/// `attributes` as they're kept: names and types trimmed, an empty type left out, and any
/// without a name dropped.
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
                required: a.required,
            })
        })
        .collect()
}

/// Why `attributes` can't be kept, as the Properties panel says, or nothing: a row with a type
/// or ticked Required needs a name, and names and types have their limits. Blank rows are
/// left out.
pub fn problem(attributes: &[EntityAttribute]) -> Option<String> {
    for a in attributes {
        let name = a.name.trim();
        let data_type = a.data_type.as_deref().map_or("", str::trim);
        if name.is_empty() && (!data_type.is_empty() || a.required) {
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

/// Checks a file's entity's `attributes`: a list, left out when empty, of objects with a name,
/// any type, and `required` only when true.
pub fn check_attributes(at: &Fields<'_>) -> Result<(), String> {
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
        one.no_unknown(&["name", "type", "required"], "an attribute")?;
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
        if let Some(required) = one.optional("required")?
            && *required != Value::Bool(true)
        {
            return one.fail(must_be("required", "true"));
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

/// The text of an entity showing its attributes, and its size.
pub struct EntityText<'a> {
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub name_size: f64,
    pub description_size: f64,
    pub attributes: &'a [EntityAttribute],
}

/// The size an entity needs to show its name and description, a line under them, and its
/// attributes, at least `base` and on the grid: as wide as its widest row, to
/// [`MAX_AUTO_WIDTH`], and as tall as all of it, its text wrapped in the wider of that width
/// and its stored `width`.
pub fn size_for(
    text: &EntityText<'_>,
    base: Size,
    width: Option<f64>,
    measure: &dyn MeasureText,
) -> Size {
    let size = font_size(text.name_size);
    let widest = text
        .attributes
        .iter()
        .map(|a| measure.width(&a.line(), size, Weight::SemiBold))
        .fold(0.0, f64::max);
    let grown = MAX_AUTO_WIDTH.min(on_grid(base.width.max(widest.ceil() + 24.0)));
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
/// line in a lighter shade of `border` under them, then a row for each attribute, its name
/// bold when it's required and the whole row lighter when it isn't, each cut short with "…"
/// when it's wider than the box.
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
    for (i, attribute) in attributes.iter().enumerate() {
        let baseline = round2(divider_y + 6.0 + i as f64 * row + (row + size * 0.72) / 2.0);
        let weight = if attribute.required {
            Weight::SemiBold
        } else {
            Weight::Regular
        };
        let name = fitted(&attribute.name, inner, size, weight, measure);
        let name_width = measure.width(&name, size, weight);
        let mut nodes = vec![Node::text(
            Point::new(left, baseline),
            Anchor::Start,
            size,
            weight,
            name.clone(),
        )];
        if name == attribute.name {
            let suffix = fitted(
                &attribute.suffix(),
                inner - name_width,
                size,
                Weight::Regular,
                measure,
            );
            if !attribute.suffix().is_empty() {
                nodes.push(Node::text(
                    Point::new(round2(left + name_width), baseline),
                    Anchor::Start,
                    size,
                    Weight::Regular,
                    suffix,
                ));
            }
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
/// then a row for each, its name bold when it's required and lighter when it isn't.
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
    let rows: String = attributes
        .iter()
        .map(|a| {
            let suffix = escape_xml(&a.suffix());
            if a.required {
                format!("<div><b>{}</b>{suffix}</div>", escape_xml(&a.name))
            } else {
                format!(
                    r#"<div style="opacity: 0.78">{}{suffix}</div>"#,
                    escape_xml(&a.name)
                )
            }
        })
        .collect();
    format!(
        r#"<div style="text-align: center; padding: 4px 8px 5px; border-bottom: 1px solid {}">{header}</div><div style="text-align: left; padding: 5px 8px; font-size: {}px; line-height: 1.45">{rows}</div>"#,
        escape_xml(border),
        fmt_num(font_size(look.name_size.unwrap_or(NAME.size)))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_check::Fields;
    use crate::text::EstimateText as FixedWidth;
    use serde_json::json;

    fn attribute(name: &str, data_type: Option<&str>, required: bool) -> EntityAttribute {
        EntityAttribute {
            name: name.into(),
            data_type: data_type.map(Into::into),
            required,
        }
    }

    fn check(element: &Value) -> Result<(), String> {
        check_attributes(&Fields::new("“Order”", element.as_object().unwrap()))
    }

    #[test]
    fn a_row_reads_as_code_with_a_question_mark_when_optional() {
        assert_eq!(attribute("id", Some("uuid"), true).line(), "id: uuid");
        assert_eq!(
            attribute("note", Some("string"), false).line(),
            "note?: string"
        );
        assert_eq!(attribute("tags", None, false).line(), "tags?");
        assert_eq!(attribute("total", None, true).line(), "total");
    }

    #[test]
    fn its_json_names_the_type_and_leaves_out_optional() {
        assert_eq!(
            serde_json::to_value(attribute("id", Some("uuid"), true)).unwrap(),
            json!({"name": "id", "type": "uuid", "required": true})
        );
        assert_eq!(
            serde_json::to_value(attribute("note", None, false)).unwrap(),
            json!({"name": "note"})
        );
    }

    #[test]
    fn tidying_trims_and_drops_nameless_rows() {
        let kept = tidy(vec![
            attribute("  id ", Some(" uuid "), true),
            attribute("   ", Some("string"), false),
            attribute("note", Some("  "), false),
        ]);
        assert_eq!(
            kept,
            vec![
                attribute("id", Some("uuid"), true),
                attribute("note", None, false)
            ]
        );
    }

    #[test]
    fn a_row_with_a_type_or_required_needs_a_name() {
        assert_eq!(
            problem(&[attribute(" ", Some("uuid"), false)]).as_deref(),
            Some("Enter a name for every attribute.")
        );
        assert_eq!(
            problem(&[attribute("", None, true)]).as_deref(),
            Some("Enter a name for every attribute.")
        );
        assert_eq!(problem(&[attribute("", None, false)]), None);
        assert_eq!(
            problem(&[attribute(&"n".repeat(81), None, false)]),
            Some(name_too_long())
        );
        assert_eq!(
            problem(&[attribute("id", Some(&"t".repeat(81)), false)]),
            Some(type_too_long())
        );
    }

    #[test]
    fn a_file_checks_each_attribute_as_the_prototype_does() {
        assert_eq!(
            check(&json!({"attributes": [{"name": "id", "type": "uuid", "required": true}]})),
            Ok(())
        );
        assert_eq!(
            check(&json!({"attributes": []})).unwrap_err(),
            "“Order”: “attributes” must be left out when it’s empty or the default."
        );
        assert_eq!(
            check(&json!({"attributes": "id"})).unwrap_err(),
            "“Order”: “attributes” must be a list."
        );
        assert_eq!(
            check(&json!({"attributes": [{"name": " "}]})).unwrap_err(),
            "“Order” attribute 1: Enter the attribute’s name."
        );
        assert_eq!(
            check(&json!({"attributes": [{"name": "id", "required": false}]})).unwrap_err(),
            "“Order” attribute 1: “required” must be left out when it’s empty or the default."
        );
        assert_eq!(
            check(&json!({"attributes": [{"name": "id", "nullable": true}]})).unwrap_err(),
            "“Order” attribute 1: “nullable” isn’t a field an attribute has."
        );
    }

    #[test]
    fn an_entity_grows_to_fit_its_rows_on_the_grid() {
        let rows = [
            attribute("id", Some("uuid"), true),
            attribute("customer", Some("Customer"), true),
            attribute("note", Some("string"), false),
        ];
        let text = EntityText {
            label: "Order",
            description: None,
            name_size: 16.0,
            description_size: 13.0,
            attributes: &rows,
        };
        let size = size_for(&text, Size::new(160.0, 80.0), None, &FixedWidth);
        // Rows of 12 on lines of 17: a 24px name, padding, and three rows.
        assert_eq!(font_size(16.0), 12.0);
        assert_eq!(row_height(12.0), 17.0);
        assert_eq!(size, Size::new(160.0, 120.0));
        assert_eq!(size.width % 20.0, 0.0);
    }

    #[test]
    fn a_long_row_widens_it_only_so_far() {
        let rows = [attribute(&"x".repeat(70), Some(&"y".repeat(70)), true)];
        let text = EntityText {
            label: "Order",
            description: None,
            name_size: 16.0,
            description_size: 13.0,
            attributes: &rows,
        };
        assert_eq!(
            size_for(&text, Size::new(160.0, 80.0), None, &FixedWidth).width,
            MAX_AUTO_WIDTH
        );
    }
}
