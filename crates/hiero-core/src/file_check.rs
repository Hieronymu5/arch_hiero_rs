//! The rules a diagram file must follow to be imported, and the message for the first one it
//! breaks. The prototype applies the same rules with the same messages, so both apps accept
//! the same files. The rules are written down in the prototype's `import-file-sync.md`; the
//! numbers in the comments below are its checks.
//!
//! Every optional value has one form: it's left out rather than written empty, `false`, or
//! as its default, so the same diagram never has two files (or two content hashes). An
//! element's description is the exception: it may be empty.

use crate::model::ColorScheme;
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::color::is_hex_color;
use crate::engine::DiagramType;
use crate::model::{DiagramFieldKind, DiagramTypeId, LineWeight};

mod content;
mod fields;
mod messages;
mod tags;

pub use content::{check_content, check_content_of};
pub use fields::{
    ARROW_ROUTING_FIELDS, DescriptionRule, Field, FieldRule, Fields, LABEL_POSITION_FIELD,
    ROUTING_FIELD, SOURCE_ANCHOR_FIELD, TARGET_ANCHOR_FIELD, URL_MAX, VERTICES_FIELD,
    first_unknown, is_web_address,
};
use fields::{name, required_list, required_text, text_list};
pub use messages::{chars, is_empty, left_out, must_be, one_of};
use messages::{missing, too_long};
use tags::{check_arrow_tags, check_element_tags, check_scenes, check_tags};

type Object = Map<String, Value>;

/// The longest diagram name, element name, and diagram description.
const NAME_MAX: usize = 100;
const DIAGRAM_DESCRIPTION_MAX: usize = 1000;

/// The key a type's colours are kept under in a file: physical diagrams use their own.
pub fn colors_key(diagram_type: DiagramTypeId) -> &'static str {
    match diagram_type {
        DiagramTypeId::Physical => "physicalColors",
        _ => "colors",
    }
}

// Messages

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
    // The type's own fields, such as a C4 diagram's Structurizr view, then its declared
    // flags and lists.
    T::check_file_diagram(diagram, elements)?;
    check_declared_fields(diagram, T::ID)?;
    let subtype = diagram.get("subtype").and_then(Value::as_str);
    check_content_of::<T>(elements, connections, subtype)?;
    check_element_tags(elements, &tag_ids)?;
    if T::ID.tags_hold_arrows() {
        check_arrow_tags::<T>(elements, connections, &tag_ids)?;
    }
    Ok(())
}

/// Checks the simple fields declared on `diagram_type`: a flag is `true`, or left out when
/// false, and a list of ids has only known ones, each once.
pub fn check_declared_fields(diagram: &Object, diagram_type: DiagramTypeId) -> Result<(), String> {
    for spec in diagram_type.diagram_field_specs() {
        let Some(value) = diagram.get(spec.key) else {
            continue;
        };
        match spec.kind {
            DiagramFieldKind::BoolFlag if *value != Value::Bool(true) => {
                return Err(format!(
                    "The diagram: “{}” must be true, or left out when it's false.",
                    spec.key
                ));
            }
            DiagramFieldKind::Ids(known) => {
                check_ids(spec.key, value, known).map_err(|m| format!("The diagram: {m}"))?;
            }
            DiagramFieldKind::BoolFlag | DiagramFieldKind::Object => {}
        }
    }
    Ok(())
}

/// Checks a list of some of the ids `known`, each once, in any order.
fn check_ids(key: &str, value: &Value, known: &[&str]) -> Result<(), String> {
    if is_empty(value) {
        return Err(left_out(key));
    }
    let mut seen = Vec::new();
    for id in text_list(key, value)? {
        if !known.contains(&id) {
            return Err(format!("“{key}” must only contain: {}.", known.join(", ")));
        }
        if seen.contains(&id) {
            return Err(format!("“{key}” can’t list “{id}” twice."));
        }
        seen.push(id);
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
