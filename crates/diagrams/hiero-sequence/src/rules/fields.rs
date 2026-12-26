//! What a file or an edit can hold for each element and arrow.

use hiero_core::file_check::{Field, FieldRule};
use serde_json::{Map, Value};

use crate::model::{LABEL_MAX, NOTE_LABEL_MAX, SequenceKind};

const COLOR: Field = Field::new(
    "color",
    FieldRule::OneOf {
        values: &["green", "red", "yellow"],
        default: Some("blue"),
    },
);

const ACTOR_FIELDS: &[Field] = &[COLOR, Field::new("agent", FieldRule::True)];

const APPLICATION_FIELDS: &[Field] = &[COLOR];

const COMPONENT_FIELDS: &[Field] = &[
    COLOR,
    Field::new(
        "componentType",
        FieldRule::OneOf {
            values: &["database", "storage"],
            default: None,
        },
    ),
];

pub(super) const ARROW_FIELDS: &[Field] = &[
    Field::new(
        "kind",
        FieldRule::OneOf {
            values: &["async", "return", "note"],
            default: Some("call"),
        },
    ).noted("async has an open head, for a message not waited on; return is dashed with an open head, for the answer to a call, sent back to its caller; for note, see below").unset("a call, with a solid head"),
    Field::new(
        "notePlacement",
        FieldRule::OneOf {
            values: &["left", "right"],
            default: Some("over"),
        },
    ).noted("beside its participant: give the same participant as source and target"),
    Field::new(
        "label",
        FieldRule::Text {
            name: "Text",
            max: NOTE_LABEL_MAX,
        },
    ).noted("with line breaks, each line above the last; ≤ 100 for a message: the call, such as \"getOrder(id)\", or what a return gives back, such as \"Order\""),
];

/// Checks what `ARROW_FIELDS` can't: a message's text is shorter than a note's, only notes have
/// a placement, and a note beside a participant is on one alone.
pub(super) fn check_file_arrow(arrow: &Map<String, Value>, at: &str) -> Result<(), String> {
    let note = arrow.get("kind").and_then(Value::as_str) == Some("note");
    let label = arrow
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let (name, max) = if note {
        ("Note", NOTE_LABEL_MAX)
    } else {
        ("Text", LABEL_MAX)
    };
    if label.chars().count() > max {
        return Err(format!("{at}: {name} must be {max} characters or fewer."));
    }
    let beside = arrow.get("notePlacement").and_then(Value::as_str);
    if beside.is_some() && !note {
        return Err(format!("{at}: “notePlacement” is only for notes."));
    }
    let end = |key: &str| arrow.get(key).and_then(Value::as_str);
    if beside.is_some_and(|p| p != "over") && end("sourceId") != end("targetId") {
        return Err(format!(
            "{at}: A note to the left or right must be on a single participant."
        ));
    }
    Ok(())
}

pub(super) fn file_fields(kind: SequenceKind) -> &'static [Field] {
    match kind {
        SequenceKind::Actor => ACTOR_FIELDS,
        SequenceKind::Application => APPLICATION_FIELDS,
        SequenceKind::Component => COMPONENT_FIELDS,
    }
}
