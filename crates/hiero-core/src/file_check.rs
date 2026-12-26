//! The rules a diagram file must follow to be imported, and the message for the first one it
//! breaks. The prototype applies the same rules with the same messages, so both apps accept
//! the same files. The rules are written down in the prototype's `import-file-sync.md`; the
//! numbers in the comments below are its checks.
//!
//! Every optional value has one form: it's left out rather than written empty, `false`, or
//! as its default, so the same diagram never has two files (or two content hashes). An
//! element's description is the exception: it may be empty.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Map, Value};

use crate::color::is_hex_color;
use crate::count::InstanceCount;
use crate::engine::DiagramType;
use crate::model::{ColorScheme, DiagramTypeId, KindInfo, LineWeight};

type Object = Map<String, Value>;

/// The longest diagram name, element name, and diagram description.
const NAME_MAX: usize = 100;
const DIAGRAM_DESCRIPTION_MAX: usize = 1000;
/// The longest web address.
pub const URL_MAX: usize = 2000;

/// What a field's value must be.
#[derive(Debug, Clone, Copy)]
pub enum FieldRule {
    /// `true`: `false` is the default.
    True,
    /// One of `values`. The default, if the field has one, isn't among them: it's left out.
    OneOf {
        values: &'static [&'static str],
        default: Option<&'static str>,
    },
    /// A whole number from 2 to `max`: one is the default.
    Count { max: u32 },
    /// A count as `Count` is, or text for a minimum such as "50+" or a range such as "50-100",
    /// of whole numbers from 1 to `max`.
    CountOrRange { max: u32 },
    /// A finite number.
    Number,
    /// A name's font size: a whole number of pixels from `FONT_SIZE_MIN` to `FONT_SIZE_MAX`,
    /// left out at the kind's `default`.
    FontSize { default: u32 },
    /// A whole percentage, from 0 to 100, such as how far along its arrow a label has been
    /// moved. The default, if there is one, is left out.
    Percent { default: Option<u8> },
    /// Non-blank text of at most `max` characters, called `name` in messages.
    Text { name: &'static str, max: usize },
    /// Text that must be there and not blank, or else `blank` is the message.
    RequiredText {
        name: &'static str,
        max: usize,
        blank: &'static str,
    },
    /// A list of non-blank text: at most `max_items` of them, and at most `max` characters
    /// joined by ", ".
    List {
        name: &'static str,
        max: usize,
        max_items: Option<usize>,
    },
    /// A list of ids, each one `position` places (as a `noun`), listed once, and in the order of
    /// their positions, so each set of ids has one spelling.
    Ids {
        position: fn(&str) -> Option<usize>,
        noun: &'static str,
    },
    /// A list of points, each with a number `x` and `y` and nothing else, such as an arrow's
    /// corners.
    Points,
    /// Where an arrow's end was moved to on its element's border: a `side`, top, right,
    /// bottom, or left, and an `offset` along it from 0 to 1, and nothing else.
    Anchor,
}

/// A field of an element or arrow beyond the common ones.
#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub key: &'static str,
    pub rule: FieldRule,
}

/// An arrow's line style: elbowed or curved, straight being the default, left out.
pub const ROUTING_FIELD: Field = Field {
    key: "routing",
    rule: FieldRule::OneOf {
        values: &["elbow", "curved"],
        default: Some("straight"),
    },
};

/// How far along its arrow a C4 relationship's caption, or a physical arrow's protocol and
/// port, has been moved: the middle, 50, is left out.
pub const LABEL_POSITION_FIELD: Field = Field {
    key: "labelPosition",
    rule: FieldRule::Percent { default: Some(50) },
};

/// The corners an arrow's line passes through, set by hand.
pub const VERTICES_FIELD: Field = Field {
    key: "vertices",
    rule: FieldRule::Points,
};

/// Where an arrow's start was moved to on its element's border.
pub const SOURCE_ANCHOR_FIELD: Field = Field {
    key: "sourceAnchor",
    rule: FieldRule::Anchor,
};

/// Where an arrow's end was moved to on its element's border.
pub const TARGET_ANCHOR_FIELD: Field = Field {
    key: "targetAnchor",
    rule: FieldRule::Anchor,
};

/// The four routing fields shared by every diagram type with `HAS_ARROW_ROUTING = true`.
pub const ARROW_ROUTING_FIELDS: &[Field] = &[
    ROUTING_FIELD,
    VERTICES_FIELD,
    SOURCE_ANCHOR_FIELD,
    TARGET_ANCHOR_FIELD,
];

/// How long an element's description can be.
#[derive(Debug, Clone, Copy)]
pub struct DescriptionRule {
    pub max: usize,
    /// The most lines, if limited.
    pub max_lines: Option<usize>,
}

/// The key a type's colours are kept under in a file: physical diagrams use their own.
pub fn colors_key(diagram_type: DiagramTypeId) -> &'static str {
    match diagram_type {
        DiagramTypeId::Physical => "physicalColors",
        _ => "colors",
    }
}

// Messages

fn missing(key: &str) -> String {
    format!("“{key}” is missing.")
}

pub fn must_be(key: &str, what: &str) -> String {
    format!("“{key}” must be {what}.")
}

fn blank(key: &str) -> String {
    format!("“{key}” must not be blank.")
}

pub fn one_of(key: &str, values: &[&str]) -> String {
    format!("“{key}” must be one of: {}.", values.join(", "))
}

pub fn left_out(key: &str) -> String {
    format!("“{key}” must be left out when it’s empty or the default.")
}

fn too_long(name: &str, max: usize) -> String {
    format!("{name} must be {max} characters or fewer.")
}

/// "A" or "An" before a kind's label, by its first letter.
fn article(label: &str) -> &'static str {
    if label.starts_with(['A', 'E', 'I', 'O']) {
        "An"
    } else {
        "A"
    }
}

/// A kind's label with its article, such as "an Actor" or "a User".
fn a(label: &str) -> String {
    format!("{} {label}", article(label).to_lowercase())
}

/// A kind's label with its article, capitalised, such as "An Actor".
fn capital_a(label: &str) -> String {
    format!("{} {label}", article(label))
}

pub fn chars(text: &str) -> usize {
    text.chars().count()
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// Whether a value is one that's left out rather than written: nothing, `false`, blank text,
/// or an empty list or object.
pub fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::String(s) => is_blank(s),
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

/// The alphabetically first key of `object` that `allowed` doesn't accept.
pub fn first_unknown(object: &Object, allowed: impl Fn(&str) -> bool) -> Option<&str> {
    object
        .keys()
        .map(String::as_str)
        .filter(|k| !allowed(k))
        .min()
}

/// A required, non-blank text field.
fn required_text<'a>(object: &'a Object, key: &str) -> Result<&'a str, String> {
    match object.get(key) {
        None => Err(missing(key)),
        Some(Value::String(s)) if is_blank(s) => Err(blank(key)),
        Some(Value::String(s)) => Ok(s),
        Some(_) => Err(must_be(key, "text")),
    }
}

/// A name: required, not blank, and at most 100 characters.
fn name(object: &Object, key: &str) -> Result<(), String> {
    match object.get(key) {
        None => Err(missing(key)),
        Some(Value::String(s)) if is_blank(s) => Err("Enter a name.".into()),
        Some(Value::String(s)) if chars(s) > NAME_MAX => Err(too_long("Name", NAME_MAX)),
        Some(Value::String(_)) => Ok(()),
        Some(_) => Err(must_be(key, "text")),
    }
}

fn required_number(object: &Object, key: &str) -> Result<f64, String> {
    match object.get(key) {
        None => Err(missing(key)),
        Some(value) => value.as_f64().ok_or_else(|| must_be(key, "a number")),
    }
}

fn required_list<'a>(object: &'a Object, key: &str) -> Result<&'a [Value], String> {
    match object.get(key) {
        None => Err(missing(key)),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(must_be(key, "a list")),
    }
}

/// An optional size: a number greater than 0.
fn size(object: &Object, key: &str) -> Result<(), String> {
    match object.get(key) {
        None => Ok(()),
        Some(value) if is_empty(value) => Err(left_out(key)),
        Some(value) => match value.as_f64() {
            None => Err(must_be(key, "a number")),
            Some(n) if n <= 0.0 => Err(must_be(key, "greater than 0")),
            Some(_) => Ok(()),
        },
    }
}

/// An optional description: text, which may be empty, within `max` characters and `max_lines`
/// lines.
fn description(object: &Object, max: usize, max_lines: Option<usize>) -> Result<(), String> {
    let Some(value) = object.get("description") else {
        return Ok(());
    };
    let text = value
        .as_str()
        .ok_or_else(|| must_be("description", "text"))?;
    if chars(text) > max {
        return Err(too_long("Description", max));
    }
    if let Some(lines) = max_lines
        && text.split('\n').count() > lines
    {
        return Err(format!("Use {lines} lines or fewer."));
    }
    Ok(())
}

/// A list of non-blank text.
fn text_list<'a>(key: &str, value: &'a Value) -> Result<Vec<&'a str>, String> {
    let items = value.as_array().ok_or_else(|| must_be(key, "a list"))?;
    items
        .iter()
        .map(|item| {
            item.as_str()
                .filter(|s| !is_blank(s))
                .ok_or_else(|| format!("“{key}” must be a list of text."))
        })
        .collect()
}

/// Checks one field of an element or arrow, if it's there or required.
fn field(object: &Object, field: &Field) -> Result<(), String> {
    let key = field.key;
    let Some(value) = object.get(key) else {
        return match field.rule {
            FieldRule::RequiredText { blank, .. } => Err(blank.into()),
            _ => Ok(()),
        };
    };
    if let FieldRule::RequiredText { name, max, blank } = field.rule {
        return match value {
            Value::String(s) if is_blank(s) => Err(blank.into()),
            Value::String(s) if chars(s) > max => Err(too_long(name, max)),
            Value::String(_) => Ok(()),
            Value::Null => Err(blank.into()),
            _ => Err(must_be(key, "text")),
        };
    }
    if is_empty(value) {
        return Err(left_out(key));
    }
    match field.rule {
        FieldRule::True => {
            if value != &Value::Bool(true) {
                return Err(must_be(key, "true"));
            }
        }
        FieldRule::OneOf { values, default } => {
            if default.is_some() && value.as_str() == default {
                return Err(left_out(key));
            }
            if !value.as_str().is_some_and(|s| values.contains(&s)) {
                return Err(one_of(key, values));
            }
        }
        FieldRule::CountOrRange { max } if value.is_string() => {
            let text = value.as_str().unwrap_or_default();
            let count = InstanceCount::parse(text, max)?;
            if matches!(count, InstanceCount::Exactly(_)) {
                return Err(must_be(key, "a number"));
            }
            if count.to_string() != text {
                return Err(format!("“{key}” must be written as {count}."));
            }
        }
        FieldRule::Count { max } | FieldRule::CountOrRange { max } => {
            let n = value.as_f64().ok_or_else(|| must_be(key, "a number"))?;
            if (n - 1.0).abs() < f64::EPSILON {
                return Err(left_out(key));
            }
            if n.fract() != 0.0 || n < 1.0 || n > f64::from(max) {
                return Err(format!("Enter a whole number from 1 to {max}."));
            }
        }
        FieldRule::Number => {
            if !value.is_number() {
                return Err(must_be(key, "a number"));
            }
        }
        FieldRule::FontSize { default } => {
            use crate::name_size::{FONT_SIZE_MAX, FONT_SIZE_MIN};
            let range = f64::from(FONT_SIZE_MIN)..=f64::from(FONT_SIZE_MAX);
            let whole = value
                .as_f64()
                .filter(|n| n.fract() == 0.0 && range.contains(n));
            let Some(n) = whole else {
                return Err(format!(
                    "Font size must be a whole number from {FONT_SIZE_MIN} to {FONT_SIZE_MAX}."
                ));
            };
            if (n - f64::from(default)).abs() < f64::EPSILON {
                return Err(left_out(key));
            }
        }
        FieldRule::Percent { default } => {
            let whole = value
                .as_f64()
                .filter(|n| n.fract() == 0.0 && (0.0..=100.0).contains(n));
            let Some(n) = whole else {
                return Err(format!("“{key}” must be a whole number from 0 to 100."));
            };
            if default.is_some_and(|d| (n - f64::from(d)).abs() < f64::EPSILON) {
                return Err(left_out(key));
            }
        }
        FieldRule::Text { name, max } => {
            let text = value.as_str().ok_or_else(|| must_be(key, "text"))?;
            if chars(text) > max {
                return Err(too_long(name, max));
            }
        }
        FieldRule::RequiredText { .. } => unreachable!("checked above"),
        FieldRule::List {
            name,
            max,
            max_items,
        } => {
            let items = text_list(key, value)?;
            if let Some(most) = max_items
                && items.len() > most
            {
                return Err(format!("Enter up to {most}, separated by commas."));
            }
            if chars(&items.join(", ")) > max {
                return Err(too_long(name, max));
            }
        }
        FieldRule::Ids { position, noun } => {
            let mut seen = BTreeSet::new();
            let mut previous: Option<(&str, usize)> = None;
            for id in text_list(key, value)? {
                let Some(at) = position(id) else {
                    return Err(format!("“{id}” isn’t a known {noun}."));
                };
                if !seen.insert(id) {
                    return Err(format!("“{id}” is listed twice."));
                }
                if let Some((before, before_at)) = previous
                    && at < before_at
                {
                    return Err(format!("“{id}” must come before “{before}”."));
                }
                previous = Some((id, at));
            }
        }
        FieldRule::Points => {
            let points = value
                .as_array()
                .ok_or_else(|| must_be(key, "a list of points with x and y"))?;
            for (i, point) in points.iter().enumerate() {
                let point = point
                    .as_object()
                    .ok_or_else(|| format!("“{key}”[{i}] must be an object with x and y."))?;
                if let Some(unknown) = point.keys().find(|k| !matches!(k.as_str(), "x" | "y")) {
                    return Err(format!(
                        "“{key}”[{i}] has a field “{unknown}” that isn’t known."
                    ));
                }
                for axis in ["x", "y"] {
                    if !point.get(axis).is_some_and(Value::is_number) {
                        return Err(format!("“{key}”[{i}].{axis} must be a number."));
                    }
                }
            }
        }
        FieldRule::Anchor => {
            let anchor = value
                .as_object()
                .ok_or_else(|| must_be(key, "an object with side and offset"))?;
            if let Some(unknown) = first_unknown(anchor, |k| matches!(k, "side" | "offset")) {
                return Err(format!("“{key}” has a field “{unknown}” that isn’t known."));
            }
            let side = anchor.get("side").and_then(Value::as_str);
            if !side.is_some_and(|s| matches!(s, "top" | "right" | "bottom" | "left")) {
                return Err(format!(
                    "“{key}”: “side” must be top, right, bottom, or left."
                ));
            }
            let offset = anchor.get("offset").and_then(Value::as_f64);
            if !offset.is_some_and(|o| (0.0..=1.0).contains(&o)) {
                return Err(format!("“{key}”: “offset” must be a number from 0 to 1."));
            }
        }
    }
    Ok(())
}

/// Checks a parsed diagram file up to its diagram's type (checks 4 to 9), returning the
/// diagram object and its type.
pub fn check_file(file: &Value) -> Result<(&Object, DiagramTypeId), String> {
    const NOT_OURS: &str = "The file isn’t an ArchHiero diagram.";
    let file = file
        .as_object()
        .filter(|f| {
            f.get("format").and_then(Value::as_str) == Some(crate::file::DIAGRAM_FILE_FORMAT)
        })
        .ok_or(NOT_OURS)?;
    let version = file
        .get("version")
        .and_then(Value::as_f64)
        .filter(|v| v.fract() == 0.0 && *v >= 1.0)
        .ok_or(NOT_OURS)?;
    if version > crate::file::DIAGRAM_FILE_VERSION as f64 {
        return Err(
            "The diagram was saved by a newer version of ArchHiero. Update it and try again."
                .into(),
        );
    }
    if let Some(key) = first_unknown(file, |k| {
        matches!(k, "format" | "version" | "parentId" | "diagram")
    }) {
        return Err(format!("The file has a field “{key}” that isn’t known."));
    }
    // A sub diagram's file names the diagram it's a sub diagram of.
    if file.contains_key("parentId") {
        required_text(file, "parentId")?;
    }
    let diagram = file
        .get("diagram")
        .and_then(Value::as_object)
        .ok_or(NOT_OURS)?;
    let at = |message: String| format!("The diagram: {message}");
    required_text(diagram, "id").map_err(at)?;
    name(diagram, "name").map_err(at)?;
    let types: Vec<&str> = DiagramTypeId::ALL.iter().map(|t| t.as_str()).collect();
    let diagram_type = match diagram.get("type") {
        None => return Err(at(missing("type"))),
        Some(value) => value
            .as_str()
            .and_then(DiagramTypeId::parse)
            .ok_or_else(|| at(one_of("type", &types)))?,
    };
    Ok((diagram, diagram_type))
}

/// A kind as written in files, such as "load-balancer".
fn kind_name<K: Serialize>(kind: &K) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Where a message points for an element: its name, or else its id.
fn element_prefix(object: Option<&Object>) -> String {
    let text = |key: &str| {
        object
            .and_then(|o| o.get(key))
            .and_then(Value::as_str)
            .filter(|s| !is_blank(s))
    };
    match (text("label"), text("id")) {
        (Some(label), _) => format!("“{label}”"),
        (None, Some(id)) => format!("The element {id}"),
        (None, None) => "An element".into(),
    }
}

/// An element that passed its own checks.
struct Checked<'a, K: 'static> {
    object: &'a Object,
    id: &'a str,
    label: &'a str,
    info: &'static KindInfo<K>,
    prefix: String,
}

/// Checks a diagram of type `T` from its description on (checks 10 to 32), once
/// `check_file` has accepted the rest.
pub fn check_diagram<T: DiagramType>(diagram: &Object) -> Result<(), String> {
    let at = |message: String| format!("The diagram: {message}");

    // 10. The description.
    if let Some(value) = diagram.get("description") {
        if is_empty(value) {
            return Err(at(left_out("description")));
        }
        let text = value
            .as_str()
            .ok_or_else(|| at(must_be("description", "text")))?;
        if chars(text) > DIAGRAM_DESCRIPTION_MAX {
            return Err(at(too_long("Description", DIAGRAM_DESCRIPTION_MAX)));
        }
    }

    // 11. The colours, for types that have them.
    let colors_key = colors_key(T::ID);
    let has_colors = !T::Colors::FIELDS.is_empty();
    if has_colors && let Some(value) = diagram.get(colors_key) {
        check_colors::<T>(colors_key, value).map_err(at)?;
    }

    // 11, continued. How thick elements’ lines are.
    if let Some(value) = diagram.get("lineWeight")
        && value.as_str().and_then(LineWeight::parse).is_none()
    {
        return Err(at(must_be("lineWeight", "“thin”, “medium”, or “thick”")));
    }

    // 11, continued. The kind of diagram within its type, such as a C4 diagram's level: one of
    // the type's, left out at its first.
    if let Some(value) = diagram.get("subtype") {
        let subtypes = T::ID.subtypes();
        let Some((first, rest)) = subtypes.split_first() else {
            return Err(at("“subtype” isn’t a field a diagram has.".into()));
        };
        let ids: Vec<&str> = rest.iter().map(|s| s.id).collect();
        match value.as_str() {
            Some(id) if id == first.id => return Err(at(left_out("subtype"))),
            Some(id) if ids.contains(&id) => {}
            _ => return Err(at(one_of("subtype", &ids))),
        }
    }

    // 11, continued. The tags and scenes, left out when there are none.
    let tag_ids = check_tags(diagram).map_err(at)?;
    check_scenes(diagram, &tag_ids).map_err(at)?;

    // 12. The dates.
    for key in ["createdAt", "updatedAt"] {
        let text = match diagram.get(key) {
            None => return Err(at(missing(key))),
            Some(value) => value.as_str().ok_or_else(|| at(must_be(key, "text")))?,
        };
        if text.parse::<jiff::Timestamp>().is_err() {
            return Err(at(must_be(key, "a date and time")));
        }
    }

    // 13 and 14. The lists of elements and arrows.
    let elements = required_list(diagram, "elements").map_err(at)?;
    let connections = if T::ID.has_arrows() {
        required_list(diagram, "connections").map_err(at)?
    } else {
        if diagram.contains_key("connections") {
            return Err(at("“connections” isn’t a field a diagram has.".into()));
        }
        &[]
    };

    // 15. Anything else.
    let allowed = |k: &str| {
        matches!(
            k,
            "id" | "name"
                | "type"
                | "description"
                | "createdAt"
                | "updatedAt"
                | "elements"
                | "connections"
                | "lineWeight"
                // A canvas size, from before the canvas grew with what's on it: ignored.
                | "canvasWidth"
                | "canvasHeight"
                | "subtype"
                | "tags"
                | "scenes"
        ) || (has_colors && k == colors_key)
            || T::ID.diagram_fields().contains(&k)
    };
    if let Some(key) = first_unknown(diagram, allowed) {
        return Err(at(format!("“{key}” isn’t a field a diagram has.")));
    }
    // The type's own fields, such as a C4 diagram's Structurizr view, then every declared
    // boolean flag field for this type.
    T::check_file_diagram(diagram, elements)?;
    check_diagram_flags(diagram, T::ID)?;
    let subtype = diagram.get("subtype").and_then(Value::as_str);
    check_content_of::<T>(elements, connections, subtype)?;
    check_element_tags(elements, &tag_ids)?;
    if T::ID.tags_hold_arrows() {
        check_arrow_tags::<T>(elements, connections, &tag_ids)?;
    }
    Ok(())
}

/// Checks every boolean flag field declared on `diagram_type`: `true`, or left out when false.
pub fn check_diagram_flags(diagram: &Object, diagram_type: DiagramTypeId) -> Result<(), String> {
    for spec in diagram_type.diagram_field_specs() {
        if spec.kind == crate::model::DiagramFieldKind::BoolFlag {
            match diagram.get(spec.key) {
                None | Some(Value::Bool(true)) => {}
                Some(_) => {
                    return Err(format!(
                        "The diagram: “{}” must be true, or left out when it's false.",
                        spec.key
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Checks a file's C4 model, from its description on: a C4 model's elements are in its
/// model, so it has none of its own, nor arrows, and its workspace, when it has one, is checked
/// by `check_workspace`.
pub fn check_workspace_diagram(
    diagram: &Object,
    check_workspace: impl FnOnce(&Value) -> Result<(), String>,
) -> Result<(), String> {
    let at = |message: String| format!("The diagram: {message}");
    if let Some(value) = diagram.get("description") {
        if is_empty(value) {
            return Err(at(left_out("description")));
        }
        let text = value
            .as_str()
            .ok_or_else(|| at(must_be("description", "text")))?;
        if chars(text) > DIAGRAM_DESCRIPTION_MAX {
            return Err(at(too_long("Description", DIAGRAM_DESCRIPTION_MAX)));
        }
    }
    if let Some(value) = diagram.get("lineWeight")
        && value.as_str().and_then(LineWeight::parse).is_none()
    {
        return Err(at(must_be("lineWeight", "“thin”, “medium”, or “thick”")));
    }
    let tag_ids = check_tags(diagram).map_err(at)?;
    check_scenes(diagram, &tag_ids).map_err(at)?;
    for key in ["createdAt", "updatedAt"] {
        let text = match diagram.get(key) {
            None => return Err(at(missing(key))),
            Some(value) => value.as_str().ok_or_else(|| at(must_be(key, "text")))?,
        };
        if text.parse::<jiff::Timestamp>().is_err() {
            return Err(at(must_be(key, "a date and time")));
        }
    }
    let elements = required_list(diagram, "elements").map_err(at)?;
    let allowed = |k: &str| {
        matches!(
            k,
            "id" | "name"
                | "type"
                | "description"
                | "createdAt"
                | "updatedAt"
                | "elements"
                | "lineWeight"
                | "tags"
                | "scenes"
                | "workspace"
        )
    };
    if let Some(key) = first_unknown(diagram, allowed) {
        return Err(at(format!("“{key}” isn’t a field a diagram has.")));
    }
    if !elements.is_empty() {
        return Err(at(
            "A C4 model’s elements are in its model, so “elements” must be empty.".into(),
        ));
    }
    let Some(workspace) = diagram.get("workspace") else {
        return Ok(());
    };
    check_workspace(workspace).map_err(at)?;
    Ok(())
}

/// Checks a diagram whose tags hold its arrows, as a sequence diagram's messages: its elements
/// are in none, as they show throughout, and each arrow's tags are the diagram's, each once.
fn check_arrow_tags<T: DiagramType>(
    elements: &[Value],
    connections: &[Value],
    tag_ids: &BTreeSet<String>,
) -> Result<(), String> {
    if let Some(element) = elements.iter().find(|e| e.get("tags").is_some()) {
        // Only a sequence diagram's tags hold its arrows.
        return Err(format!(
            "{}: A sequence diagram’s participants aren’t in tags: its messages are.",
            element_prefix(element.as_object())
        ));
    }
    for connection in connections {
        let tags: Vec<&str> = match connection.get("tags").and_then(Value::as_array) {
            Some(tags) => tags.iter().filter_map(Value::as_str).collect(),
            None => continue,
        };
        let id = connection
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        tags_known(&tags, tag_ids)
            .map_err(|m| format!("The {} {id}: {m}", T::ID.arrow_noun().one))?;
    }
    Ok(())
}

/// The tags or scenes of a diagram: a list, left out when it's empty.
fn named_list<'a>(diagram: &'a Object, key: &str) -> Result<&'a [Value], String> {
    match diagram.get(key) {
        None => Ok(&[]),
        Some(value) if is_empty(value) => Err(left_out(key)),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(must_be(key, "a list")),
    }
}

/// A tag's or a scene's id and name, as a message names it: "The tag “Name”", or "A tag".
fn id_and_name<'a>(
    item: &'a Value,
    what: &str,
    seen: &mut BTreeSet<&'a str>,
) -> Result<(&'a Object, &'a str, &'a str, String), String> {
    let object = item
        .as_object()
        .ok_or_else(|| format!("A {what} must be an object."))?;
    let where_ = match object.get("name").and_then(Value::as_str) {
        Some(name) => format!("The {what} “{name}”"),
        None => format!("A {what}"),
    };
    let at = |message: String| format!("{where_}: {message}");
    let id = required_text(object, "id").map_err(at)?;
    if !seen.insert(id) {
        return Err(format!("The {what} id {id} is used twice."));
    }
    let name = match object.get("name") {
        None => return Err(at(missing("name"))),
        Some(Value::String(name)) => name.as_str(),
        Some(_) => return Err(at(must_be("name", "text"))),
    };
    Ok((object, id, name, where_))
}

/// Checks a diagram's tags (beyond the prototype's file checks of its time): each with an id
/// used once and a name no other has, ignoring case. Returns their ids.
fn check_tags(diagram: &Object) -> Result<BTreeSet<String>, String> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for tag in named_list(diagram, "tags")? {
        let (object, _, name, where_) = id_and_name(tag, "tag", &mut ids)?;
        if let Some(problem) = crate::tags::name_problem(name, [], "tag", None) {
            return Err(format!("{where_}: {problem}"));
        }
        if !names.insert(name.trim().to_lowercase()) {
            return Err(format!("There’s already a tag called {}.", name.trim()));
        }
        if let Some(key) = first_unknown(object, |k| matches!(k, "id" | "name")) {
            return Err(format!("{where_}: “{key}” isn’t a field a tag has."));
        }
    }
    Ok(ids.into_iter().map(str::to_owned).collect())
}

/// Checks a diagram's scenes: each with an id used once, a name no other has, ignoring case,
/// and one or more of the diagram's tags, each once.
fn check_scenes(diagram: &Object, tag_ids: &BTreeSet<String>) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    let mut named: Vec<(&str, &str)> = Vec::new();
    for scene in named_list(diagram, "scenes")? {
        let (object, id, name, where_) = id_and_name(scene, "scene", &mut ids)?;
        let at = |message: String| format!("{where_}: {message}");
        if let Some(problem) = crate::tags::name_problem(name, named.clone(), "scene", None) {
            return Err(at(problem));
        }
        named.push((id, name));
        let tags = required_list(object, "tags").map_err(at)?;
        if tags.is_empty() {
            return Err(at("A scene must show at least one tag.".into()));
        }
        let tags: Vec<&str> = tags
            .iter()
            .map(Value::as_str)
            .collect::<Option<_>>()
            .ok_or_else(|| at(must_be("tags", "a list of text")))?;
        tags_known(&tags, tag_ids).map_err(at)?;
        if let Some(key) = first_unknown(object, |k| matches!(k, "id" | "name" | "tags")) {
            return Err(at(format!("“{key}” isn’t a field a scene has.")));
        }
    }
    Ok(())
}

/// Checks that `tags` name each tag once, and only the diagram's.
fn tags_known(tags: &[&str], tag_ids: &BTreeSet<String>) -> Result<(), String> {
    if tags.iter().collect::<BTreeSet<_>>().len() != tags.len() {
        return Err("“tags” must name each tag once.".into());
    }
    match tags.iter().find(|t| !tag_ids.contains(**t)) {
        Some(unknown) => Err(format!("The tag {unknown} isn’t one of the diagram’s.")),
        None => Ok(()),
    }
}

/// Checks that each element's tags are the diagram's, each once.
fn check_element_tags(elements: &[Value], tag_ids: &BTreeSet<String>) -> Result<(), String> {
    for element in elements {
        let tags: Vec<&str> = match element.get("tags").and_then(Value::as_array) {
            Some(tags) => tags.iter().filter_map(Value::as_str).collect(),
            None => continue,
        };
        tags_known(&tags, tag_ids)
            .map_err(|m| format!("{}: {m}", element_prefix(element.as_object())))?;
    }
    Ok(())
}

/// Checks a diagram's elements and arrows (checks 16 to 32), as in a file or on the clipboard.
pub fn check_content<T: DiagramType>(
    elements: &[Value],
    connections: &[Value],
) -> Result<(), String> {
    check_content_of::<T>(elements, connections, None)
}

/// Checks elements and arrows as `check_content` does, of a diagram of `subtype`, which can
/// allow more, such as a dynamic C4 diagram's repeated steps.
pub fn check_content_of<T: DiagramType>(
    elements: &[Value],
    connections: &[Value],
    subtype: Option<&str>,
) -> Result<(), String> {
    // 16 to 23. Each element on its own.
    let kinds: Vec<(String, &'static KindInfo<T::Kind>)> = T::kinds()
        .into_iter()
        .map(|info| (kind_name(&info.kind), info))
        .collect();
    let checked = elements
        .iter()
        .map(|value| check_element::<T>(value, &kinds))
        .collect::<Result<Vec<_>, _>>()?;

    // 24. Unique ids.
    let mut ids = BTreeSet::new();
    for element in &checked {
        if !ids.insert(element.id) {
            return Err(format!("The id {} is used twice.", element.id));
        }
    }

    // 25. Containers.
    let by_id: BTreeMap<&str, &Checked<T::Kind>> = checked.iter().map(|e| (e.id, e)).collect();
    for element in &checked {
        check_parent::<T>(element, &by_id)?;
    }

    // 26 to 32. Each arrow.
    let mut pairs = BTreeSet::new();
    // Each arrow's ends, for one that ends on another.
    let arrows: BTreeMap<&str, (&str, &str)> = connections
        .iter()
        .filter_map(|c| {
            let text = |key: &str| c.get(key).and_then(Value::as_str);
            Some((text("id")?, (text("sourceId")?, text("targetId")?)))
        })
        .collect();
    for value in connections {
        check_arrow::<T>(value, &by_id, &arrows, &mut ids, &mut pairs, subtype)?;
    }
    Ok(())
}

fn check_colors<T: DiagramType>(key: &str, value: &Value) -> Result<(), String> {
    if is_empty(value) {
        return Err(left_out(key));
    }
    let colors = value.as_object().ok_or_else(|| must_be(key, "an object"))?;
    let defaults = T::Colors::default();
    // In alphabetical order, so the first problem doesn't depend on how the file is written.
    let colors: BTreeMap<&String, &Value> = colors.iter().collect();
    for (field, color) in colors {
        if !T::Colors::FIELDS.iter().any(|(k, _)| k == field) {
            return Err(format!("The color “{field}” isn’t one this type has."));
        }
        let text = color
            .as_str()
            .filter(|c| is_hex_color(c) && c.to_lowercase() == *c);
        let Some(text) = text else {
            return Err(format!("The color “{field}” must be written as #rrggbb."));
        };
        if defaults.get(field).as_deref() == Some(text) {
            return Err(format!(
                "The color “{field}” must be left out when it’s the default."
            ));
        }
    }
    Ok(())
}

fn check_element<'a, T: DiagramType>(
    value: &'a Value,
    kinds: &[(String, &'static KindInfo<T::Kind>)],
) -> Result<Checked<'a, T::Kind>, String> {
    let prefix = element_prefix(value.as_object());
    let at = |message: String| format!("{prefix}: {message}");
    // 16.
    let object = value
        .as_object()
        .ok_or_else(|| "An element must be an object.".to_owned())?;
    // 17 to 19.
    let id = required_text(object, "id").map_err(at)?;
    let kind_names: Vec<&str> = kinds.iter().map(|(name, _)| name.as_str()).collect();
    let info = match object.get("kind") {
        None => return Err(at(missing("kind"))),
        // Read as loading reads it, so a kind's former name, kept as an alias, counts too.
        Some(kind) => serde_json::from_value::<T::Kind>(kind.clone())
            .ok()
            .and_then(|kind| kinds.iter().find(|(_, info)| info.kind == kind))
            .map(|(_, info)| *info)
            .ok_or_else(|| at(one_of("kind", &kind_names)))?,
    };
    name(object, "label").map_err(at)?;
    let label = object["label"].as_str().unwrap_or_default();
    // 20 and 21.
    required_number(object, "x").map_err(at)?;
    required_number(object, "y").map_err(at)?;
    size(object, "width").map_err(at)?;
    size(object, "height").map_err(at)?;
    if let Some(parent) = object.get("parentId") {
        if is_empty(parent) {
            return Err(at(left_out("parentId")));
        }
        if !parent.is_string() {
            return Err(at(must_be("parentId", "text")));
        }
    }
    // The diagram the element opens (beyond the prototype).
    if let Some(sub) = object.get("subDiagramId") {
        if is_empty(sub) {
            return Err(at(left_out("subDiagramId")));
        }
        if !sub.is_string() {
            return Err(at(must_be("subDiagramId", "text")));
        }
    }
    // Which tags it's in; whether they're the diagram's is checked with the diagram.
    if let Some(tags) = object.get("tags") {
        if is_empty(tags) {
            return Err(at(left_out("tags")));
        }
        let list = tags
            .as_array()
            .ok_or_else(|| at(must_be("tags", "a list")))?;
        if !list.iter().all(Value::is_string) {
            return Err(at(must_be("tags", "a list of text")));
        }
    }
    // 22.
    let fields = T::file_fields(info.kind);
    let more = T::more_file_fields(info.kind, object);
    let allowed = |k: &str| {
        matches!(
            k,
            "id" | "kind"
                | "label"
                | "x"
                | "y"
                | "width"
                | "height"
                | "parentId"
                | "subDiagramId"
                | "tags"
        ) || (info.has_description && k == "description")
            || fields.iter().chain(more).any(|f| f.key == k)
            || T::element_checked_keys(info.kind).contains(&k)
    };
    if let Some(key) = first_unknown(object, allowed) {
        return Err(at(format!("“{key}” isn’t a field {} has.", a(info.label))));
    }
    // The type's own, such as a C4 element's Structurizr details and look.
    T::check_file_element(info.kind, object, &prefix)?;
    for f in more {
        field(object, f).map_err(at)?;
    }
    // 23.
    if info.has_description {
        description(object, T::DESCRIPTION.max, T::DESCRIPTION.max_lines).map_err(at)?;
    }
    for f in fields {
        field(object, f).map_err(at)?;
    }
    Ok(Checked {
        object,
        id,
        label,
        info,
        prefix,
    })
}

fn check_parent<T: DiagramType>(
    element: &Checked<T::Kind>,
    by_id: &BTreeMap<&str, &Checked<T::Kind>>,
) -> Result<(), String> {
    let Some(parent_id) = element.object.get("parentId").and_then(Value::as_str) else {
        return Ok(());
    };
    let at = |message: String| format!("{}: {message}", element.prefix);
    let parent = by_id
        .get(parent_id)
        .ok_or_else(|| at(format!("The parent {parent_id} isn’t in the diagram.")))?;
    // Follow the parents up: reaching this element again means it's inside itself.
    let mut seen = BTreeSet::from([element.id]);
    let mut up = Some(parent_id);
    while let Some(id) = up {
        if !seen.insert(id) {
            return Err(at("It can’t be inside itself.".into()));
        }
        up = by_id
            .get(id)
            .and_then(|e| e.object.get("parentId"))
            .and_then(Value::as_str);
    }
    if !parent.info.can_contain.contains(&element.info.kind) {
        return Err(at(format!(
            "{} can’t hold {}.",
            capital_a(parent.info.label),
            a(element.info.label)
        )));
    }
    // What the type has against it, such as a component holding a component that isn't a
    // database or storage.
    if let Ok(child) =
        serde_json::from_value::<crate::engine::El<T>>(Value::Object(element.object.clone()))
        && let Some(problem) = T::hold_problem(parent.info, crate::engine::Child::Element(&child))
    {
        return Err(at(problem));
    }
    Ok(())
}

fn check_arrow<'a, T: DiagramType>(
    value: &'a Value,
    by_id: &BTreeMap<&str, &Checked<T::Kind>>,
    arrows: &BTreeMap<&str, (&str, &str)>,
    ids: &mut BTreeSet<&'a str>,
    pairs: &mut BTreeSet<(&'a str, &'a str)>,
    subtype: Option<&str>,
) -> Result<(), String> {
    let object = value.as_object();
    let text = |key: &str| {
        object
            .and_then(|o| o.get(key))
            .and_then(Value::as_str)
            .filter(|s| !is_blank(s))
    };
    let ends = text("sourceId")
        .and_then(|s| by_id.get(s))
        .zip(text("targetId").and_then(|t| by_id.get(t)));
    let noun = T::ID.arrow_noun();
    let arrow = noun.one;
    let prefix = match (ends, text("id")) {
        (Some((source, target)), _) => {
            format!("The {arrow} from “{}” to “{}”", source.label, target.label)
        }
        (None, Some(id)) => format!("The {arrow} {id}"),
        (None, None) => noun.with_capital_article(),
    };
    let at = |message: String| format!("{prefix}: {message}");
    // 26.
    let object = object.ok_or_else(|| format!("{prefix} must be an object."))?;
    let id = required_text(object, "id").map_err(at)?;
    if !ids.insert(id) {
        return Err(format!("The id {id} is used twice."));
    }
    let source_id = required_text(object, "sourceId").map_err(at)?;
    let target_id = required_text(object, "targetId").map_err(at)?;
    // An end on another arrow, where the type allows it: one between two elements, and not
    // to or from the element at its other end.
    let on_arrow = |end: &str, other: &str| {
        T::ARROWS_ON_ARROWS
            && !by_id.contains_key(end)
            && by_id.contains_key(other)
            && arrows.get(end).is_some_and(|(s, t)| {
                by_id.contains_key(s) && by_id.contains_key(t) && *s != other && *t != other
            })
    };
    if on_arrow(source_id, target_id) || on_arrow(target_id, source_id) {
        if !pairs.insert((source_id, target_id)) && !T::repeated_arrows(subtype) {
            return Err(at(format!(
                "There’s already {} from {source_id} to {target_id}.",
                noun.with_article()
            )));
        }
        return check_arrow_fields::<T>(object, None, subtype, &prefix, at);
    }
    // 27.
    for end in [source_id, target_id] {
        if !by_id.contains_key(end) {
            return Err(at(format!("There’s no element with id {end}.")));
        }
    }
    let (source, target) = (by_id[source_id], by_id[target_id]);
    // 28 to 30.
    if source_id == target_id && !T::SELF_ARROWS {
        return Err(at(format!(
            "{} can’t point to the element it starts from.",
            noun.with_capital_article()
        )));
    }
    if !source.info.connects_to.contains(&target.info.kind) {
        return Err(at(format!(
            "{} can’t have {} to {}.",
            capital_a(source.info.label),
            noun.with_article(),
            a(target.info.label)
        )));
    }
    if !pairs.insert((source_id, target_id)) && !T::repeated_arrows(subtype) {
        return Err(at(format!(
            "There’s already {} from “{}” to “{}”.",
            noun.with_article(),
            source.label,
            target.label
        )));
    }
    // Which tags it's in, where tags hold arrows; whether they're the diagram's is checked
    // with the diagram.
    if T::ID.tags_hold_arrows()
        && let Some(tags) = object.get("tags")
    {
        if is_empty(tags) {
            return Err(at(left_out("tags")));
        }
        let list = tags
            .as_array()
            .ok_or_else(|| at(must_be("tags", "a list")))?;
        if !list.iter().all(Value::is_string) {
            return Err(at(must_be("tags", "a list of text")));
        }
    }
    let ends = Some((source.info.kind, target.info.kind));
    check_arrow_fields::<T>(object, ends, subtype, &prefix, at)
}

/// Checks an arrow's fields: only those it has (31), the type's own checks, what its ends allow,
/// and each field's rule (32). `ends` are its ends' kinds, unset for one on another arrow.
fn check_arrow_fields<T: DiagramType>(
    object: &Object,
    ends: Option<(T::Kind, T::Kind)>,
    subtype: Option<&str>,
    prefix: &str,
    at: impl Fn(String) -> String,
) -> Result<(), String> {
    let noun = T::ID.arrow_noun();
    // 31.
    let allowed = |k: &str| {
        matches!(k, "id" | "sourceId" | "targetId")
            || (T::ID.tags_hold_arrows() && k == "tags")
            || T::ARROW_FIELDS.iter().any(|f| f.key == k)
            || T::ARROW_CHECKED_KEYS.contains(&k)
            || (T::HAS_ARROW_ROUTING
                && (ARROW_ROUTING_FIELDS.iter().any(|f| f.key == k)
                    // A line's bend, from a prototype build before its corners (`vertices`),
                    // which hold its shape: ignored.
                    || k == "bend"))
    };
    if let Some(key) = first_unknown(object, allowed) {
        return Err(at(format!(
            "“{key}” isn’t a field {} has.",
            noun.with_article()
        )));
    }
    // The type's own, such as a C4 relationship's Structurizr details and order.
    T::check_file_arrow(object, subtype, prefix)?;
    T::check_arrow_ends(object, ends).map_err(&at)?;
    // 32.
    for f in T::ARROW_FIELDS {
        field(object, f).map_err(&at)?;
    }
    if T::HAS_ARROW_ROUTING {
        for f in ARROW_ROUTING_FIELDS {
            field(object, f).map_err(&at)?;
        }
    }
    Ok(())
}

/// Fields of an object, named `at` in messages, as the prototype's `Fields` checks them.
pub struct Fields<'a> {
    /// What the fields are of, such as "“Booking”", which begins each message.
    pub at: String,
    pub object: &'a Object,
}

impl<'a> Fields<'a> {
    /// The fields of `object`, named `at` in messages.
    pub fn new(at: impl Into<String>, object: &'a Object) -> Self {
        Self {
            at: at.into(),
            object,
        }
    }

    /// `message`, about these fields.
    pub fn fail<T>(&self, message: impl AsRef<str>) -> Result<T, String> {
        Err(format!("{}: {}", self.at, message.as_ref()))
    }

    /// An optional field's value, refused when it's empty.
    pub fn optional(&self, key: &str) -> Result<Option<&'a Value>, String> {
        match self.object.get(key) {
            Some(value) if is_empty(value) => self.fail(left_out(key)),
            value => Ok(value),
        }
    }

    /// Text that's left out when there's none, at most `max` characters long.
    pub fn optional_text(
        &self,
        key: &str,
        max: usize,
        too_long: &str,
    ) -> Result<Option<&'a str>, String> {
        let Some(value) = self.optional(key)? else {
            return Ok(None);
        };
        let Some(text) = value.as_str() else {
            return self.fail(must_be(key, "text"));
        };
        if chars(text) > max {
            return self.fail(too_long);
        }
        Ok(Some(text))
    }

    /// A web address, starting `http://` or `https://`, or left out.
    pub fn optional_url(&self, key: &str) -> Result<(), String> {
        let too_long = format!("A URL must be {URL_MAX} characters or fewer.");
        if let Some(url) = self.optional_text(key, URL_MAX, &too_long)?
            && !is_web_address(url.trim())
        {
            return self.fail("A URL must start with http:// or https://.");
        }
        Ok(())
    }

    /// One of `values`, or left out for none, or for the default, `fallback`.
    pub fn optional_one_of(
        &self,
        key: &str,
        values: &[&str],
        fallback: Option<&str>,
    ) -> Result<(), String> {
        let Some(value) = self.optional(key)? else {
            return Ok(());
        };
        if fallback.is_some() && value.as_str() == fallback {
            return self.fail(left_out(key));
        }
        if !value.as_str().is_some_and(|v| values.contains(&v)) {
            return self.fail(one_of(key, values));
        }
        Ok(())
    }

    /// Fails on the first key, in code point order, that isn't in `allowed`.
    pub fn no_unknown(&self, allowed: &[&str], what: &str) -> Result<(), String> {
        match first_unknown(self.object, |k| allowed.contains(&k)) {
            Some(key) => self.fail(format!("“{key}” isn’t a field {what} has.")),
            None => Ok(()),
        }
    }
}

/// Whether `text` is a web address: `http://` or `https://`, in any case, then no spaces.
pub fn is_web_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !r.chars().any(char::is_whitespace))
}
