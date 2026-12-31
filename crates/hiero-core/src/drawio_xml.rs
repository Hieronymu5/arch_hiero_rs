//! Low-level XML escaping and draw.io cell/style builders shared by shape exporters and `export`.

use crate::geometry::{Rect, fmt_num, round2};

/// Escapes text for XML content and attributes.
pub fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// A draw.io style: key-value pairs in order. Setting a key again keeps its place, as a
/// JavaScript object spread does.
#[derive(Debug, Clone, Default)]
pub struct Style(Vec<(&'static str, String)>);

impl Style {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(mut self, key: &'static str, value: impl ToString) -> Self {
        let value = value.to_string();
        if let Some(entry) = self.0.iter_mut().find(|(k, _)| *k == key) {
            entry.1 = value;
        } else {
            self.0.push((key, value));
        }
        self
    }

    pub fn num(self, key: &'static str, value: f64) -> Self {
        self.set(key, fmt_num(value))
    }

    pub fn build(&self) -> String {
        self.0
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(";")
    }
}

/// The geometry attributes of a rectangle.
pub fn rect_attributes(r: Rect) -> String {
    format!(
        r#"x="{}" y="{}" width="{}" height="{}""#,
        fmt_num(round2(r.x)),
        fmt_num(round2(r.y)),
        fmt_num(round2(r.width)),
        fmt_num(round2(r.height))
    )
}

/// A vertex cell. `value` is already escaped for the attribute.
pub fn cell(id: &str, value: &str, style: &str, parent: &str, geometry: &str) -> String {
    format!(
        "        <mxCell id=\"{}\" value=\"{value}\" style=\"{style}\" vertex=\"1\" parent=\"{parent}\">\n          <mxGeometry {geometry} as=\"geometry\" />\n        </mxCell>",
        escape_xml(id)
    )
}
