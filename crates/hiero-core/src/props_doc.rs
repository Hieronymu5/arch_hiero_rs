//! Shared `PROPS_DOC` text fragments used by diagram crates so common capabilities (arrow
//! routing, border anchors, perspectives) are documented identically in one place, and the text for
//! a type's own fields, made from the tables that check them in a file.

use std::fmt::Write;

use crate::engine::DiagramType;
use crate::file_check::{Field, FieldRule};
use crate::name_size::{FONT_SIZE_MAX, FONT_SIZE_MIN};

/// `T`'s `PROPS_DOC`, its marks filled in from the tables that check its fields. `@arrow@` is
/// every field of `ARROW_FIELDS` and `@arrow.label@` one of them. An element's go by its kind,
/// as `@zone@` or `@zone.firewall@`, and those of `EXTRA_FIELDS` by `extra`. A mark that names
/// nothing stays, which `props_doc_tests.rs` finds.
pub fn filled<T: DiagramType>() -> String {
    let fields_of = |owner: &str| match owner {
        "arrow" => T::ARROW_FIELDS,
        "extra" => T::EXTRA_FIELDS,
        _ => T::kinds()
            .into_iter()
            .find(|k| serde_json::to_value(k.kind).is_ok_and(|name| name == owner))
            .map_or(&[][..], |k| T::file_fields(k.kind)),
    };
    let fill = |mark: &str| {
        let (owner, key) = match mark.split_once('.') {
            Some((owner, key)) => (owner, Some(key)),
            None => (mark, None),
        };
        let docs: Vec<String> = fields_of(owner)
            .iter()
            .filter(|f| key.is_none_or(|key| key == f.key))
            .map(field_doc)
            .collect();
        if docs.is_empty() {
            format!("@{mark}@")
        } else {
            docs.join(", ")
        }
    };
    // Every second part is between two `@`s.
    T::PROPS_DOC
        .split('@')
        .enumerate()
        .map(|(i, part)| {
            if i % 2 == 1 {
                fill(part)
            } else {
                part.to_owned()
            }
        })
        .collect()
}

/// A field as agents read it: its name, the values it takes, its limit, what it means, and
/// what leaving it out means.
fn field_doc(field: &Field) -> String {
    let (values, limit) = values_and_limit(field);
    let default = match field.rule {
        FieldRule::OneOf { default, .. } => default.map(str::to_owned),
        FieldRule::Count { .. } => Some("1".to_owned()),
        FieldRule::FontSize { default } => Some(default.to_string()),
        FieldRule::Percent { default } => default.map(|d| d.to_string()),
        _ => None,
    };
    let omitted = match (field.rule, default) {
        // A percentage says little by itself, but can be given.
        (FieldRule::Percent { .. }, Some(d)) if !field.unset.is_empty() => {
            Some(format!("omit, or {d}, for {}", field.unset))
        }
        _ if !field.unset.is_empty() => Some(format!("omit for {}", field.unset)),
        (_, default) => default.map(|d| format!("omit for {d}")),
    };
    let note = Some(field.note.to_owned()).filter(|n| !n.is_empty());
    let meaning: Vec<String> = limit.into_iter().chain(note).collect();
    let meaning = Some(meaning.join(", ")).filter(|m| !m.is_empty());
    let about: Vec<String> = meaning.into_iter().chain(omitted).collect();
    let mut doc = field.key.to_owned();
    if !values.is_empty() {
        let _ = write!(doc, ": {values}");
    }
    if !about.is_empty() {
        let _ = write!(doc, " ({})", about.join("; "));
    }
    doc
}

/// The values a field takes, and its limit.
fn values_and_limit(field: &Field) -> (String, Option<String>) {
    match field.rule {
        FieldRule::True => ("true".to_owned(), None),
        FieldRule::OneOf { values, .. } => {
            let values: Vec<String> = values.iter().map(|v| format!("\"{v}\"")).collect();
            (values.join(" | "), None)
        }
        FieldRule::Known { what, .. } => (what.to_owned(), None),
        FieldRule::Count { max } => (format!("1-{max}"), None),
        FieldRule::CountOrRange { max } => (
            format!("1-{max}, or text for a minimum \"50+\" or a range \"50-100\""),
            None,
        ),
        FieldRule::Number => ("a number".to_owned(), None),
        FieldRule::FontSize { .. } => (
            format!("a whole number of pixels from {FONT_SIZE_MIN} to {FONT_SIZE_MAX}"),
            None,
        ),
        FieldRule::Percent { .. } => ("a whole number from 0 to 100".to_owned(), None),
        FieldRule::Text { max, .. } => (String::new(), Some(format!("≤ {max}"))),
        FieldRule::RequiredText { max, .. } => (String::new(), Some(format!("required, ≤ {max}"))),
        FieldRule::List { max, max_items, .. } => {
            let items = max_items.map_or_else(String::new, |n| format!("≤ {n}, "));
            (
                "[string]".to_owned(),
                Some(format!("{items}joined ≤ {max}")),
            )
        }
        FieldRule::Ids { .. } => (format!("[id from propValues.{}]", field.key), None),
        // Only every type's arrows have these, which `arrow_routing_doc` describes.
        FieldRule::Points | FieldRule::Anchor => (String::new(), None),
    }
}

/// Shared agent documentation for `sourceAnchor` and `targetAnchor`.
#[macro_export]
macro_rules! anchors_doc {
    () => {
        "sourceAnchor, targetAnchor: {side: \"top\" | \"right\" | \"bottom\" | \"left\", offset: 0-1 (along the side from its top or left)} (where that end was moved to on its element's border, as dragging it there does; omit, or null, for where it's routed; kept as the line is bent, cleared on that end when it's moved onto another element, an arrow with one isn't slid along its sides, and one on each end, on sides at right angles, such as left and top, gives an elbowed line a single bend)"
    };
}

/// Shared agent documentation for arrow `routing`, `vertices`, `sourceAnchor`, and `targetAnchor`.
#[macro_export]
macro_rules! arrow_routing_doc {
    () => {
        concat!(
            "Arrows also take {routing: \"elbow\" (bends at right angles, with rounded corners) | \"curved\" (a smooth curve); omit, or \"straight\", for a straight line, vertices: [{x, y}] (corners the line passes through, in canvas pixels, in order from its start, as Structurizr's vertices: an elbowed line turns at right angles at them, a curved one passes smoothly through them; with corners, each end meets the side of its element facing the nearest corner; [] or null for none), ",
            $crate::anchors_doc!(),
            "}."
        )
    };
}

/// Shared agent documentation prefix for element `perspectives`.
#[macro_export]
macro_rules! perspectives_doc {
    () => {
        "Any element can have perspectives: [{name (≤ 100, each once), value? (≤ 200), color? (\"blue\" | \"green\" | \"red\" | \"yellow\" | \"grey\"; omit for the accent), dashed?: true (a dashed badge border), description? (≤ 1000), url? (http or https)}], views of it from one angle, such as {name: \"Security\", value: \"High\"}; while viewing, choosing one badges each element with its value and fades the "
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_says_what_it_takes_and_what_leaving_it_out_means() {
        let fields = [
            Field::new(
                "end",
                FieldRule::OneOf {
                    values: &["one", "many"],
                    default: Some("none"),
                },
            )
            .noted("how many"),
            Field::new(
                "label",
                FieldRule::Text {
                    name: "Label",
                    max: 40,
                },
            )
            .noted("shown along the line"),
            Field::new("agent", FieldRule::True),
            crate::file_check::LABEL_POSITION_FIELD,
        ];
        let docs: Vec<String> = fields.iter().map(field_doc).collect();
        assert_eq!(
            docs,
            [
                "end: \"one\" | \"many\" (how many; omit for none)",
                "label (≤ 40, shown along the line)",
                "agent: true",
                "labelPosition: a whole number from 0 to 100 (how far along the line its text is; omit, or 50, for the middle)",
            ]
        );
    }
}
