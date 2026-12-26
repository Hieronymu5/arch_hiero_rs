//! The diagram written as DSL.

use hiero_core::engine::{Conn, El};
use hiero_core::model::ElementId;
use hiero_core::stored::{ContentError, StoredContent};

use crate::model::{MessageKind, NotePlacement, Sequence};
use crate::rules::left_to_right;
use crate::timeline::shown_description;

/// The words a participant's name can't start with unquoted, as js-sequence-diagrams reads
/// them without regard to case.
const RESERVED: [&str; 6] = [
    "participant",
    "left of",
    "right of",
    "over",
    "note",
    "title",
];

/// What can't be in a participant's name unquoted, with `#`, which starts a comment, and `\`.
const UNSAFE: [char; 7] = ['-', ':', '>', ',', '#', '"', '\\'];

/// `text` split at a final ` as <alias>`, as js-sequence-diagrams reads a participant's name:
/// what's before it, trimmed, and the alias.
pub(super) fn split_alias(text: &str) -> Option<(&str, &str)> {
    let (space_at, space) = text.char_indices().rev().find(|(_, c)| c.is_whitespace())?;
    let alias_at = space_at + space.len_utf8();
    let alias = &text[alias_at..];
    if alias.is_empty() {
        return None;
    }
    let before = text[..alias_at].trim_end();
    let as_at = before.len().checked_sub(2)?;
    if !before.is_char_boundary(as_at) || !before[as_at..].eq_ignore_ascii_case("as") {
        return None;
    }
    let display = &before[..as_at];
    if !display.ends_with(char::is_whitespace) || display.trim().is_empty() {
        return None;
    }
    Some((display.trim(), alias))
}

fn escape_newlines(text: &str) -> String {
    text.replace("\r\n", "\\n").replace(['\r', '\n'], "\\n")
}

/// A name as written in quotes: its double quotes made single, and its lines joined by `\n`.
pub(super) fn quoted(text: &str) -> String {
    escape_newlines(&text.replace('"', "'"))
}

/// Whether `text` can stand for a participant as it is, unquoted.
fn usable_as_is(text: &str, taken: &[String]) -> bool {
    !text.is_empty()
        && !text.contains(['\r', '\n'])
        && !text.contains(UNSAFE)
        && !starts_reserved(text)
        && split_alias(text).is_none()
        && !taken.contains(&text.to_lowercase())
}

/// A short name for a participant, made of its name's letters, digits, and underscores, and
/// numbered when another has it.
fn unique_alias(label: &str, taken: &[String]) -> String {
    let mut cleaned = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            cleaned.push(c);
        } else if !cleaned.ends_with('_') {
            cleaned.push('_');
        }
    }
    let cleaned = cleaned.trim_matches('_');
    let base = if cleaned.is_empty() || starts_reserved(cleaned) {
        "Participant"
    } else {
        cleaned
    };
    let mut candidate = base.to_owned();
    let mut n = 2;
    while taken.contains(&candidate.to_lowercase()) {
        candidate = format!("{base}_{n}");
        n += 1;
    }
    candidate
}

/// The arrow written for a message of `kind`.
const fn arrow_for(kind: Option<MessageKind>) -> &'static str {
    match kind {
        None | Some(MessageKind::Note) => "->",
        Some(MessageKind::Async) => "->>",
        Some(MessageKind::Return) => "-->>",
    }
}

/// The diagram as js-sequence-diagrams DSL: its name as the title, its participants from left
/// to right, so they keep their order, and its messages and notes in time order. A participant
/// whose name can't stand as it is, or with a description, is declared with an alias.
pub fn write_dsl(title: &str, elements: &[El<Sequence>], messages: &[Conn<Sequence>]) -> String {
    let mut sections = Vec::new();
    let title = title.trim();
    if !title.is_empty() {
        sections.push(format!("Title: {}", escape_newlines(title)));
    }
    let ordered: Vec<&El<Sequence>> = left_to_right(elements)
        .into_iter()
        .map(|i| &elements[i])
        .collect();
    let label_of = |e: &El<Sequence>| {
        let label = e.label.trim();
        if label.is_empty() {
            "Participant".to_owned()
        } else {
            label.to_owned()
        }
    };
    let mut taken: Vec<String> = Vec::new();
    let mut refs: Vec<(&ElementId, String)> = Vec::new();
    let mut declarations = Vec::new();
    for element in &ordered {
        let label = label_of(element);
        let lower = label.to_lowercase();
        let unique = ordered
            .iter()
            .filter(|e| label_of(e).to_lowercase() == lower)
            .count()
            == 1;
        let description = shown_description(element);
        if description.is_none() && unique && usable_as_is(&label, &taken) {
            taken.push(lower);
            declarations.push(format!("participant {label}"));
            refs.push((&element.id, label));
        } else {
            let alias = unique_alias(&label, &taken);
            taken.push(alias.to_lowercase());
            let full = match description {
                Some(d) => format!("{label}\n{d}"),
                None => label,
            };
            declarations.push(format!("participant \"{} as {alias}\"", quoted(&full)));
            refs.push((&element.id, alias));
        }
    }
    if !declarations.is_empty() {
        sections.push(declarations.join("\n"));
    }
    let ref_of = |id: &ElementId| refs.iter().find(|(e, _)| *e == id).map(|(_, r)| r);
    let place_of = |id: &ElementId| ordered.iter().position(|e| e.id == *id);
    let signals: Vec<String> = messages
        .iter()
        .filter_map(|m| {
            let from = ref_of(&m.source_id)?;
            let to = ref_of(&m.target_id)?;
            let text = m
                .props
                .label
                .as_deref()
                .map_or_else(String::new, |l| escape_newlines(l.trim()));
            if m.props.is_note() {
                let on = match m.props.note_placement {
                    Some(NotePlacement::Left) => format!("left of {from}"),
                    Some(NotePlacement::Right) => format!("right of {from}"),
                    None if from == to => format!("over {from}"),
                    // The leftmost first.
                    None if place_of(&m.source_id) <= place_of(&m.target_id) => {
                        format!("over {from},{to}")
                    }
                    None => format!("over {to},{from}"),
                };
                return Some(format!("Note {on}: {text}"));
            }
            // A space after the colon even with no text, as js-sequence-diagrams needs some.
            Some(format!("{from}{}{to}: {text}", arrow_for(m.props.kind)))
        })
        .collect();
    if !signals.is_empty() {
        sections.push(signals.join("\n"));
    }
    if sections.is_empty() {
        String::new()
    } else {
        format!("{}\n", sections.join("\n\n"))
    }
}

/// A stored diagram's content as DSL, as [`write_dsl`] writes it, with `title`.
pub fn write_stored(title: &str, content: &StoredContent) -> Result<String, ContentError> {
    let (elements, messages): (Vec<El<Sequence>>, Vec<Conn<Sequence>>) = content.to_typed()?;
    Ok(write_dsl(title, &elements, &messages))
}

/// Whether `text` starts with a reserved word, followed by a space or nothing.
fn starts_reserved(text: &str) -> bool {
    let lower = text.to_lowercase();
    RESERVED.iter().any(|word| {
        lower
            .strip_prefix(word)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}
