//! Icons given to elements: images kept as Base64 data URIs, such as a C4 element's or a
//! physical one's. An SVG file's is made here, without anything in it that could run.

use crate::base64;
use crate::field_rules::NAME_MAX;

/// The longest an icon's data URI can be: room for a small image, such as one shrunk to 96
/// pixels.
pub const ICON_MAX: usize = 60_000;

/// What's wrong with `text` as an icon: that it isn't a PNG, JPEG, GIF, WebP, or SVG image as a
/// Base64 data URI, or that it's too long.
pub fn icon_problem(text: &str) -> Option<String> {
    if !is_icon(text) {
        return Some(
            "“icon” must be a PNG, JPEG, GIF, WebP, or SVG image as a Base64 data URI.".into(),
        );
    }
    (text.len() > ICON_MAX).then(|| format!("“icon” can be at most {ICON_MAX} characters."))
}

fn is_icon(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("data:image/") else {
        return false;
    };
    let Some(data) = ["png", "jpeg", "gif", "webp", "svg+xml"]
        .iter()
        .find_map(|t| rest.strip_prefix(t)?.strip_prefix(";base64,"))
    else {
        return false;
    };
    let body = data.trim_end_matches('=');
    !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/')
}

/// Whether a file called `name` is an SVG, by its extension.
pub fn is_svg_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".svg")
}

/// What to call an element with the icon in the SVG file `name`, such as "Redis cache" for
/// `redis-cache.svg`, no longer than a name can be.
pub fn label_of(name: &str) -> String {
    let stem = if is_svg_name(name) {
        &name[..name.len() - ".svg".len()]
    } else {
        name
    };
    let words: Vec<&str> = stem
        .split(|c: char| c == '-' || c == '_' || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .collect();
    let text = words.join(" ");
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return "Icon".into();
    };
    let label: String = first.to_uppercase().chain(chars).take(NAME_MAX).collect();
    label.trim_end().to_owned()
}

/// The SVG file `text` as an icon, without its scripts, its embedded pages, its event handlers,
/// and its `javascript:` links; or why it can't be one.
pub fn svg_icon(text: &str) -> Result<String, String> {
    let text = text.trim();
    if find_tag(text, 0, "<svg").is_none() || find_tag(text, 0, "</svg").is_none() {
        return Err("Drop a valid SVG file.".into());
    }
    let text = without_comments(text);
    let text = without_elements(&text, "script");
    let text = without_elements(&text, "foreignObject");
    let text = without_unsafe_attributes(&text);
    let uri = format!(
        "data:image/svg+xml;base64,{}",
        base64::encode(text.as_bytes())
    );
    if uri.len() > ICON_MAX {
        return Err("That SVG icon is too large (maximum ~45 KB).".into());
    }
    Ok(uri)
}

/// Where the tag starting with `open`, such as "<svg", is in `text` from `from`, in any case,
/// and not as the start of a longer name.
fn find_tag(text: &str, from: usize, open: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    (from..(bytes.len() + 1).saturating_sub(open.len())).find(|&i| {
        bytes[i..i + open.len()].eq_ignore_ascii_case(open.as_bytes())
            && bytes
                .get(i + open.len())
                .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
    })
}

/// A comment's quotes would otherwise be taken for an attribute's.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("<!--") {
        out.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, rest)| rest);
    }
    out + rest
}

/// `text` without its `name` elements and what's in them. One that's never closed takes the
/// rest with it.
fn without_elements(text: &str, name: &str) -> String {
    let (open, close) = (format!("<{name}"), format!("</{name}"));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(start) = find_tag(text, at, &open) {
        out.push_str(&text[at..start]);
        let tag_end = tag_end(text, start);
        at = if text[start..tag_end].ends_with("/>") {
            tag_end
        } else {
            find_tag(text, tag_end, &close).map_or(text.len(), |end| self::tag_end(text, end))
        };
    }
    out.push_str(&text[at..]);
    out
}

/// The end of the tag that starts at `start`: after its `>`, past any in its quoted values.
fn tag_end(text: &str, start: usize) -> usize {
    let mut quote = None;
    for (i, b) in text.bytes().enumerate().skip(start) {
        match (quote, b) {
            (None, b'>') => return i + 1,
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if q == b => quote = None,
            _ => {}
        }
    }
    text.len()
}

/// `text` with its tags' event handlers, such as `onload`, and `javascript:` links left out.
fn without_unsafe_attributes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(start) = text[at..].find('<').map(|i| at + i) {
        out.push_str(&text[at..start]);
        at = tag_end(text, start);
        safe_tag(&text[start..at], &mut out);
    }
    out.push_str(&text[at..]);
    out
}

/// Adds `tag` to `out` but for its unsafe attributes.
fn safe_tag(tag: &str, out: &mut String) {
    let mut rest = tag;
    // An attribute starts after a space, or straight after the one before's closing quote.
    while let Some(gap) = rest.find(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        out.push_str(&rest[..gap]);
        rest = &rest[gap..];
        if let Some(quote) = rest.chars().next().filter(|c| !c.is_whitespace()) {
            // A value's text, kept whole.
            let end = rest[1..].find(quote).map_or(rest.len(), |i| i + 2);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
        } else {
            let name_at = rest.len() - rest.trim_start().len();
            out.push_str(&rest[..name_at]);
            rest = &rest[name_at..];
        }
        while let Some(len) = unsafe_attribute(rest) {
            rest = rest[len..].trim_start();
        }
    }
    out.push_str(rest);
}

/// How long the attribute `text` starts with is, if it's one to leave out.
fn unsafe_attribute(text: &str) -> Option<usize> {
    let name_len = text.find(|c: char| c == '=' || c.is_whitespace())?;
    let name = text[..name_len].to_ascii_lowercase();
    let value = text[name_len..]
        .trim_start()
        .strip_prefix('=')?
        .trim_start();
    let start = text.len() - value.len();
    let (inside, len) = match value.chars().next()? {
        quote @ ('"' | '\'') => {
            let inside = value[1..].split(quote).next()?;
            (inside, (inside.len() + 2).min(value.len()))
        }
        _ => {
            let end = value
                .find(|c: char| c.is_whitespace() || c == '>')
                .unwrap_or(value.len());
            (&value[..end], end)
        }
    };
    let handler = name
        .strip_prefix("on")
        .is_some_and(|event| !event.is_empty() && event.chars().all(|c| c.is_ascii_alphabetic()));
    let link = matches!(name.as_str(), "href" | "xlink:href")
        && inside
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("javascript:");
    (handler || link).then_some(start + len)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The SVG an icon holds.
    fn decoded(uri: &str) -> String {
        let data = uri.strip_prefix("data:image/svg+xml;base64,").unwrap();
        String::from_utf8(base64::decode(data).unwrap()).unwrap()
    }

    #[test]
    fn an_svg_files_name_makes_a_label() {
        assert!(is_svg_name("ICON.SVG") && !is_svg_name("photo.png"));
        for (name, label) in [
            ("redis-cache.svg", "Redis cache"),
            ("my_custom__icon.SVG", "My custom icon"),
            (".svg", "Icon"),
            ("élan.svg", "Élan"),
        ] {
            assert_eq!(label_of(name), label);
        }
        assert_eq!(label_of(&"a".repeat(200)).len(), NAME_MAX);
    }

    #[test]
    fn what_could_run_is_taken_out_of_an_svg() {
        let uri = svg_icon(concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)" ONCLICK='a > b'>"#,
            "<!-- it's --><script>alert(2)</script><script href='x'/>",
            "<foreignObject><p>Hi</p></foreignObject>",
            r#"<a href="javascript:evil()"><circle r="10"/></a>"#,
            r##"<use xlink:href=" JavaScript:evil()" href="#dot"onfocus=go()/>"##,
            r#"<text font-family="on top" x="1">it onset = 1</text></svg>"#,
        ))
        .unwrap();
        assert_eq!(icon_problem(&uri), None);
        assert_eq!(
            decoded(&uri),
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" >"#,
                r#"<a ><circle r="10"/></a>"#,
                r##"<use href="#dot">"##,
                r#"<text font-family="on top" x="1">it onset = 1</text></svg>"#,
            )
        );
    }

    #[test]
    fn only_a_small_svg_can_be_an_icon() {
        assert!(svg_icon("not an svg").is_err());
        assert!(svg_icon("<svgs></svgs>").is_err());
        let huge = format!("<svg>{}</svg>", "a".repeat(ICON_MAX));
        assert!(svg_icon(&huge).unwrap_err().contains("too large"));
    }

    #[test]
    fn an_icon_is_an_image_as_a_data_uri() {
        assert_eq!(icon_problem("data:image/png;base64,AAAA"), None);
        for bad in [
            "https://x.test/i.png",
            "data:image/png;base64,",
            "data:text/html;base64,AA",
        ] {
            assert!(icon_problem(bad).unwrap().contains("data URI"), "{bad}");
        }
        let long = format!("data:image/png;base64,{}", "A".repeat(ICON_MAX));
        assert!(icon_problem(&long).unwrap().contains("at most"));
    }
}
