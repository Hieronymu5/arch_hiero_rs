//! Writing a workspace's styles, branding, and configuration as Structurizr DSL.

use super::{Map, Value, Writer, js_text, list, object, quote, text};

impl Writer<'_> {
    pub(super) fn styles(&mut self) {
        let styles = self
            .plan
            .workspace
            .get("views")
            .and_then(|v| v.get("configuration"))
            .and_then(|c| c.get("styles"))
            .cloned()
            .unwrap_or(Value::Null);
        let elements = list(&styles, "elements").to_vec();
        let relationships = list(&styles, "relationships").to_vec();
        if elements.is_empty() && relationships.is_empty() {
            return;
        }
        self.open("styles");
        for scheme in [None, Some("Light"), Some("Dark")] {
            let of = |s: &Value| s.get("colorScheme").and_then(Value::as_str) == scheme;
            let e: Vec<&Value> = elements.iter().filter(|s| of(s)).collect();
            let r: Vec<&Value> = relationships.iter().filter(|s| of(s)).collect();
            if e.is_empty() && r.is_empty() {
                continue;
            }
            if let Some(scheme) = scheme {
                self.open(&scheme.to_lowercase());
            }
            for s in e {
                self.style(
                    "element",
                    &object(s),
                    &[
                        "shape",
                        "icon",
                        "width",
                        "height",
                        "background",
                        "stroke",
                        "strokeWidth",
                        "color",
                        "fontSize",
                        "border",
                        "opacity",
                        "metadata",
                        "description",
                        "iconPosition",
                    ],
                );
            }
            for s in r {
                self.style(
                    "relationship",
                    &object(s),
                    &[
                        "thickness",
                        "color",
                        "style",
                        "dashed",
                        "routing",
                        "jump",
                        "fontSize",
                        "width",
                        "position",
                        "opacity",
                        "metadata",
                        "description",
                    ],
                );
            }
            if scheme.is_some() {
                self.close();
            }
        }
        self.close();
    }

    pub(super) fn style(&mut self, keyword: &str, style: &Map<String, Value>, fields: &[&str]) {
        self.open(&format!("{keyword} {}", quote(text(style, "tag"))));
        for &name in fields {
            if let Some(value) = style.get(name) {
                let written = if name == "icon" {
                    quote(&js_text(value))
                } else {
                    js_text(value)
                };
                self.line(&format!("{name} {written}"));
            }
        }
        self.properties(style.get("properties"));
        self.close();
    }

    pub(super) fn terminology(&mut self) {
        let configuration = self
            .plan
            .workspace
            .get("views")
            .and_then(|v| v.get("configuration"))
            .cloned()
            .unwrap_or(Value::Null);
        let mut terms: Vec<(String, String)> = Vec::new();
        for (term, value) in configuration
            .get("terminology")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if term == "enterprise" || term == "code" {
                self.plan.warn(&format!(
                    "The {term} term isn’t written, as the DSL no longer has it."
                ));
                continue;
            }
            let value = js_text(value);
            if !value.is_empty() {
                terms.push((term.clone(), value));
            }
        }
        let metadata = match configuration.get("metadataSymbols").and_then(Value::as_str) {
            Some("SquareBrackets") => Some("square"),
            Some("RoundBrackets") => Some("round"),
            Some("CurlyBrackets") => Some("curly"),
            Some("AngleBrackets") => Some("angle"),
            Some("DoubleAngleBrackets") => Some("double-angle"),
            Some("None") => Some("none"),
            _ => None,
        };
        if terms.is_empty() && metadata.is_none() {
            return;
        }
        self.open("terminology");
        for (term, value) in terms {
            self.line(&format!("{term} {}", quote(&value)));
        }
        if let Some(metadata) = metadata {
            self.line(&format!("metadata {metadata}"));
        }
        self.close();
    }

    pub(super) fn configuration(&mut self) {
        let configuration = self
            .plan
            .workspace
            .get("configuration")
            .cloned()
            .unwrap_or(Value::Null);
        let scope = configuration.get("scope").and_then(Value::as_str);
        let visibility = configuration.get("visibility").and_then(Value::as_str);
        let users = list(&configuration, "users").to_vec();
        if scope.is_none() && visibility.is_none() && users.is_empty() {
            return;
        }
        self.gap();
        self.open("configuration");
        if let Some(scope) = scope {
            self.line(&format!("scope {}", scope.to_lowercase()));
        }
        if let Some(visibility) = visibility {
            self.line(&format!("visibility {}", visibility.to_lowercase()));
        }
        if !users.is_empty() {
            self.open("users");
            for u in &users {
                let u = object(u);
                let role = if text(&u, "role") == "ReadWrite" {
                    "write"
                } else {
                    "read"
                };
                self.line(&format!("{} {role}", quote(text(&u, "username"))));
            }
            self.close();
        }
        self.close();
    }
}
