//! The DSL read into participants, messages, and notes, or the first problem in it.

use hiero_core::model::NAME_MAX;

use super::ARROWS;
use super::write::split_alias;
use crate::model::{DESCRIPTION_MAX, LABEL_MAX, MessageKind, NOTE_LABEL_MAX, NotePlacement};

/// Why DSL couldn't be read, and the line, from 1, where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DslError {
    pub message: String,
    pub line: Option<usize>,
    /// Whether it's a dashed arrow with a filled head, `-->` or `--`, read as an error.
    pub(super) dashed: bool,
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
pub(super) struct Actor {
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
pub(super) fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let head = text.get(..word.len())?;
    head.eq_ignore_ascii_case(word).then(|| &text[word.len()..])
}

/// Where a note goes, for its keyword's length, and its placement: unset is over, which can
/// span two participants.
pub(super) fn note_keyword(text: &str) -> Option<(usize, Option<NotePlacement>)> {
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
        // `\n` starts another line of its text.
        let label = unescape(trimmed[at + 1..].trim());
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
    Ok(parsed)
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
