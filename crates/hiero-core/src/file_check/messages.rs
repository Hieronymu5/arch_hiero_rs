//! What's said of a file that breaks a rule, worded alike throughout.

use serde_json::Value;

pub(super) fn missing(key: &str) -> String {
    format!("“{key}” is missing.")
}

pub fn must_be(key: &str, what: &str) -> String {
    format!("“{key}” must be {what}.")
}

pub(super) fn blank(key: &str) -> String {
    format!("“{key}” must not be blank.")
}

pub fn one_of(key: &str, values: &[&str]) -> String {
    format!("“{key}” must be one of: {}.", values.join(", "))
}

pub fn left_out(key: &str) -> String {
    format!("“{key}” must be left out when it’s empty or the default.")
}

pub(super) fn too_long(name: &str, max: usize) -> String {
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
pub(super) fn a(label: &str) -> String {
    format!("{} {label}", article(label).to_lowercase())
}

/// A kind's label with its article, capitalised, such as "An Actor".
pub(super) fn capital_a(label: &str) -> String {
    format!("{} {label}", article(label))
}

pub fn chars(text: &str) -> usize {
    text.chars().count()
}

pub(super) fn is_blank(text: &str) -> bool {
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
