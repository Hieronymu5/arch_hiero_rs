//! Words for messages and buttons, with their articles, plurals, and capitals.

/// A word in its singular and plural, in lower case, such as "arrow" and "arrows".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Noun {
    pub one: &'static str,
    pub many: &'static str,
}

impl Noun {
    pub const fn new(one: &'static str, many: &'static str) -> Self {
        Self { one, many }
    }

    /// The singular after "a" or "an", such as "an arrow".
    pub fn with_article(self) -> String {
        let an = self.one.starts_with(['a', 'e', 'i', 'o', 'u']);
        format!("{} {}", if an { "an" } else { "a" }, self.one)
    }

    /// The singular after "A" or "An", to start a sentence, such as "An arrow".
    pub fn with_capital_article(self) -> String {
        capitalized(&self.with_article())
    }

    /// The singular with a capital, such as "Arrow", to start a sentence or a button.
    pub fn one_capitalized(self) -> String {
        capitalized(self.one)
    }

    /// The plural with a capital, such as "Arrows", for a heading.
    pub fn many_capitalized(self) -> String {
        capitalized(self.many)
    }
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}
