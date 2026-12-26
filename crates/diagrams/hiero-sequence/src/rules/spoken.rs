//! How the diagram is read to screen readers, and named in lists of arrows.

use hiero_core::engine::{Conn, Engine, Laid};
use hiero_core::model::ElementId;

use super::SEngine;
use crate::model::{
    ComponentType, MessageKind, NotePlacement, ParticipantColor, Sequence, SequenceKind,
};

/// Such as "Note left of User" or "Note over User and Application", for a note.
pub fn note_name(eng: &SEngine, note: &Conn<Sequence>) -> String {
    let name = |id: &ElementId| eng.label_of(id).unwrap_or("participant").to_owned();
    match note.props.note_placement {
        Some(NotePlacement::Left) => format!("Note left of {}", name(&note.source_id)),
        Some(NotePlacement::Right) => format!("Note right of {}", name(&note.source_id)),
        None if note.source_id == note.target_id => {
            format!("Note over {}", name(&note.source_id))
        }
        None => format!(
            "Note over {} and {}",
            name(&note.source_id),
            name(&note.target_id)
        ),
    }
}

/// Such as "Message from User to Application", or a note's name.
pub fn entry_name(eng: &SEngine, entry: &Conn<Sequence>) -> String {
    if entry.props.is_note() {
        note_name(eng, entry)
    } else {
        eng.arrow_name(&entry.source_id, &entry.target_id)
    }
}

/// Such as "2. Return to User: Order", for the list of a participant's messages, or "3. Note
/// over User: Signs in" for a note.
pub fn arrow_title(eng: &SEngine, message: &Conn<Sequence>, outgoing: bool, other: &str) -> String {
    let number = eng
        .connections()
        .iter()
        .position(|c| c.id == message.id)
        .map_or(0, |i| i + 1);
    let kind = MessageKind::label(message.props.kind);
    let mut out = if message.props.is_note() {
        format!("{number}. {}", note_name(eng, message))
    } else if message.source_id == message.target_id {
        format!("{number}. {kind} to itself")
    } else {
        format!(
            "{number}. {kind} {} {other}",
            if outgoing { "to" } else { "from" }
        )
    };
    if let Some(label) = &message.props.label {
        out.push_str(&format!(": {label}"));
    }
    out
}

/// Such as "an arrow to Billing: getOrder(id), 2 of 5", for each of a participant's messages.
pub(super) fn message_details(eng: &SEngine, element: &Laid<Sequence>) -> Vec<String> {
    let label = |id: &ElementId| eng.label_of(id).unwrap_or_default().to_owned();
    let count = eng.connections().len();
    eng.connections()
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let kind = MessageKind::label(c.props.kind).to_lowercase();
            let text = c
                .props
                .label
                .as_ref()
                .map(|l| format!(": {l}"))
                .unwrap_or_default();
            let at = format!(", {} of {count}", i + 1);
            let on = c.source_id == *element.id() || c.target_id == *element.id();
            if c.props.is_note() {
                on.then(|| format!("{}{text}{at}", note_name(eng, c).to_lowercase()))
            } else if c.source_id == *element.id() && c.target_id == *element.id() {
                Some(format!("{kind} to itself{text}{at}"))
            } else if c.source_id == *element.id() {
                Some(format!("{kind} to {}{text}{at}", label(&c.target_id)))
            } else if c.target_id == *element.id() {
                Some(format!("{kind} from {}{text}{at}", label(&c.source_id)))
            } else {
                None
            }
        })
        .collect()
}

/// Such as "Actor (bot)" or "Component (database), green".
pub(super) fn kind_description(element: &Laid<Sequence>) -> String {
    let props = &element.el.props;
    let mut out = element.info.label.to_owned();
    if element.el.kind == SequenceKind::Actor && props.agent {
        out.push_str(" (bot)");
    }
    if let Some(t) = props
        .component_type
        .filter(|_| element.el.kind == SequenceKind::Component)
    {
        out.push_str(&format!(
            " ({})",
            ComponentType::label(Some(t)).to_lowercase()
        ));
    }
    out.push_str(&format!(
        ", {}",
        ParticipantColor::label(props.color).to_lowercase()
    ));
    out
}

/// Such as "Call from User to Application added, 3 of 3."
pub(super) fn arrow_added(eng: &Engine<Sequence>, connection: &Conn<Sequence>) -> String {
    let name = |id: &ElementId| eng.label_of(id).unwrap_or("?").to_owned();
    let count = eng.connections().len() + 1;
    if connection.props.is_note() {
        return format!("{} added, {count} of {count}.", note_name(eng, connection));
    }
    format!(
        "{} from {} to {} added, {count} of {count}.",
        MessageKind::label(connection.props.kind),
        name(&connection.source_id),
        name(&connection.target_id)
    )
}
