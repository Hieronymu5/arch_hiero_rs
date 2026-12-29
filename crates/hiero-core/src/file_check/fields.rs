//! The rules for a field: what its value can be, and checking one.

use std::collections::BTreeSet;

use serde_json::Value;

use super::messages::{
    blank, chars, is_blank, is_empty, left_out, missing, must_be, one_of, too_long,
};
use super::{NAME_MAX, Object};
use crate::count::InstanceCount;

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
    /// An id from a list too long to give in a message, such as an icon's: what's wrong with one
    /// that isn't on it, by `problem`, and `what` it is to agents.
    Known {
        problem: fn(&str) -> Option<String>,
        what: &'static str,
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
    /// What agents are told it means, beside the values and the limit its rule gives.
    pub note: &'static str,
    /// What they're told leaving it out means, where the rule's default doesn't say it.
    pub unset: &'static str,
}

impl Field {
    pub const fn new(key: &'static str, rule: FieldRule) -> Self {
        Self {
            key,
            rule,
            note: "",
            unset: "",
        }
    }

    /// The field, meaning `note` to agents.
    #[must_use]
    pub const fn noted(self, note: &'static str) -> Self {
        Self { note, ..self }
    }

    /// The field, left out for `unset`.
    #[must_use]
    pub const fn unset(self, unset: &'static str) -> Self {
        Self { unset, ..self }
    }
}

/// An arrow's line style: elbowed or curved, straight being the default, left out.
pub const ROUTING_FIELD: Field = Field::new(
    "routing",
    FieldRule::OneOf {
        values: &["elbow", "curved"],
        default: Some("straight"),
    },
);

/// How far along its arrow a C4 relationship's caption, or a physical arrow's protocol and
/// port, has been moved: the middle, 50, is left out.
pub const LABEL_POSITION_FIELD: Field =
    Field::new("labelPosition", FieldRule::Percent { default: Some(50) })
        .noted("how far along the line its text is")
        .unset("the middle");

/// The corners an arrow's line passes through, set by hand.
pub const VERTICES_FIELD: Field = Field::new("vertices", FieldRule::Points);

/// Where an arrow's start was moved to on its element's border.
pub const SOURCE_ANCHOR_FIELD: Field = Field::new("sourceAnchor", FieldRule::Anchor);

/// Where an arrow's end was moved to on its element's border.
pub const TARGET_ANCHOR_FIELD: Field = Field::new("targetAnchor", FieldRule::Anchor);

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

/// The alphabetically first key of `object` that `allowed` doesn't accept.
pub fn first_unknown(object: &Object, allowed: impl Fn(&str) -> bool) -> Option<&str> {
    object
        .keys()
        .map(String::as_str)
        .filter(|k| !allowed(k))
        .min()
}

/// A required, non-blank text field.
pub(super) fn required_text<'a>(object: &'a Object, key: &str) -> Result<&'a str, String> {
    match object.get(key) {
        None => Err(missing(key)),
        Some(Value::String(s)) if is_blank(s) => Err(blank(key)),
        Some(Value::String(s)) => Ok(s),
        Some(_) => Err(must_be(key, "text")),
    }
}

/// A name: required, not blank, and at most 100 characters.
pub(super) fn name(object: &Object, key: &str) -> Result<(), String> {
    match object.get(key) {
        None => Err(missing(key)),
        Some(Value::String(s)) if is_blank(s) => Err("Enter a name.".into()),
        Some(Value::String(s)) if chars(s) > NAME_MAX => Err(too_long("Name", NAME_MAX)),
        Some(Value::String(_)) => Ok(()),
        Some(_) => Err(must_be(key, "text")),
    }
}

pub(super) fn required_number(object: &Object, key: &str) -> Result<f64, String> {
    match object.get(key) {
        None => Err(missing(key)),
        Some(value) => value.as_f64().ok_or_else(|| must_be(key, "a number")),
    }
}

pub(super) fn required_list<'a>(object: &'a Object, key: &str) -> Result<&'a [Value], String> {
    match object.get(key) {
        None => Err(missing(key)),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(must_be(key, "a list")),
    }
}

/// An optional size: a number greater than 0.
pub(super) fn size(object: &Object, key: &str) -> Result<(), String> {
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
pub(super) fn description(
    object: &Object,
    max: usize,
    max_lines: Option<usize>,
) -> Result<(), String> {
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
pub(super) fn text_list<'a>(key: &str, value: &'a Value) -> Result<Vec<&'a str>, String> {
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
pub(super) fn field(object: &Object, field: &Field) -> Result<(), String> {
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
        FieldRule::Known { problem, .. } => {
            let id = value.as_str().ok_or_else(|| must_be(key, "text"))?;
            if let Some(message) = problem(id) {
                return Err(message);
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

/// Fields of an object, named `at` in messages, as the prototype's `Fields` checks them.
pub struct Fields<'a> {
    /// What the fields are of, such as "“Booking”", which begins each message.
    pub at: String,
    pub object: &'a Object,
}

/// Whether `text` is a web address: `http://` or `https://`, in any case, then no spaces.
pub fn is_web_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !r.chars().any(char::is_whitespace))
}
