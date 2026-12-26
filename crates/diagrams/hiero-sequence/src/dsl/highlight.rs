//! The DSL split into coloured pieces, for its editor.

use hiero_core::highlight::{Token, TokenKind};

use super::ARROWS;
use super::parse::{note_keyword, strip_word};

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
