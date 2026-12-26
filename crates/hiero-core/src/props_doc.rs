//! Shared `PROPS_DOC` text fragments used by diagram crates so common capabilities (arrow
//! routing, border anchors, perspectives) are documented identically in one place, and the text for
//! a type's own fields, made from the tables that check them in a file.

use std::fmt::Write;

use crate::file_check::{Field, FieldRule};

/// Where a `PROPS_DOC` has its arrows' fields, as `fields_doc` lists them.
pub const ARROW_PROPS: &str = "@arrow-props@";

/// `fields` as agents read them: each one's name, the values it takes, what it means, and what
/// leaving it out means.
pub fn fields_doc(fields: &[Field]) -> String {
    let docs: Vec<String> = fields.iter().map(field_doc).collect();
    docs.join(", ")
}

fn field_doc(field: &Field) -> String {
    let quoted = |values: &[&str]| {
        let values: Vec<String> = values.iter().map(|v| format!("\"{v}\"")).collect();
        values.join(" | ")
    };
    // The values it takes, its limit, and its default.
    let (values, limit, default) = match field.rule {
        FieldRule::True => ("true".to_owned(), None, None),
        FieldRule::OneOf { values, default } => {
            (quoted(values), None, default.map(|d| format!("\"{d}\"")))
        }
        FieldRule::Count { max } => (format!("2-{max}"), None, Some("1".to_owned())),
        FieldRule::Percent { default } => (
            "a whole number from 0 to 100".to_owned(),
            None,
            default.map(|d| d.to_string()),
        ),
        FieldRule::Text { max, .. } => (String::new(), Some(format!("≤ {max}")), None),
        FieldRule::RequiredText { max, .. } => {
            (String::new(), Some(format!("required, ≤ {max}")), None)
        }
        // Its note says what it takes.
        _ => (String::new(), None, None),
    };
    let mut about: Vec<String> = limit.into_iter().collect();
    if !field.note.is_empty() {
        about.push(field.note.to_owned());
    }
    let mut about = about.join(", ");
    if let Some(default) = default {
        let gap = if about.is_empty() { "" } else { "; " };
        let _ = write!(about, "{gap}omit for {default}");
    }
    let mut doc = field.key.to_owned();
    if !values.is_empty() {
        let _ = write!(doc, ": {values}");
    }
    if !about.is_empty() {
        let _ = write!(doc, " ({about})");
    }
    doc
}

/// Shared agent documentation for `sourceAnchor` and `targetAnchor`.
#[macro_export]
macro_rules! anchors_doc {
    () => {
        "sourceAnchor, targetAnchor: {side: \"top\" | \"right\" | \"bottom\" | \"left\", offset: 0-1 (along the side from its top or left)} (where that end was moved to on its element's border, as dragging it there does; omit, or null, for where it's routed; kept as the line is bent, cleared on that end when it's moved onto another element, and an arrow with one isn't slid along its sides)"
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
        ];
        assert_eq!(
            fields_doc(&fields),
            "end: \"one\" | \"many\" (how many; omit for \"none\"), \
             label (≤ 40, shown along the line), agent: true"
        );
    }
}
