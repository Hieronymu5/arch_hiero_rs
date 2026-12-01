//! Structurizr DSL, and a workspace's JSON, split into the pieces a source editor colours, for
//! syntax highlighting. Every character of the text is in exactly one piece, in order, so
//! joining the pieces gives the text back. Follows the prototype's `dsl-highlight.ts`.

/// What a piece of source is, for its colour. Plain text has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Keyword,
    String,
    Comment,
    Color,
    Operator,
    /// A JSON object's key.
    Key,
    /// A JSON number, `true`, `false`, or `null`.
    Literal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub text: String,
    pub kind: Option<TokenKind>,
}

/// The words that start a DSL statement: its blocks, elements, views, styles, and their
/// properties, matched without regard to case, as the DSL reads them.
const KEYWORDS: &[&str] = &[
    "workspace",
    "extends",
    "name",
    "description",
    "properties",
    "perspectives",
    "configuration",
    "scope",
    "visibility",
    "users",
    "model",
    "enterprise",
    "group",
    "person",
    "softwaresystem",
    "container",
    "component",
    "element",
    "deploymentenvironment",
    "deploymentgroup",
    "deploymentnode",
    "infrastructurenode",
    "softwaresysteminstance",
    "containerinstance",
    "healthcheck",
    "technology",
    "tags",
    "tag",
    "url",
    "this",
    "views",
    "systemlandscape",
    "systemcontext",
    "filtered",
    "dynamic",
    "deployment",
    "custom",
    "image",
    "include",
    "exclude",
    "autolayout",
    "default",
    "animation",
    "title",
    "styles",
    "relationship",
    "theme",
    "themes",
    "branding",
    "logo",
    "font",
    "terminology",
    "shape",
    "icon",
    "width",
    "height",
    "background",
    "color",
    "colour",
    "stroke",
    "strokewidth",
    "fontsize",
    "border",
    "opacity",
    "metadata",
    "thickness",
    "style",
    "routing",
    "position",
    "dashed",
    "iconposition",
    "elementstyle",
    "relationshipstyle",
    "archetypes",
    "documentation",
    "decisions",
];

fn push(tokens: &mut Vec<Token>, text: &str, kind: Option<TokenKind>) {
    if text.is_empty() {
        return;
    }
    // Plain text runs together, so there are fewer pieces to draw.
    if kind.is_none()
        && let Some(last) = tokens.last_mut()
        && last.kind.is_none()
    {
        last.text.push_str(text);
        return;
    }
    tokens.push(Token {
        text: text.to_owned(),
        kind,
    });
}

fn is_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit()))
}

/// The word `text` starts with: up to a space, a quote, `=`, `{`, or `}`.
fn word(text: &str) -> &str {
    let end = text
        .find(|c: char| c.is_whitespace() || matches!(c, '"' | '=' | '{' | '}'))
        .unwrap_or(text.len());
    if end == 0 {
        let first = text.chars().next().map_or(0, char::len_utf8);
        &text[..first]
    } else {
        &text[..end]
    }
}

/// The quoted string `text` starts with, quotes and all, or the rest of its line if unended.
fn quoted(text: &str) -> &str {
    let mut chars = text.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if c == '"' {
            return &text[..=at];
        }
    }
    text
}

fn kind_of(piece: &str, starting: bool) -> Option<TokenKind> {
    if piece.starts_with('!') {
        Some(TokenKind::Keyword)
    } else if matches!(piece, "->" | "<-" | "-/>") {
        Some(TokenKind::Operator)
    } else if is_color(piece) {
        Some(TokenKind::Color)
    } else if starting && KEYWORDS.contains(&piece.to_lowercase().as_str()) {
        Some(TokenKind::Keyword)
    } else {
        None
    }
}

/// `text`, DSL, as the pieces its editor colours: keywords that start a statement (the first
/// word on a line, or the word after `=`) and directives; quoted strings; comments, both `//`
/// or `#` lines and `/* … */` blocks; colours; and arrows. Everything else is plain, so a name
/// that happens to be a keyword elsewhere isn't coloured as one.
pub fn highlight_dsl(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut in_block = false;
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            push(&mut tokens, "\n", None);
        }
        let mut at = 0;
        let mut starting = true;
        while at < line.len() {
            let rest = &line[at..];
            if in_block {
                let until = rest.find("*/").map_or(rest.len(), |end| end + 2);
                push(&mut tokens, &rest[..until], Some(TokenKind::Comment));
                in_block = !rest[..until].ends_with("*/");
                at += until;
                continue;
            }
            let space = rest.len() - rest.trim_start().len();
            if space > 0 {
                push(&mut tokens, &rest[..space], None);
                at += space;
                continue;
            }
            if rest.starts_with("//")
                || (starting && rest.starts_with('#') && !is_color(word(rest)))
            {
                push(&mut tokens, rest, Some(TokenKind::Comment));
                break;
            }
            if rest.starts_with("/*") {
                in_block = true;
                push(&mut tokens, "/*", Some(TokenKind::Comment));
                at += 2;
                continue;
            }
            if rest.starts_with('"') {
                let string = quoted(rest);
                push(&mut tokens, string, Some(TokenKind::String));
                at += string.len();
                starting = false;
                continue;
            }
            if rest.starts_with('=') || rest.starts_with('{') || rest.starts_with('}') {
                push(&mut tokens, &rest[..1], None);
                at += 1;
                starting = true;
                continue;
            }
            let piece = word(rest);
            // A word given a value, as in `model = softwareSystem`, is a name, whatever it is.
            let named = rest[piece.len()..].trim_start().starts_with('=');
            push(&mut tokens, piece, kind_of(piece, starting && !named));
            at += piece.len();
            starting = false;
        }
    }
    tokens
}

/// `text`, JSON, as the pieces its editor colours: keys, strings, and numbers and the words
/// `true`, `false`, and `null`.
pub fn highlight_json(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        if rest.starts_with('"') {
            let string = quoted(rest);
            let after = rest[string.len()..].trim_start();
            let kind = if after.starts_with(':') {
                TokenKind::Key
            } else {
                TokenKind::String
            };
            // An unended string runs to the end of its line.
            let string = string.split('\n').next().unwrap_or(string);
            push(&mut tokens, string, Some(kind));
            at += string.len();
            continue;
        }
        let literal = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.')))
            .unwrap_or(rest.len());
        if literal > 0 {
            let piece = &rest[..literal];
            let is_literal = matches!(piece, "true" | "false" | "null")
                || piece.starts_with(|c: char| c.is_ascii_digit() || c == '-');
            push(&mut tokens, piece, is_literal.then_some(TokenKind::Literal));
            at += literal;
            continue;
        }
        let one = rest.chars().next().map_or(1, char::len_utf8);
        push(&mut tokens, &rest[..one], None);
        at += one;
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(tokens: &[Token]) -> Vec<(&str, Option<TokenKind>)> {
        tokens
            .iter()
            .filter(|t| t.kind.is_some())
            .map(|t| (t.text.as_str(), t.kind))
            .collect()
    }

    #[test]
    fn colours_statements_strings_comments_and_arrows() {
        let text = "workspace {\n  user = person \"User\" // who\n  model = softwareSystem \"S\"\n  user -> model \"Uses\"\n  #08427b\n  # note\n  /* a\n  b */ x\n}";
        let tokens = highlight_dsl(text);
        let joined: std::string::String = tokens.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(joined, text);
        use TokenKind::*;
        assert_eq!(
            kinds(&tokens),
            [
                ("workspace", Some(Keyword)),
                ("person", Some(Keyword)),
                ("\"User\"", Some(String)),
                ("// who", Some(Comment)),
                ("softwareSystem", Some(Keyword)),
                ("\"S\"", Some(String)),
                ("->", Some(Operator)),
                ("\"Uses\"", Some(String)),
                ("#08427b", Some(Color)),
                ("# note", Some(Comment)),
                ("/*", Some(Comment)),
                (" a", Some(Comment)),
                ("  b */", Some(Comment)),
            ]
        );
    }

    #[test]
    fn colours_json_keys_strings_and_literals() {
        let text = "{\"name\": \"Shop\", \"x\": 12, \"ok\": true}";
        let tokens = highlight_json(text);
        let joined: std::string::String = tokens.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(joined, text);
        use TokenKind::*;
        assert_eq!(
            kinds(&tokens),
            [
                ("\"name\"", Some(Key)),
                ("\"Shop\"", Some(String)),
                ("\"x\"", Some(Key)),
                ("12", Some(Literal)),
                ("\"ok\"", Some(Key)),
                ("true", Some(Literal)),
            ]
        );
    }
}
