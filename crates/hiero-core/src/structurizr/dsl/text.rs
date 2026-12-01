//! The Structurizr DSL's text, as its Java parser reads it: lines, with `\` joining a line to
//! the next and `"""` starting a text block that runs to a line ending in `"""`, then each
//! line's tokens. See Structurizr's `StructurizrDslParser.preProcessLines` and `Tokenizer`, and
//! the prototype's `dsl-text.ts`.

use std::collections::HashMap;

use base64::Engine;

/// A line of DSL, after joining, with the number of the (last) source line it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DslLine {
    pub text: String,
    pub line: usize,
}

const CONTINUATION: char = '\\';
const TEXT_BLOCK: &str = "\"\"\"";

/// Whether `line` is a `//` or `#` comment.
pub fn is_comment(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("//") || trimmed.starts_with('#')
}

/// `source`'s lines, with continued lines joined and each text block replaced by a quoted
/// `${name}`, whose text is added to `text_blocks` under that name, to be substituted later.
pub fn dsl_lines(source: &str, text_blocks: &mut HashMap<String, String>) -> Vec<DslLine> {
    let mut out = Vec::new();
    let mut buffer = String::new();
    let mut complete = true;
    let mut in_block = false;
    let mut block_indent: Option<usize> = None;
    for (index, raw) in source.split('\n').enumerate() {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let line_number = index + 1;
        if in_block {
            if raw.ends_with(TEXT_BLOCK) {
                buffer.push_str(TEXT_BLOCK);
                in_block = false;
                block_indent = None;
                complete = true;
            } else {
                let indent =
                    *block_indent.get_or_insert_with(|| raw.len() - raw.trim_start().len());
                if raw.is_empty() {
                    buffer.push('\n');
                } else {
                    buffer.push_str(raw.get(indent..).unwrap_or(""));
                    buffer.push('\n');
                }
            }
        } else if !is_comment(raw) && raw.ends_with(CONTINUATION) {
            buffer.push_str(&raw[..raw.len() - 1]);
            complete = false;
        } else if !is_comment(raw) && raw.ends_with(TEXT_BLOCK) {
            buffer.push_str(raw);
            complete = false;
            in_block = true;
        } else {
            buffer.push_str(if complete { raw } else { raw.trim_start() });
            complete = true;
        }
        if complete {
            if buffer.ends_with(TEXT_BLOCK) {
                let mut parts = buffer.split(TEXT_BLOCK);
                let before = parts.next().unwrap_or_default().to_owned();
                let block = parts.next().unwrap_or_default();
                let name = format!("__text_block_{}", text_blocks.len() + 1);
                let mut text = block.to_owned();
                text.pop();
                text_blocks.insert(name.clone(), text);
                out.push(DslLine {
                    text: format!("{before}\"${{{name}}}\""),
                    line: line_number,
                });
            } else {
                out.push(DslLine {
                    text: std::mem::take(&mut buffer),
                    line: line_number,
                });
            }
            buffer.clear();
        }
    }
    out
}

/// `line`'s tokens: split on white space, except inside double quotes, which group a token and
/// are dropped. A quote after a backslash is kept, with the backslash, until `unescape`.
pub fn tokenize(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let text: Vec<char> = line.trim().chars().collect();
    let mut started = false;
    let mut quoted = false;
    let mut token = String::new();
    for (i, &c) in text.iter().enumerate() {
        if !started {
            if c == '"' {
                quoted = true;
                started = true;
                token.clear();
            } else if !c.is_whitespace() {
                quoted = false;
                started = true;
                token = c.to_string();
            }
        } else if c == '"' && i > 0 && text[i - 1] == '\\' {
            token.push(c);
        } else if quoted && c == '"' {
            tokens.push(std::mem::take(&mut token));
            started = false;
            quoted = false;
        } else if !quoted && c.is_whitespace() {
            tokens.push(std::mem::take(&mut token));
            started = false;
        } else {
            token.push(c);
        }
    }
    if started {
        tokens.push(token);
    }
    tokens
}

/// A token as the parser uses it: `\"` as a quote, and `\n` as a line break.
pub fn unescape(token: &str) -> String {
    token.replace("\\\"", "\"").replace("\\n", "\n")
}

/// Each `${name}` in `text`, where a name is letters, digits, `-`, `_`, and `.`, replaced by
/// what `value` gives for it, or left as it is when that's `None`.
pub fn substitute(text: &str, value: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let name_len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
            .unwrap_or(after.len());
        if name_len > 0 && after[name_len..].starts_with('}') {
            let name = &after[..name_len];
            match value(name) {
                Some(v) => out.push_str(&v),
                None => out.push_str(&rest[start..start + 3 + name_len]),
            }
            rest = &after[name_len + 1..];
        } else {
            out.push_str("${");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The PlantUML server's encoding of compressed text, a base 64 of its own.
pub fn plant_uml_base64(bytes: &[u8]) -> String {
    let digit = |b: u8| -> char {
        match b {
            0..=9 => char::from(48 + b),
            10..=35 => char::from(55 + b),
            36..=61 => char::from(61 + b),
            62 => '-',
            _ => '_',
        }
    };
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let (b1, b2, b3) = (
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        );
        out.push(digit(b1 >> 2));
        out.push(digit(((b1 & 0x3) << 4) | (b2 >> 4)));
        out.push(digit(((b2 & 0xf) << 2) | (b3 >> 6)));
        out.push(digit(b3 & 0x3f));
    }
    out
}

/// `data` as raw DEFLATE (RFC 1951) in stored blocks, which every inflater reads, as the
/// prototype packs it.
pub fn deflate_raw_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 5 * (data.len() / 65535 + 1));
    let chunks: Vec<&[u8]> = if data.is_empty() {
        vec![&[]]
    } else {
        data.chunks(65535).collect()
    };
    let last = chunks.len() - 1;
    for (i, chunk) in chunks.into_iter().enumerate() {
        out.push(u8::from(i == last));
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out
}

/// `data` in the zlib format: a header, its raw DEFLATE `deflated`, and an Adler-32 checksum.
pub fn zlib(deflated: &[u8], data: &[u8]) -> Vec<u8> {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    let mut out = Vec::with_capacity(deflated.len() + 6);
    out.extend_from_slice(&[0x78, 0x01]);
    out.extend_from_slice(deflated);
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

/// `bytes` in standard Base64.
pub fn to_base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_join_and_text_blocks_are_named() {
        let mut blocks = HashMap::new();
        let lines = dsl_lines(
            "a \\\n  b\nx = \"\"\"\n    one\n      two\n    \"\"\"\n// c \\\nend",
            &mut blocks,
        );
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            texts,
            ["a b", "x = \"${__text_block_1}\"", "// c \\", "end"]
        );
        assert_eq!(lines[1].line, 6);
        assert_eq!(blocks["__text_block_1"], "one\n  two");
    }

    #[test]
    fn tokens_split_on_spaces_except_in_quotes() {
        assert_eq!(
            tokenize(r#"  a = person "The \"User\"" "" x{ "#),
            ["a", "=", "person", r#"The \"User\""#, "", "x{"]
        );
        assert_eq!(unescape(r#"say \"hi\"\nthen"#), "say \"hi\"\nthen");
    }

    #[test]
    fn names_are_substituted() {
        let mut values = |name: &str| (name == "a.b").then(|| "X".to_owned());
        assert_eq!(substitute("${a.b}-${c}-${}-$", &mut values), "X-${c}-${}-$");
    }

    #[test]
    fn stored_deflate_and_zlib_read_back() {
        use std::io::Read;
        let data = b"Bob -> Alice : hello";
        let packed = zlib(&deflate_raw_stored(data), data);
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(&packed[..])
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(out, data);
        assert_eq!(plant_uml_base64(&[0, 0, 0]), "0000");
    }
}
