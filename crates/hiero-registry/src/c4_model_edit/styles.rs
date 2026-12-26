//! Edits of how a model's views are drawn.

use super::{
    Batch, Deserialize, ElementStyle, LineWeight, ModelDisplay, RelationshipStyle, StyleKey,
    display_of, with_default_element_styles, with_display, with_element_style,
    with_relationship_style,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleKind {
    Element,
    Relationship,
}

/// Sets the element or relationship style for `tag`, or removes it with `style` null.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetStyle {
    pub kind: StyleKind,
    pub tag: String,
    #[serde(default)]
    pub style: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetDisplay {
    #[serde(default)]
    pub compact: Option<bool>,
    #[serde(default)]
    pub line_weight: Option<String>,
}

impl Batch {
    pub(super) fn set_style(&mut self, op: &SetStyle) -> Result<(), String> {
        let SetStyle { kind, tag, style } = op;
        let key = StyleKey::tag(tag);
        let mut value = style.clone().unwrap_or(serde_json::Value::Null);
        if let Some(map) = value.as_object_mut() {
            map.insert("tag".to_owned(), serde_json::json!(tag));
        }
        self.ws = match kind {
            StyleKind::Element => {
                let style: Option<ElementStyle> = if value.is_null() {
                    None
                } else {
                    Some(
                        serde_json::from_value(value)
                            .map_err(|e| format!("The style isn't one Structurizr has: {e}."))?,
                    )
                };
                with_element_style(&self.ws, &key, style)
            }
            StyleKind::Relationship => {
                let style: Option<RelationshipStyle> = if value.is_null() {
                    None
                } else {
                    Some(
                        serde_json::from_value(value)
                            .map_err(|e| format!("The style isn't one Structurizr has: {e}."))?,
                    )
                };
                with_relationship_style(&self.ws, &key, style)
            }
        };
        self.messages.push(format!("Styled “{tag}”."));
        Ok(())
    }

    pub(super) fn load_default_styles(&mut self) {
        self.ws = with_default_element_styles(&self.ws);
        self.messages
            .push("Added the default styles it hadn't.".to_owned());
    }

    pub(super) fn set_display(&mut self, op: &SetDisplay) -> Result<(), String> {
        let SetDisplay {
            compact,
            line_weight,
        } = op;
        let current = display_of(&self.ws);
        let line_weight = match line_weight {
            Some(w) => LineWeight::parse(w).ok_or_else(|| {
                "line_weight must be \"thin\", \"medium\", or \"thick\".".to_owned()
            })?,
            None => current.line_weight,
        };
        self.ws = with_display(
            &self.ws,
            ModelDisplay {
                compact: compact.unwrap_or(current.compact),
                line_weight,
            },
        );
        self.messages
            .push("Set how the views are drawn.".to_owned());
        Ok(())
    }
}
