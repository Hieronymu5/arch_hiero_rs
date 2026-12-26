//! Applying an edit: what's kept of it, what it changes with it, and how it's checked.

use hiero_core::engine::{El, validate_label, validate_length};

use crate::model::{DESCRIPTION_MAX, Sequence, SequenceMessage};

/// A message as stored: its text trimmed, and left out when blank, and a placement only on a
/// note.
pub fn normalized_arrow(arrow: SequenceMessage) -> SequenceMessage {
    SequenceMessage {
        note_placement: arrow.note_placement.filter(|_| arrow.is_note()),
        label: arrow
            .label
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty()),
        ..arrow
    }
}

pub(super) fn validate_element(element: &El<Sequence>) -> Result<(), String> {
    validate_label(&element.label)?;
    validate_length(
        "Description",
        element.description.as_deref().unwrap_or_default(),
        DESCRIPTION_MAX,
    )
}

pub(super) fn validate_arrow(arrow: &SequenceMessage) -> Result<(), String> {
    if arrow.note_placement.is_some() && !arrow.is_note() {
        return Err("Only a note has a placement.".into());
    }
    validate_length(
        if arrow.is_note() { "Note" } else { "Text" },
        arrow.label.as_deref().unwrap_or_default(),
        arrow.label_max(),
    )
}
