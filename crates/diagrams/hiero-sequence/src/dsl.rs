//! A sequence diagram as text, in the DSL of bramp's js-sequence-diagrams
//! (<https://bramp.github.io/js-sequence-diagrams/>): written from the diagram, read back into
//! it, and split into coloured pieces for its editor. Follows the prototype's `sequence-dsl.ts`.
//!
//! ```text
//! Title: Order Flow
//!
//! participant User
//! participant "Orders\nKeeps the orders as Orders"
//!
//! User->Orders: Place order
//! Orders-->>User: Receipt
//! Note over User,Orders: Paid
//! ```
//!
//! `->` is a call, `->>` an asynchronous message, and `-->>` a return. Notes are `Note left of`,
//! `Note right of`, or `Note over` one participant or two, and the ones between.

use hiero_core::engine::{Conn, El, Engine};
use hiero_core::model::{ConnectionId, Element, ElementId, NAME_MAX};
use hiero_core::stored::{ContentError, StoredContent};
use hiero_core::structurizr::dsl::highlight::{Token, TokenKind};

use crate::model::{
    DESCRIPTION_MAX, LABEL_MAX, MessageKind, NOTE_LABEL_MAX, NotePlacement, Sequence, SequenceKind,
    SequenceMessage, SequenceProps,
};
use crate::rules::left_to_right;
use crate::timeline::{TOP, shown_description};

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
/// The arrows, longest first, so each is read whole.
const ARROWS: [&str; 6] = ["-->>", "->>", "-->", "->", "--", "-"];

/// Whether `text` starts with a reserved word, followed by a space or nothing.
fn starts_reserved(text: &str) -> bool {
    let lower = text.to_lowercase();
    RESERVED.iter().any(|word| {
        lower
            .strip_prefix(word)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}

/// `text` split at a final ` as <alias>`, as js-sequence-diagrams reads a participant's name:
/// what's before it, trimmed, and the alias.
fn split_alias(text: &str) -> Option<(&str, &str)> {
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
fn quoted(text: &str) -> String {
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

/// Why DSL couldn't be read, and the line, from 1, where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DslError {
    pub message: String,
    pub line: Option<usize>,
    /// Whether it's a dashed arrow with a filled head, `-->` or `--`, read as an error.
    dashed: bool,
}

impl DslError {
    /// An error that's on no line, such as a file that can't be read.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: None,
            dashed: false,
        }
    }

    fn at(line: usize, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: Some(line),
            dashed: false,
        }
    }
}

impl std::fmt::Display for DslError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// How a dashed arrow with a filled head, `-->` or `--`, which this app's sequence diagrams
/// don't draw, is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashedFilled {
    /// As a return, `-->>`, as for a file opened.
    Convert,
    /// As an error on its line, as for what's typed.
    Error,
}

/// A participant read from DSL: the name it's referred to by, and what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedParticipant {
    pub key: String,
    pub label: String,
    pub description: Option<String>,
}

/// A message or note read from DSL, and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMessage {
    pub source: String,
    pub target: String,
    pub kind: Option<MessageKind>,
    /// Where a note is beside its participant: unset is over it.
    pub placement: Option<NotePlacement>,
    pub label: Option<String>,
    pub line: usize,
}

/// What DSL holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedDsl {
    pub title: Option<String>,
    pub participants: Vec<ParsedParticipant>,
    pub messages: Vec<ParsedMessage>,
    /// How many dashed arrows with a filled head were read as returns.
    pub converted_dashed: usize,
    /// What couldn't be kept as it was written, such as a message's lines, each a sentence.
    pub left_out: Vec<String>,
}

/// `\n` as a new line, and any other character after `\` as itself.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(next) = chars.next()
        {
            out.push(if next == 'n' { '\n' } else { next });
        } else {
            out.push(c);
        }
    }
    out
}

/// `line` up to a `#` outside quotes, which starts a comment.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' && quoted {
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
        } else if c == '#' && !quoted {
            return &line[..i];
        }
    }
    line
}

/// A participant's shown name split into its name, the first line, and its description, the
/// rest.
fn split_lines(display: &str) -> (String, Option<String>) {
    let (first, rest) = display.split_once('\n').unwrap_or((display, ""));
    let label = first.trim();
    let label = if label.is_empty() {
        "Participant"
    } else {
        label
    };
    let rest = rest.trim();
    (
        label.to_owned(),
        (!rest.is_empty()).then(|| rest.to_owned()),
    )
}

/// A participant's name read from `text` at byte `from`.
struct Actor {
    value: String,
    quoted: bool,
    /// The byte after it.
    end: usize,
}

/// Reads a participant's name from `text` at byte `from`: in quotes, or up to one of
/// `delimiters`.
fn read_actor(
    text: &str,
    from: usize,
    delimiters: &[char],
    line: usize,
) -> Result<Actor, DslError> {
    let expected = || DslError::at(line, format!("Expected a participant name at line {line}."));
    let rest = &text[from..];
    let start = from + (rest.len() - rest.trim_start_matches([' ', '\t']).len());
    if start >= text.len() {
        return Err(expected());
    }
    if text[start..].starts_with('"') {
        let mut inner = String::new();
        let mut chars = text[start + 1..].char_indices();
        while let Some((i, c)) = chars.next() {
            if c == '\\' {
                inner.push(c);
                if let Some((_, next)) = chars.next() {
                    inner.push(next);
                }
            } else if c == '"' {
                return Ok(Actor {
                    value: unescape(&inner),
                    quoted: true,
                    end: start + 1 + i + 1,
                });
            } else {
                inner.push(c);
            }
        }
        return Err(DslError::at(
            line,
            format!("Unclosed quote in participant name at line {line}."),
        ));
    }
    let end = text[start..]
        .find(delimiters)
        .map_or(text.len(), |i| start + i);
    let raw = text[start..end].trim();
    if raw.is_empty() {
        return Err(expected());
    }
    Ok(Actor {
        value: unescape(raw),
        quoted: false,
        end,
    })
}

/// The byte of the first character at or after `from` that isn't a space or tab.
fn skip_spaces(text: &str, from: usize) -> usize {
    from + (text[from..].len() - text[from..].trim_start_matches([' ', '\t']).len())
}

/// `text` without its first `word.len()` bytes, if it starts with `word`, ignoring case.
fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let head = text.get(..word.len())?;
    head.eq_ignore_ascii_case(word).then(|| &text[word.len()..])
}

/// Where a note goes, for its keyword's length, and its placement: unset is over, which can
/// span two participants.
fn note_keyword(text: &str) -> Option<(usize, Option<NotePlacement>)> {
    let rest = strip_word(text, "note")?;
    let after_note = rest.trim_start();
    if after_note.len() == rest.len() {
        return None;
    }
    let skipped = text.len() - after_note.len();
    let side = |word: &str| -> Option<usize> {
        let rest = strip_word(after_note, word)?;
        let after = rest.trim_start();
        if after.len() == rest.len() {
            return None;
        }
        let of = strip_word(after, "of")?;
        Some(text.len() - of.len())
    };
    if let Some(end) = side("left") {
        return Some((end, Some(NotePlacement::Left)));
    }
    if let Some(end) = side("right") {
        return Some((end, Some(NotePlacement::Right)));
    }
    strip_word(after_note, "over").map(|_| (skipped + 4, None))
}

/// Reads js-sequence-diagrams DSL: its title, participants, and messages and notes, in order.
/// `dashed` says how `-->` and `--` are read.
pub fn parse_dsl(text: &str, dashed: DashedFilled) -> Result<ParsedDsl, DslError> {
    let mut parsed = ParsedDsl::default();
    let mut joined = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // `Title: ...` or `title ...`.
        if let Some(rest) = strip_word(trimmed, "title") {
            let after = rest.trim_start();
            let value = if let Some(v) = after.strip_prefix(':') {
                Some(v)
            } else if after.len() < rest.len() {
                Some(after)
            } else {
                None
            };
            if let Some(value) = value {
                let value = unescape(value.trim()).replace(['\r', '\n'], " ");
                let value = value.trim();
                if value.chars().count() > NAME_MAX {
                    return Err(DslError::at(
                        line,
                        format!("Title on line {line} can be at most {NAME_MAX} characters."),
                    ));
                }
                parsed.title = (!value.is_empty()).then(|| value.to_owned());
                continue;
            }
        }
        // `participant ...`.
        if let Some(rest) = strip_word(trimmed, "participant")
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            let body = strip_comment(rest).trim();
            if body.is_empty() {
                return Err(DslError::at(
                    line,
                    format!("Expected a participant name after \"participant\" at line {line}."),
                ));
            }
            let first = read_actor(body, 0, &['#'], line)?;
            let after = body[first.end..].trim();
            let unexpected = || {
                DslError::at(
                    line,
                    format!("Unexpected text after participant at line {line}."),
                )
            };
            if first.quoted && !after.is_empty() {
                let alias = strip_word(after, "as")
                    .filter(|a| a.starts_with(char::is_whitespace))
                    .map(str::trim)
                    .filter(|a| !a.is_empty() && !a.contains(char::is_whitespace))
                    .ok_or_else(unexpected)?;
                ensure(&mut parsed, alias, line, Some(&first.value))?;
            } else if !after.is_empty() {
                return Err(unexpected());
            } else {
                let (display, key) =
                    split_alias(&first.value).unwrap_or((&first.value, &first.value));
                let (display, key) = (display.to_owned(), key.to_owned());
                ensure(&mut parsed, &key, line, Some(&display))?;
            }
            continue;
        }
        // `Note left of A: text`, `Note right of A: text`, or `Note over A[,B]: text`.
        if let Some((keyword_end, placement)) = note_keyword(trimmed)
            && trimmed[keyword_end..].starts_with(char::is_whitespace)
        {
            let rest = &trimmed[keyword_end..];
            let first = read_actor(rest, 0, &[',', ':', '#'], line)?;
            let mut at = skip_spaces(rest, first.end);
            let mut second = None;
            if rest[at..].starts_with(',') {
                if placement.is_some() {
                    return Err(DslError::at(
                        line,
                        format!("Only \"Note over\" can span two participants at line {line}."),
                    ));
                }
                let next = read_actor(rest, at + 1, &[':', '#'], line)?;
                at = skip_spaces(rest, next.end);
                second = Some(next.value);
            }
            if !rest[at..].starts_with(':') {
                return Err(DslError::at(
                    line,
                    format!("Expected \":\" and note text at line {line}."),
                ));
            }
            let label = unescape(rest[at + 1..].trim());
            let label = label.trim();
            if label.chars().count() > NOTE_LABEL_MAX {
                return Err(DslError::at(
                    line,
                    format!("Note text on line {line} can be at most {NOTE_LABEL_MAX} characters."),
                ));
            }
            let source = ensure(&mut parsed, &first.value, line, None)?;
            let target = match second {
                Some(second) => ensure(&mut parsed, &second, line, None)?,
                None => source.clone(),
            };
            parsed.messages.push(ParsedMessage {
                source,
                target,
                kind: Some(MessageKind::Note),
                placement,
                label: (!label.is_empty()).then(|| label.to_owned()),
                line,
            });
            continue;
        }
        // `<from> <arrow> <to>: <text>`.
        if strip_comment(trimmed).trim().is_empty() {
            continue;
        }
        let source = read_actor(trimmed, 0, &['-', ':', ',', '#'], line)?;
        let mut at = skip_spaces(trimmed, source.end);
        let Some(arrow) = ARROWS.iter().find(|a| trimmed[at..].starts_with(*a)) else {
            return Err(DslError::at(
                line,
                format!(
                    "Couldn’t read line {line}: expected a participant, Note, Title, or message arrow."
                ),
            ));
        };
        if matches!(*arrow, "-->" | "--") {
            if dashed == DashedFilled::Error {
                return Err(DslError {
                    dashed: true,
                    ..DslError::at(
                        line,
                        format!(
                            "Dashed arrows with a filled head ({arrow}) aren’t supported at line {line}; use -->> for a return or -> for a call."
                        ),
                    )
                });
            }
            parsed.converted_dashed += 1;
        }
        at += arrow.len();
        let target = read_actor(trimmed, at, &[':', '#'], line)?;
        at = skip_spaces(trimmed, target.end);
        if !trimmed[at..].starts_with(':') {
            return Err(DslError::at(
                line,
                format!("Expected \":\" after target participant at line {line}."),
            ));
        }
        let mut label = unescape(trimmed[at + 1..].trim());
        // A message has one line here: its lines are joined.
        if label.contains('\n') {
            label = label.lines().map(str::trim).collect::<Vec<_>>().join(" ");
            joined.push(line);
        }
        if label.chars().count() > LABEL_MAX {
            return Err(DslError::at(
                line,
                format!("Message text on line {line} can be at most {LABEL_MAX} characters."),
            ));
        }
        let source = ensure(&mut parsed, &source.value, line, None)?;
        let target = ensure(&mut parsed, &target.value, line, None)?;
        let kind = match *arrow {
            "->>" => Some(MessageKind::Async),
            "-->>" | "-->" | "--" => Some(MessageKind::Return),
            _ => None,
        };
        parsed.messages.push(ParsedMessage {
            source,
            target,
            kind,
            placement: None,
            label: (!label.is_empty()).then_some(label),
            line,
        });
    }
    if !joined.is_empty() {
        parsed.left_out.push(format!(
            "The lines of {} were joined, as a message has one line ({}).",
            if joined.len() == 1 {
                "a message".to_owned()
            } else {
                format!("{} messages", joined.len())
            },
            lines_text(&joined)
        ));
    }
    Ok(parsed)
}

/// Such as "line 3" or "lines 3, 5".
fn lines_text(lines: &[usize]) -> String {
    let list: Vec<String> = lines.iter().map(ToString::to_string).collect();
    if lines.len() == 1 {
        format!("line {}", list[0])
    } else {
        format!("lines {}", list.join(", "))
    }
}

/// The participant referred to as `key`, added if it's new, and named `display` when given.
/// Returns its key.
fn ensure(
    parsed: &mut ParsedDsl,
    key: &str,
    line: usize,
    display: Option<&str>,
) -> Result<String, DslError> {
    let key = key.trim();
    if key.is_empty() {
        return Err(DslError::at(
            line,
            format!("Expected a participant name at line {line}."),
        ));
    }
    if let Some(existing) = parsed.participants.iter_mut().find(|p| p.key == key) {
        if let Some(display) = display {
            (existing.label, existing.description) = split_lines(display);
        }
        return Ok(key.to_owned());
    }
    let (label, description) = split_lines(display.unwrap_or(key));
    if label.chars().count() > NAME_MAX {
        return Err(DslError::at(
            line,
            format!("Participant name on line {line} can be at most {NAME_MAX} characters."),
        ));
    }
    if description
        .as_ref()
        .is_some_and(|d| d.chars().count() > DESCRIPTION_MAX)
    {
        return Err(DslError::at(
            line,
            format!(
                "Participant description on line {line} can be at most {DESCRIPTION_MAX} characters."
            ),
        ));
    }
    parsed.participants.push(ParsedParticipant {
        key: key.to_owned(),
        label,
        description,
    });
    Ok(key.to_owned())
}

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

/// Adds `part` to `tokens`, joined to the last piece when it's coloured the same.
fn push_token(tokens: &mut Vec<Token>, part: &str, kind: Option<TokenKind>) {
    if part.is_empty() {
        return;
    }
    match tokens.last_mut() {
        Some(last) if last.kind == kind => last.text.push_str(part),
        _ => tokens.push(Token {
            text: part.to_owned(),
            kind,
        }),
    }
}

/// Colours the part of a line before its text: names, quoted or not, `as`, the arrows, and a
/// comment.
fn highlight_header(tokens: &mut Vec<Token>, segment: &str) {
    let mut i = 0;
    while i < segment.len() {
        let rest = &segment[i..];
        if rest.starts_with('"') {
            let mut end = segment.len();
            let mut chars = rest.char_indices().skip(1);
            while let Some((j, c)) = chars.next() {
                if c == '\\' {
                    chars.next();
                } else if c == '"' {
                    end = i + j + 1;
                    break;
                }
            }
            push_token(tokens, &segment[i..end], Some(TokenKind::String));
            i = end;
            continue;
        }
        if rest.starts_with('#') {
            push_token(tokens, rest, Some(TokenKind::Comment));
            return;
        }
        if let Some(arrow) = ARROWS.iter().find(|a| rest.starts_with(*a)) {
            push_token(tokens, arrow, Some(TokenKind::Operator));
            i += arrow.len();
            continue;
        }
        let after_space = segment[..i]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        if after_space
            && let Some(after) = strip_word(rest, "as")
            && (after.is_empty() || after.starts_with(char::is_whitespace))
        {
            push_token(tokens, &rest[..2], Some(TokenKind::Keyword));
            i += 2;
            continue;
        }
        let c = rest.chars().next().expect("within the segment");
        push_token(tokens, &rest[..c.len_utf8()], None);
        i += c.len_utf8();
    }
}

/// Colours the rest of a line after its header, from a `:` on: the `:` and the text.
fn highlight_text(tokens: &mut Vec<Token>, line: &str, colon: Option<usize>) {
    match colon {
        Some(colon) => {
            highlight_header(tokens, &line[..colon]);
            push_token(tokens, ":", Some(TokenKind::Operator));
            push_token(tokens, &line[colon + 1..], Some(TokenKind::String));
        }
        None => highlight_header(tokens, line),
    }
}

/// `text` split into pieces to colour, which together are the whole of it.
pub fn highlight(text: &str) -> Vec<Token> {
    let mut tokens: Vec<Token> = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            push_token(&mut tokens, "\n", None);
        }
        let body = line.trim_start_matches([' ', '\t']);
        push_token(&mut tokens, &line[..line.len() - body.len()], None);
        if body.is_empty() {
            continue;
        }
        if body.starts_with('#') {
            push_token(&mut tokens, body, Some(TokenKind::Comment));
            continue;
        }
        if let Some(rest) = strip_word(body, "title") {
            let after = rest.trim_start();
            let colon = usize::from(after.starts_with(':'));
            let gap = rest.len() - after.len() + colon;
            push_token(&mut tokens, &body[..5], Some(TokenKind::Keyword));
            push_token(&mut tokens, &rest[..gap], None);
            push_token(&mut tokens, &rest[gap..], Some(TokenKind::String));
            continue;
        }
        if let Some(rest) = strip_word(body, "participant") {
            push_token(&mut tokens, &body[..11], Some(TokenKind::Keyword));
            highlight_header(&mut tokens, rest);
            continue;
        }
        if let Some((end, _)) = note_keyword(body) {
            push_token(&mut tokens, &body[..end], Some(TokenKind::Keyword));
            let rest = &body[end..];
            highlight_text(&mut tokens, rest, rest.find(':'));
            continue;
        }
        // A message, or anything else: the first `:` outside quotes, before a comment, starts
        // its text.
        let mut quoted = false;
        let mut escaped = false;
        let mut colon = None;
        for (i, c) in body.char_indices() {
            if escaped {
                escaped = false;
            } else if c == '\\' && quoted {
                escaped = true;
            } else if c == '"' {
                quoted = !quoted;
            } else if c == ':' && !quoted {
                colon = Some(i);
                break;
            } else if c == '#' && !quoted {
                break;
            }
        }
        highlight_text(&mut tokens, body, colon);
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ComponentType;
    use hiero_core::model::Connection;

    fn participant(id: &str, kind: SequenceKind, label: &str, x: f64) -> El<Sequence> {
        Element {
            id: ElementId(id.into()),
            kind,
            label: label.into(),
            description: None,
            parent_id: None,
            sub_diagram_id: None,
            tags: Vec::new(),
            props: SequenceProps::default(),
            width: None,
            height: None,
            x,
            y: TOP,
        }
    }

    fn message(
        from: &str,
        to: &str,
        kind: Option<MessageKind>,
        label: Option<&str>,
    ) -> Conn<Sequence> {
        Connection {
            id: ConnectionId(format!("{from}-{to}")),
            source_id: ElementId(from.into()),
            target_id: ElementId(to.into()),
            tags: Vec::new(),
            props: SequenceMessage {
                kind,
                note_placement: None,
                label: label.map(Into::into),
            },
        }
    }

    fn note(from: &str, to: &str, placement: Option<NotePlacement>, label: &str) -> Conn<Sequence> {
        Connection {
            id: ConnectionId(format!("note-{from}-{to}")),
            props: SequenceMessage::note(placement, Some(label.into())),
            ..message(from, to, None, None)
        }
    }

    #[test]
    fn writes_the_title_participants_from_left_to_right_and_messages() {
        let mut db = participant("db", SequenceKind::Component, "Orders DB", 520.0);
        db.props.component_type = Some(ComponentType::Database);
        let elements = [
            participant("app", SequenceKind::Application, "Application", 260.0),
            participant("user", SequenceKind::Actor, "User", 40.0),
            db,
        ];
        let messages = [
            message("user", "app", None, Some("Place order")),
            message("app", "app", None, Some("Validate")),
            message("app", "db", Some(MessageKind::Async), Some("Store event")),
            message("app", "user", Some(MessageKind::Return), Some("Receipt")),
            note("user", "user", Some(NotePlacement::Left), "Waits"),
            note("db", "user", None, "All\ndone"),
            note("app", "app", None, "Busy"),
            note("db", "db", Some(NotePlacement::Right), "Stored"),
        ];
        assert_eq!(
            write_dsl("Order Flow", &elements, &messages),
            [
                "Title: Order Flow",
                "",
                "participant User",
                "participant Application",
                "participant Orders DB",
                "",
                "User->Application: Place order",
                "Application->Application: Validate",
                "Application->>Orders DB: Store event",
                "Application-->>User: Receipt",
                "Note left of User: Waits",
                "Note over User,Orders DB: All\\ndone",
                "Note over Application: Busy",
                "Note right of Orders DB: Stored",
                "",
            ]
            .join("\n")
        );
    }

    #[test]
    fn aliases_names_that_cant_stand_as_they_are() {
        let mut worker = participant("c", SequenceKind::Application, "Worker", 480.0);
        worker.description = Some("Runs jobs".into());
        let mut db = participant("d", SequenceKind::Component, "Note taker", 700.0);
        db.props.component_type = Some(ComponentType::Database);
        db.description = Some("Unseen on figures".into());
        let elements = [
            participant("a", SequenceKind::Application, "Order-Service", 40.0),
            participant("b", SequenceKind::Application, "Order-Service", 260.0),
            worker,
            db,
            participant("e", SequenceKind::Actor, "Service \"A\"", 920.0),
        ];
        let messages = [
            message("a", "b", None, Some("Forward")),
            message("c", "d", None, Some("Store")),
            message("e", "a", None, None),
        ];
        assert_eq!(
            write_dsl("", &elements, &messages),
            [
                "participant \"Order-Service as Order_Service\"",
                "participant \"Order-Service as Order_Service_2\"",
                "participant \"Worker\\nRuns jobs as Worker\"",
                "participant \"Note taker as Note_taker\"",
                "participant \"Service 'A' as Service_A\"",
                "",
                "Order_Service->Order_Service_2: Forward",
                "Worker->Note_taker: Store",
                "Service_A->Order_Service: ",
                "",
            ]
            .join("\n")
        );
    }

    #[test]
    fn leaves_out_messages_to_no_one_and_names_ending_in_an_alias() {
        let elements = [
            participant("1", SequenceKind::Actor, "Act as Client", 40.0),
            participant("2", SequenceKind::Application, "API: v1", 260.0),
        ];
        let messages = [message("1", "missing", None, Some("Drop"))];
        assert_eq!(
            write_dsl("Check", &elements, &messages),
            [
                "Title: Check",
                "",
                "participant \"Act as Client as Act_as_Client\"",
                "participant \"API: v1 as API_v1\"",
                "",
            ]
            .join("\n")
        );
    }

    #[test]
    fn reads_titles_participants_messages_and_comments() {
        let text = [
            "# Comment before title",
            "Title: Order Flow",
            "participant \"Web App\\nReact UI as Web\"",
            "participant \"API\" as API # trailing comment",
            "Web->API: Create order #1",
            "API->>Worker: Enqueue",
            "API-->Web: Ack",
            "Worker--API: Internal",
            "Note over Web,API: Shared\\nNote",
            "Web->API: Two\\nlines",
        ]
        .join("\n");
        let parsed = parse_dsl(&text, DashedFilled::Convert).unwrap();
        assert_eq!(parsed.title.as_deref(), Some("Order Flow"));
        assert_eq!(parsed.converted_dashed, 2);
        let p = |key: &str, label: &str, description: Option<&str>| ParsedParticipant {
            key: key.into(),
            label: label.into(),
            description: description.map(Into::into),
        };
        assert_eq!(
            parsed.participants,
            [
                p("Web", "Web App", Some("React UI")),
                p("API", "API", None),
                p("Worker", "Worker", None),
            ]
        );
        let m = |source: &str, target: &str, kind, label: &str, line| ParsedMessage {
            source: source.into(),
            target: target.into(),
            kind,
            placement: None,
            label: Some(label.into()),
            line,
        };
        assert_eq!(
            parsed.messages,
            [
                m("Web", "API", None, "Create order #1", 5),
                m("API", "Worker", Some(MessageKind::Async), "Enqueue", 6),
                m("API", "Web", Some(MessageKind::Return), "Ack", 7),
                m("Worker", "API", Some(MessageKind::Return), "Internal", 8),
                m("Web", "API", Some(MessageKind::Note), "Shared\nNote", 9),
                m("Web", "API", None, "Two lines", 10),
            ]
        );
        assert_eq!(
            parsed.left_out,
            ["The lines of a message were joined, as a message has one line (line 10)."]
        );
        let beside = parse_dsl("Note right of A: Hi\nNote left of B:", DashedFilled::Error)
            .unwrap()
            .messages;
        assert_eq!(beside[0].placement, Some(NotePlacement::Right));
        assert_eq!(
            (beside[0].source.as_str(), beside[0].target.as_str()),
            ("A", "A")
        );
        assert_eq!(beside[1].placement, Some(NotePlacement::Left));
        assert_eq!(beside[1].label, None);
    }

    #[test]
    fn what_it_writes_reads_back() {
        let mut worker = participant("w", SequenceKind::Application, "Order-Service", 260.0);
        worker.description = Some("Takes orders".into());
        let elements = [participant("u", SequenceKind::Actor, "User", 40.0), worker];
        let messages = [
            message("u", "w", None, Some("Order: 2 cakes")),
            message("w", "u", Some(MessageKind::Return), None),
            note("w", "u", None, "Two\nlines"),
        ];
        let parsed = parse_dsl(
            &write_dsl("Flow", &elements, &messages),
            DashedFilled::Error,
        )
        .unwrap();
        assert_eq!(parsed.title.as_deref(), Some("Flow"));
        assert_eq!(parsed.participants[1].label, "Order-Service");
        assert_eq!(
            parsed.participants[1].description.as_deref(),
            Some("Takes orders")
        );
        assert_eq!(parsed.messages[0].label.as_deref(), Some("Order: 2 cakes"));
        assert_eq!(parsed.messages[1].kind, Some(MessageKind::Return));
        assert_eq!(parsed.messages[1].label, None);
        let over = &parsed.messages[2];
        assert_eq!(over.kind, Some(MessageKind::Note));
        assert_eq!(
            (over.source.as_str(), over.target.as_str()),
            ("User", "Order_Service")
        );
        assert_eq!(over.label.as_deref(), Some("Two\nlines"));
    }

    #[test]
    fn marks_dashed_arrows_with_a_filled_head_as_errors_when_typed() {
        let text = "participant User\nparticipant App\nUser->\nUser-->App: Done";
        let error = parse_dsl(text, DashedFilled::Error).unwrap_err();
        assert_eq!(error.line, Some(3));
        let live = find_dashed_filled(text).unwrap();
        assert_eq!(live.line, Some(4));
        assert!(
            live.message
                .contains("Dashed arrows with a filled head (-->)")
        );
        assert!(live.message.contains("at line 4;"));
        assert_eq!(find_dashed_filled("User-->>App: Done"), None);
    }

    #[test]
    fn says_where_it_cant_be_read() {
        let error = |text: &str| parse_dsl(text, DashedFilled::Convert).unwrap_err();
        assert_eq!(error("A->B: ok\nA B").line, Some(2));
        assert!(error("participant \"A").message.contains("Unclosed quote"));
        assert!(
            error("Note left of A,B: x")
                .message
                .contains("Only \"Note over\"")
        );
        assert!(error("A->B").message.contains("Expected \":\""));
        assert!(
            error(&format!("A->B: {}", "x".repeat(101)))
                .message
                .contains("at most 100")
        );
    }

    #[test]
    fn keeps_matching_participants_and_adds_applications() {
        let mut eng = crate::test_engine();
        let user = eng.elements()[0].id.clone();
        eng.replace(&user, |mut e| {
            e.props.color = Some(crate::model::ParticipantColor::Green);
            e
        });
        let parsed = parse_dsl(
            "Title: Flow\nUser->Application: Hello\nApplication->Billing: Charge\nBilling-->>User: Paid",
            DashedFilled::Error,
        )
        .unwrap();
        apply(&mut eng, &parsed);
        let elements = eng.elements();
        let names: Vec<_> = left_to_right(elements)
            .into_iter()
            .map(|i| (elements[i].label.as_str(), elements[i].kind))
            .collect();
        assert_eq!(
            names,
            [
                ("User", SequenceKind::Actor),
                ("Application", SequenceKind::Application),
                ("Billing", SequenceKind::Application),
            ]
        );
        assert_eq!(elements[0].id, user);
        assert_eq!(
            elements[0].props.color,
            Some(crate::model::ParticipantColor::Green)
        );
        assert_eq!(eng.connections().len(), 3);
        assert_eq!(eng.connections()[2].props.kind, Some(MessageKind::Return));
        // In a row, one after another.
        let xs: Vec<f64> = left_to_right(elements)
            .into_iter()
            .map(|i| elements[i].x)
            .collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn every_character_is_in_a_highlighted_piece() {
        let sample = "Title: Demo\n# comment\nparticipant \"User\" as U\nU->>App: Line 1\\nLine 2\nNote over U: Note\n  App-->>U: ok # not a comment\n";
        let tokens = highlight(sample);
        assert_eq!(
            tokens.iter().map(|t| t.text.as_str()).collect::<String>(),
            sample
        );
        let has = |kind, text: &str| {
            tokens
                .iter()
                .any(|t| t.kind == Some(kind) && t.text == text)
        };
        assert!(has(TokenKind::Keyword, "Title"));
        assert!(has(TokenKind::Keyword, "as"));
        assert!(has(TokenKind::Keyword, "Note over"));
        assert!(has(TokenKind::Comment, "# comment"));
        assert!(has(TokenKind::Operator, "->>"));
        assert!(has(TokenKind::String, "\"User\""));
    }
}
