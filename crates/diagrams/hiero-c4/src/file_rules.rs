//! The rules a C4 diagram's file follows beyond the shared ones: what its elements and
//! relationships carry from a Structurizr model, an element's own look, a relationship's kind
//! and order, and the diagram's `compact` and `structurizrView`. The prototype applies the same
//! rules with the same messages (its `diagram-file-check.ts`).

use std::collections::BTreeSet;

pub use hiero_core::file_check::is_web_address;
use hiero_core::file_check::{Fields, chars, left_out, must_be, one_of};
use hiero_core::perspectives::check_perspectives;
use serde_json::{Map, Value};

use crate::model::ExtraShape;

type Object = Map<String, Value>;

/// The element fields checked here, beyond the kinds' own.
pub const ELEMENT_KEYS: &[&str] = &[
    "modelId",
    "labels",
    "url",
    "properties",
    "perspectives",
    "c4Shape",
    "fillColor",
    "strokeColor",
    "fontColor",
    "borderStyle",
    "opacity",
    "icon",
];

/// The relationship fields checked here, beyond its description and technology.
pub const ARROW_KEYS: &[&str] = &[
    "kind",
    "order",
    "modelId",
    "labels",
    "url",
    "properties",
    "perspectives",
];

/// The longest of each kind of text.
const MODEL_ID_MAX: usize = 200;
const LABEL_MAX: usize = 100;
const PROPERTY_NAME_MAX: usize = 200;
const PROPERTY_VALUE_MAX: usize = 2000;
/// An icon, as a data URI: room for a small image, such as one shrunk to 96 pixels.
const ICON_MAX: usize = 60_000;
const VIEW_KEY_MAX: usize = 100;
const ENVIRONMENT_MAX: usize = 100;
const STEP_ORDER_MAX: usize = 20;
/// The most a Structurizr view's rank or node separation can be, in Structurizr's pixels.
const MAX_SEPARATION: i64 = 2000;

/// Whether every character of `text` is a letter, digit, or one of `more`, and there's one.
fn only(text: &str, more: &[char]) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || more.contains(&c))
}

/// Whether `text` is `#rrggbb` in lower case.
fn is_lower_hex(text: &str) -> bool {
    text.len() == 7
        && text.starts_with('#')
        && text[1..]
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// Whether `text` is an image as a Base64 data URI: PNG, JPEG, GIF, WebP, or SVG.
fn is_icon(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("data:image/") else {
        return false;
    };
    let Some(data) = ["png", "jpeg", "gif", "webp", "svg+xml"]
        .iter()
        .find_map(|t| rest.strip_prefix(t)?.strip_prefix(";base64,"))
    else {
        return false;
    };
    let body = data.trim_end_matches('=');
    !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/')
}

/// Checks what an element or relationship carries from a Structurizr model: its model id; its
/// Structurizr tags, each once and without commas, since Structurizr keeps them as one
/// comma-separated list; a URL, which must be a web address, so following it can't run script;
/// properties, each name non-blank; and perspectives, each with a name, its own once.
fn check_details(at: &Fields<'_>) -> Result<(), String> {
    at.optional_text(
        "modelId",
        MODEL_ID_MAX,
        &format!("A model id must be {MODEL_ID_MAX} characters or fewer."),
    )?;
    if let Some(labels) = at.optional("labels")? {
        let Some(list) = labels.as_array() else {
            return at.fail(must_be("labels", "a list"));
        };
        let texts: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
        if texts.len() != list.len() || texts.iter().any(|t| t.trim().is_empty()) {
            return at.fail(must_be("labels", "a list of text"));
        }
        if texts.iter().any(|t| t.contains(',')) {
            return at.fail("A Structurizr tag can’t have a comma in it.");
        }
        if texts.iter().any(|t| chars(t) > LABEL_MAX) {
            return at.fail(format!(
                "A Structurizr tag must be {LABEL_MAX} characters or fewer."
            ));
        }
        let mut seen = BTreeSet::new();
        if let Some(repeated) = texts.iter().find(|t| !seen.insert(**t)) {
            return at.fail(format!("The Structurizr tag “{repeated}” is there twice."));
        }
    }
    at.optional_url("url")?;
    if let Some(properties) = at.optional("properties")? {
        let Some(properties) = properties.as_object() else {
            return at.fail(must_be("properties", "an object"));
        };
        for (name, value) in properties {
            if name.trim().is_empty() {
                return at.fail("A property’s name must not be blank.");
            }
            if chars(name) > PROPERTY_NAME_MAX {
                return at.fail(format!(
                    "A property’s name must be {PROPERTY_NAME_MAX} characters or fewer."
                ));
            }
            let Some(value) = value.as_str() else {
                return at.fail(format!("The property “{name}” must be text."));
            };
            if value.trim().is_empty() {
                return at.fail(format!(
                    "The property “{name}” must be left out when it’s empty."
                ));
            }
            if chars(value) > PROPERTY_VALUE_MAX {
                return at.fail(format!(
                    "A property’s value must be {PROPERTY_VALUE_MAX} characters or fewer."
                ));
            }
        }
    }
    check_perspectives(at, false)?;
    Ok(())
}

/// Checks how an element looks, beyond its colour: a shape of its own, which a boundary
/// hasn't; its own colours, each `#rrggbb` in lower case; a dashed or dotted border; an icon;
/// and its opacity, a whole percentage below 100, which is the default.
fn check_look(boundary: bool, at: &Fields<'_>) -> Result<(), String> {
    if boundary && at.object.contains_key("c4Shape") {
        return at
            .fail("A boundary has no shape of its own: “c4Shape” isn’t a field a boundary has.");
    }
    let shapes: Vec<&str> = ExtraShape::ALL
        .iter()
        .map(|(shape, _)| shape_name(*shape))
        .collect();
    at.optional_one_of("c4Shape", &shapes, None)?;
    for key in ["fillColor", "strokeColor", "fontColor"] {
        if let Some(color) = at.optional(key)?
            && !color.as_str().is_some_and(is_lower_hex)
        {
            return at.fail(format!(
                "“{key}” must be a color such as #1168bd, in lower case."
            ));
        }
    }
    at.optional_one_of("borderStyle", &["dashed", "dotted"], Some("solid"))?;
    if let Some(icon) = at.optional("icon")? {
        let Some(icon) = icon.as_str().filter(|i| is_icon(i)) else {
            return at
                .fail("“icon” must be a PNG, JPEG, GIF, WebP, or SVG image as a Base64 data URI.");
        };
        if icon.len() > ICON_MAX {
            return at.fail(format!("“icon” can be at most {ICON_MAX} characters."));
        }
    }
    if let Some(opacity) = at.optional("opacity")? {
        if opacity.as_f64() == Some(100.0) {
            return at.fail(left_out("opacity"));
        }
        if !opacity.as_i64().is_some_and(|o| (0..=100).contains(&o)) {
            return at.fail("“opacity” must be a whole number from 0 to 100.");
        }
    }
    Ok(())
}

/// A shape as a file names it, such as "mobile-portrait".
fn shape_name(shape: ExtraShape) -> &'static str {
    match shape {
        ExtraShape::Box => "box",
        ExtraShape::Square => "square",
        ExtraShape::Person => "person",
        ExtraShape::Browser => "browser",
        ExtraShape::Folder => "folder",
        ExtraShape::Terminal => "terminal",
        ExtraShape::Bucket => "bucket",
        ExtraShape::Cylinder => "cylinder",
        ExtraShape::Pipe => "pipe",
        ExtraShape::Hexagon => "hexagon",
        ExtraShape::Component => "component",
        ExtraShape::Ellipse => "ellipse",
        ExtraShape::Circle => "circle",
        ExtraShape::Diamond => "diamond",
        ExtraShape::Robot => "robot",
        ExtraShape::Window => "window",
        ExtraShape::Shell => "shell",
        ExtraShape::MobilePortrait => "mobile-portrait",
        ExtraShape::MobileLandscape => "mobile-landscape",
    }
}

/// Checks what a C4 element in a file has from Structurizr, and its own look. `at` names it.
pub fn check_element(boundary: bool, element: &Object, at: &str) -> Result<(), String> {
    let fields = Fields::new(at, element);
    check_details(&fields)?;
    check_look(boundary, &fields)
}

/// Checks a C4 relationship in a file of a diagram of `subtype`: only a dynamic diagram's are
/// steps, with an order, some of them answers; and what it has from Structurizr, and its kind,
/// asynchronous or an answer, and its order. `at` names it.
pub fn check_arrow(arrow: &Object, subtype: Option<&str>, at: &str) -> Result<(), String> {
    let fields = Fields::new(at, arrow);
    if subtype != Some("dynamic") {
        if arrow.contains_key("order") {
            return fields.fail("Only a dynamic diagram’s relationships have an order.");
        }
        if arrow.get("kind").and_then(Value::as_str) == Some("return") {
            return fields.fail("Only a dynamic diagram’s relationships can be answers.");
        }
    }
    check_details(&fields)?;
    fields.optional_one_of("kind", &["async", "return"], Some("call"))?;
    if let Some(order) = fields.optional_text(
        "order",
        STEP_ORDER_MAX,
        &format!("An order must be {STEP_ORDER_MAX} characters or fewer."),
    )? && !only(order, &['.', '-', '_'])
    {
        return fields
            .fail("An order can only have letters, digits, dots, hyphens and underscores.");
    }
    Ok(())
}

/// Checks a C4 diagram's own fields: whether it's drawn compact, and how it's exported as a
/// Structurizr view, left out when it's all worked out on export: a key of letters, digits,
/// hyphens and underscores; an environment's name; a scope that's one of the diagram's
/// elements; and an automatic layout's direction and gaps, whole numbers from 0 to
/// `MAX_SEPARATION`.
pub fn check_diagram(diagram: &Object, elements: &[Value]) -> Result<(), String> {
    let at = Fields::new("The diagram", diagram);
    if let Some(compact) = at.optional("compact")?
        && !compact.is_boolean()
    {
        return at.fail("“compact” must be true or false.");
    }
    let Some(settings) = at.optional("structurizrView")? else {
        return Ok(());
    };
    let Some(settings) = settings.as_object() else {
        return at.fail(must_be("structurizrView", "an object"));
    };
    let view = Fields::new("The diagram, its Structurizr view", settings);
    view.no_unknown(
        &["key", "environment", "scopeId", "automaticLayout"],
        "a Structurizr view",
    )?;
    if let Some(key) = view.optional_text(
        "key",
        VIEW_KEY_MAX,
        &format!("A view key must be {VIEW_KEY_MAX} characters or fewer."),
    )? && !only(key, &['-', '_'])
    {
        return view.fail("A view key can only have letters, digits, hyphens and underscores.");
    }
    view.optional_text(
        "environment",
        ENVIRONMENT_MAX,
        &format!("An environment must be {ENVIRONMENT_MAX} characters or fewer."),
    )?;
    if let Some(scope) = view.optional_text(
        "scopeId",
        MODEL_ID_MAX,
        &format!("A model id must be {MODEL_ID_MAX} characters or fewer."),
    )? && !elements
        .iter()
        .any(|e| e.get("id").and_then(Value::as_str) == Some(scope))
    {
        return view.fail(format!("The scope {scope} isn’t in the diagram."));
    }
    let Some(layout) = view.optional("automaticLayout")? else {
        return Ok(());
    };
    let Some(layout) = layout.as_object() else {
        return view.fail(must_be("automaticLayout", "an object"));
    };
    let auto = Fields::new(
        "The diagram, its Structurizr view, its automatic layout",
        layout,
    );
    auto.no_unknown(
        &["rankDirection", "rankSeparation", "nodeSeparation"],
        "an automatic layout",
    )?;
    let directions = ["TopBottom", "BottomTop", "LeftRight", "RightLeft"];
    match layout.get("rankDirection") {
        None => return auto.fail("“rankDirection” is missing."),
        Some(direction) if !direction.as_str().is_some_and(|d| directions.contains(&d)) => {
            return auto.fail(one_of("rankDirection", &directions));
        }
        Some(_) => {}
    }
    for gap in ["rankSeparation", "nodeSeparation"] {
        if let Some(value) = auto.optional(gap)? {
            if !value.is_number() {
                return auto.fail(must_be(gap, "a number"));
            }
            if !value
                .as_i64()
                .is_some_and(|v| (0..=MAX_SEPARATION).contains(&v))
            {
                return auto.fail(format!(
                    "“{gap}” must be a whole number from 0 to {MAX_SEPARATION}."
                ));
            }
        }
    }
    Ok(())
}
