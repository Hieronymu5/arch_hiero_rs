//! Syntax-highlighting tokens shared by DSL and JSON source editors.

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
