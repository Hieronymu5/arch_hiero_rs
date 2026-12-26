//! What was read made the diagram's content, keeping what the DSL can't hold.

use hiero_core::engine::{Conn, El, Engine};
use hiero_core::model::{ConnectionId, Element, ElementId};

use super::parse::{DashedFilled, DslError, ParsedDsl, parse_dsl};
use crate::model::{Sequence, SequenceKind, SequenceMessage, SequenceProps};
use crate::rules::left_to_right;
use crate::timeline::{TOP, shown_description};

/// The first line of `text` with a dashed arrow with a filled head, `-->` or `--`, as an error
/// on that line, so it shows while typing.
pub fn find_dashed_filled(text: &str) -> Option<DslError> {
    text.lines().enumerate().find_map(|(i, line)| {
        let error = parse_dsl(line, DashedFilled::Error).err()?;
        error.dashed.then(|| {
            let message = error
                .message
                .replace("at line 1;", &format!("at line {};", i + 1));
            DslError {
                message,
                line: Some(i + 1),
                dashed: true,
            }
        })
    })
}

/// Puts what `parsed` holds in the diagram's place: its participants, in a row in their order,
/// and its messages. A participant matches one already there with the same name and
/// description, or else the same name, and keeps its kind, colour, link, and tags; any other is
/// a new application.
pub fn apply(eng: &mut Engine<Sequence>, parsed: &ParsedDsl) {
    let existing: Vec<El<Sequence>> = {
        let elements = eng.elements();
        left_to_right(elements)
            .into_iter()
            .map(|i| elements[i].clone())
            .collect()
    };
    let mut unmatched: Vec<bool> = vec![true; existing.len()];
    let mut ids: Vec<(String, ElementId)> = Vec::new();
    let mut elements = Vec::new();
    // In their order, far apart: the row's rules close them up.
    let mut x = 0.0;
    for p in &parsed.participants {
        let exact = existing.iter().enumerate().position(|(i, e)| {
            unmatched[i]
                && e.label.trim() == p.label
                && shown_description(e) == p.description.as_deref()
        });
        let by_name = || {
            existing.iter().enumerate().position(|(i, e)| {
                let name = e.label.trim().to_lowercase();
                unmatched[i] && (name == p.label.to_lowercase() || name == p.key.to_lowercase())
            })
        };
        let element = match exact.or_else(by_name) {
            Some(i) => {
                unmatched[i] = false;
                Element {
                    label: p.label.clone(),
                    description: p.description.clone(),
                    x,
                    y: TOP,
                    ..existing[i].clone()
                }
            }
            None => Element {
                id: ElementId(eng.new_id()),
                kind: SequenceKind::Application,
                label: p.label.clone(),
                description: p.description.clone(),
                parent_id: None,
                sub_diagram_id: None,
                tags: Vec::new(),
                props: SequenceProps::default(),
                width: None,
                height: None,
                x,
                y: TOP,
            },
        };
        ids.push((p.key.clone(), element.id.clone()));
        elements.push(element);
        x += 300.0;
    }
    let id_of = |key: &str| {
        ids.iter()
            .find(|(k, _)| k == key)
            .map(|(_, id)| id.clone())
            .expect("every message's participants are read")
    };
    let messages: Vec<Conn<Sequence>> = parsed
        .messages
        .iter()
        .map(|m| hiero_core::model::Connection {
            id: ConnectionId(eng.new_id()),
            source_id: id_of(&m.source),
            target_id: id_of(&m.target),
            tags: Vec::new(),
            props: SequenceMessage {
                kind: m.kind,
                note_placement: m.placement,
                label: m.label.clone(),
            },
        })
        .collect();
    eng.set_elements(elements);
    eng.set_connections(messages);
}
