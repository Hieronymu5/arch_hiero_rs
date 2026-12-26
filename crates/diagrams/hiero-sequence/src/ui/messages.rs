//! A sequence diagram's messages and notes: adding them, moving them in their order, and their
//! properties.

use egui::Ui;
use hiero_core::engine::{Conn, DiagramType, Engine, validate_length};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_editor::PropsCx;
use hiero_editor::widgets::{self, select, text_field};

use crate::model::{
    LABEL_MAX, MessageKind, NOTE_LABEL_MAX, NotePlacement, Sequence, SequenceMessage,
};
use crate::rules::{left_to_right, normalized_arrow};
use crate::timeline::{note_spanning, note_step};

/// Where a note goes: its participants, the first and the last it's over, and where it is
/// beside them.
pub(super) type NotePlace = (ElementId, ElementId, Option<NotePlacement>);

/// Moves the message `id` one place earlier or later. Returns whether it could.
pub(super) fn step_message(eng: &mut Engine<Sequence>, id: &ConnectionId, later: bool) -> bool {
    let Some(at) = eng.connections().iter().position(|c| c.id == *id) else {
        return false;
    };
    let count = eng.connections().len();
    let name = eng
        .connection(id)
        .map(|c| eng.connection_name(c))
        .unwrap_or_default();
    match (later, at) {
        (false, 0) => eng.announcement = format!("{name} is already first."),
        (true, _) if at + 1 == count => eng.announcement = format!("{name} is already last."),
        _ => {
            eng.move_connection(id, if later { at + 1 } else { at - 1 });
            return true;
        }
    }
    false
}

/// Adds the answer to the call `id` right after it: a return from where it went back to where
/// it came from, and selects it.
pub(super) fn add_return(eng: &mut Engine<Sequence>, id: &ConnectionId) {
    let Some(call) = eng.connection(id).cloned() else {
        return;
    };
    let Some(at) = eng.connections().iter().position(|c| c.id == *id) else {
        return;
    };
    let Some(back) = eng.add_connection(&call.target_id, &call.source_id) else {
        return;
    };
    let announcement = eng.announcement.clone();
    eng.set_connection_props(
        &back,
        SequenceMessage {
            kind: Some(MessageKind::Return),
            ..SequenceMessage::default()
        },
    );
    eng.move_connection(&back, at + 1);
    eng.select_connection(&back);
    eng.announcement = announcement.replace("Call", "Return");
}

/// Adds a note at `place`, `index` in the order of messages and notes, and selects it.
pub(super) fn add_note(eng: &mut Engine<Sequence>, place: NotePlace, index: usize) {
    let (source, target, placement) = place;
    let Some(id) = eng.add_connection(&source, &target) else {
        return;
    };
    eng.set_connection_props(&id, SequenceMessage::note(placement, None));
    eng.move_connection(&id, index);
    eng.select_connection(&id);
    let count = eng.connections().len();
    let at = eng
        .connections()
        .iter()
        .position(|c| c.id == id)
        .map_or(count, |i| i + 1);
    let name = eng.connection(&id).map(|c| eng.connection_name(c));
    eng.announcement = format!("{} added, {at} of {count}.", name.unwrap_or_default());
}

/// Adds a note at the end, over `on`, or the selected participant, or else the first.
pub(super) fn add_note_over(eng: &mut Engine<Sequence>, on: Option<ElementId>) {
    let first = || {
        let elements = eng.elements();
        left_to_right(elements)
            .first()
            .map(|&i| elements[i].id.clone())
    };
    let Some(on) = on.or_else(|| eng.selected_id().cloned()).or_else(first) else {
        return;
    };
    let index = eng.connections().len();
    add_note(eng, (on.clone(), on, None), index);
}

/// Puts the note `id` at `place`. Returns whether it moved.
fn place_note(eng: &mut Engine<Sequence>, id: &ConnectionId, place: NotePlace) -> bool {
    let (source, target, placement) = place;
    let Some(note) = eng.connection(id) else {
        return false;
    };
    if note.source_id == source
        && note.target_id == target
        && note.props.note_placement == placement
    {
        return false;
    }
    let connections = eng
        .connections()
        .iter()
        .cloned()
        .map(|mut c| {
            if c.id == *id {
                c.source_id = source.clone();
                c.target_id = target.clone();
                c.props.note_placement = placement;
            }
            c
        })
        .collect();
    eng.set_connections(connections);
    if let Some(note) = eng.connection(id) {
        eng.announcement = format!("{}.", eng.connection_name(note));
    }
    true
}

/// Moves the selected note one place left or right, or with `span`, makes it reach one
/// participant further or less far along the row.
pub(super) fn step_note(
    eng: &mut Engine<Sequence>,
    id: &ConnectionId,
    rightward: bool,
    span: bool,
) {
    let Some(note) = eng.connection(id).cloned() else {
        return;
    };
    let next = if span {
        note_spanning(eng.layout(), &note, rightward).map(|(s, t)| (s, t, None))
    } else {
        note_step(eng.layout(), &note, rightward)
    };
    match next {
        Some(place) => {
            place_note(eng, id, place);
        }
        None => {
            let name = eng.connection_name(&note);
            eng.announcement = match (span, rightward) {
                (true, true) => format!("{name} already reaches the last participant."),
                (true, false) => format!("{name} is already over one participant."),
                (false, true) => format!("{name} is already rightmost."),
                (false, false) => format!("{name} is already leftmost."),
            };
        }
    }
}

/// A note's properties: its text, its participant, where it is beside it, and the participant
/// it reaches to.
pub(super) fn note_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Sequence>, note: &Conn<Sequence>) {
    let id = note.id.clone();
    let mut field: Option<&'static str> = None;
    let mut props = note.props.clone();
    let (mut source, mut target) = (note.source_id.clone(), note.target_id.clone());
    if let Some(v) = text_field(
        ui,
        cx.arrow_field_id(&id, "label"),
        "Text",
        note.props.label.as_deref().unwrap_or_default(),
        true,
        |t| validate_length("Note", t, NOTE_LABEL_MAX),
    ) {
        props.label = Some(v);
        field = Some("label");
    }
    let row: Vec<(ElementId, String)> = {
        let elements = cx.eng.elements();
        left_to_right(elements)
            .into_iter()
            .map(|i| (elements[i].id.clone(), elements[i].label.clone()))
            .collect()
    };
    if let Some(Some(chosen)) = select(
        ui,
        cx.arrow_field_id(&id, "participant"),
        "Participant",
        &Some(source.clone()),
        None,
        &row,
    ) {
        // A note on one participant moves with it; one over several keeps reaching to the
        // same, unless that's the one chosen.
        if source == target || chosen == target {
            target = chosen.clone();
        }
        source = chosen;
        field = Some("participant");
    }
    widgets::label(ui, "Placement", false);
    ui.horizontal_wrapped(|ui| {
        for value in NotePlacement::CHOICES {
            if ui
                .radio_value(
                    &mut props.note_placement,
                    value,
                    NotePlacement::label(value),
                )
                .changed()
            {
                field = Some("placement");
            }
        }
    });
    if props.note_placement.is_some() {
        target = source.clone();
    } else if row.len() > 1 {
        let name = cx.eng.label_of(&source).unwrap_or_default().to_owned();
        let options: Vec<(ElementId, String)> =
            std::iter::once((source.clone(), format!("Only {name}")))
                .chain(row.iter().filter(|(e, _)| *e != source).cloned())
                .collect();
        if let Some(Some(chosen)) = select(
            ui,
            cx.arrow_field_id(&id, "span"),
            "Span across",
            &Some(target.clone()),
            None,
            &options,
        ) {
            target = chosen;
            field = Some("span");
        }
    }
    if let Some(field) = field {
        let props = normalized_arrow(props);
        let changed = props != note.props || source != note.source_id || target != note.target_id;
        if Sequence::validate_arrow(&props).is_ok() && changed {
            let placement = props.note_placement;
            cx.apply(Some(format!("{id}:{field}")), move |eng| {
                eng.set_connection_props(&id, props);
                place_note(eng, &id, (source, target, placement));
            });
        }
    }
}

/// A message's properties: its text and its kind.
pub(super) fn message_properties(
    ui: &mut Ui,
    cx: &mut PropsCx<'_, Sequence>,
    connection: &Conn<Sequence>,
) {
    let id = connection.id.clone();
    let current = connection.props.clone();
    let mut message = current.clone();
    let mut field: Option<&'static str> = None;
    if let Some(v) = text_field(
        ui,
        cx.arrow_field_id(&id, "label"),
        if current.is_return() {
            "Text (what it returns)"
        } else {
            "Text"
        },
        current.label.as_deref().unwrap_or_default(),
        true,
        |t| validate_length("Text", t, LABEL_MAX),
    ) {
        message.label = Some(v);
        field = Some("label");
    }
    widgets::label(ui, "Type", false);
    ui.horizontal_wrapped(|ui| {
        for value in MessageKind::CHOICES {
            if ui
                .radio_value(&mut message.kind, value, MessageKind::label(value))
                .changed()
            {
                field = Some("kind");
            }
        }
    });
    if let Some(field) = field {
        let message = normalized_arrow(message);
        if Sequence::validate_arrow(&message).is_ok() && message != current {
            let target = id.clone();
            cx.apply(Some(format!("{id}:{field}")), move |eng| {
                eng.set_connection_props(&target, message);
            });
        }
    }
}
