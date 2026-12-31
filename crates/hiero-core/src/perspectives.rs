//! Perspectives: views of an element from one angle, such as "Security", each with an
//! optional value, such as "High", shown on the element while a diagram is viewed from it.
//! C4 elements and relationships have them, as Structurizr's do, and so do conceptual, Conceptual
//! - High Level, and physical elements.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::field_rules::{Fields, chars, must_be, one_of};

/// A view of an element or relationship from one angle, such as "Security". One with a `url`
/// is dynamic: its value is fetched from there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Perspective {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The colour of its badge while it's shown, left out for the usual accent badge. Only a
    /// conceptual, high level, or physical element's has one, not Structurizr's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<PerspectiveColor>,
    /// Whether its badge has a dashed border, left out when solid. Not Structurizr's either.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dashed: bool,
}

/// The colour of a perspective's badge, when it isn't the usual accent badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PerspectiveColor {
    Blue,
    Green,
    Red,
    Yellow,
    Grey,
}

impl PerspectiveColor {
    /// Every colour, in the order offered.
    pub const ALL: [Self; 5] = [Self::Blue, Self::Green, Self::Red, Self::Yellow, Self::Grey];

    /// As a file has it, such as "blue".
    pub const fn key(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Green => "green",
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::Grey => "grey",
        }
    }

    /// As it's offered, such as "Blue".
    pub const fn label(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Green => "Green",
            Self::Red => "Red",
            Self::Yellow => "Yellow",
            Self::Grey => "Grey",
        }
    }

    /// The badge's fill and border, as the diagrams' own colours are, for a light theme.
    pub const fn colors(self) -> (&'static str, &'static str) {
        match self {
            Self::Blue => ("#dae8fc", "#2d5f9e"),
            Self::Green => ("#d5e8d4", "#356b24"),
            Self::Red => ("#f8cecc", "#9c3530"),
            Self::Yellow => ("#fff2cc", "#9a7210"),
            Self::Grey => ("#f5f5f5", "#666666"),
        }
    }
}

/// The longest of each of a perspective's texts.
pub const NAME_MAX: usize = 100;
pub const DESCRIPTION_MAX: usize = 1000;
pub const VALUE_MAX: usize = 200;

/// The names of the perspectives in `lists`, each once, in the order first met.
pub fn names<'a>(lists: impl IntoIterator<Item = &'a [Perspective]>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for p in lists.into_iter().flatten() {
        if !names.contains(&p.name) {
            names.push(p.name.clone());
        }
    }
    names
}

/// The perspective named `name` of `perspectives`, if there's one.
pub fn shown(perspectives: &[Perspective], name: &str) -> Option<Perspective> {
    perspectives.iter().find(|p| p.name == name).cloned()
}

/// What `perspective`'s badge says: its value, or its name when it has none.
pub fn badge_text(perspective: &Perspective) -> &str {
    perspective.value.as_deref().unwrap_or(&perspective.name)
}

/// Checks the perspectives of an element or relationship in a file: a list, each an object
/// with a name, its own once, and an optional description, value, and link; and with `styled`,
/// as a conceptual, high level, or physical element's, but not a C4 one's, which keep to
/// Structurizr's, its badge's colour and dashed border.
///
/// # Errors
///
/// The first rule they break, as the prototype words it.
pub fn check_perspectives(at: &Fields<'_>, styled: bool) -> Result<(), String> {
    let Some(perspectives) = at.optional("perspectives")? else {
        return Ok(());
    };
    let Some(perspectives) = perspectives.as_array() else {
        return at.fail(must_be("perspectives", "a list"));
    };
    let mut names = BTreeSet::new();
    for (i, perspective) in perspectives.iter().enumerate() {
        let Some(object) = perspective.as_object() else {
            return at.fail("A perspective must be an object.");
        };
        let one = Fields::new(format!("{} perspective {}", at.at, i + 1), object);
        let style: &[&str] = if styled { &["color", "dashed"] } else { &[] };
        let allowed: Vec<&str> = ["name", "description", "value", "url"]
            .into_iter()
            .chain(style.iter().copied())
            .collect();
        one.no_unknown(&allowed, "a perspective")?;
        let name = match object.get("name") {
            Some(Value::String(name)) if !name.trim().is_empty() => name,
            None | Some(Value::Null | Value::String(_)) => {
                return one.fail("Enter the perspective’s name.");
            }
            Some(_) => return one.fail(must_be("name", "text")),
        };
        if chars(name) > NAME_MAX {
            return one.fail(format!(
                "A perspective’s name must be {NAME_MAX} characters or fewer."
            ));
        }
        one.optional_text(
            "description",
            DESCRIPTION_MAX,
            &format!("A perspective’s description must be {DESCRIPTION_MAX} characters or fewer."),
        )?;
        one.optional_text(
            "value",
            VALUE_MAX,
            &format!("A perspective’s value must be {VALUE_MAX} characters or fewer."),
        )?;
        one.optional_url("url")?;
        let colors = PerspectiveColor::ALL.map(PerspectiveColor::key);
        if let Some(color) = one.optional("color")?
            && !color.as_str().is_some_and(|c| colors.contains(&c))
        {
            return one.fail(one_of("color", &colors));
        }
        if let Some(dashed) = one.optional("dashed")?
            && *dashed != Value::Bool(true)
        {
            return one.fail(must_be("dashed", "true"));
        }
        if !names.insert(name.as_str()) {
            return at.fail(format!("The perspective “{name}” is there twice."));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn check(element: &Value) -> Result<(), String> {
        check_perspectives(&Fields::new("“Orders”", element.as_object().unwrap()), true)
    }

    #[test]
    fn names_come_once_in_the_order_first_met() {
        let a = [
            Perspective {
                name: "Security".into(),
                ..Perspective::default()
            },
            Perspective {
                name: "Cost".into(),
                value: Some("Low".into()),
                ..Perspective::default()
            },
        ];
        let b = [Perspective {
            name: "Cost".into(),
            ..Perspective::default()
        }];
        assert_eq!(names([&a[..], &b[..]]), ["Security", "Cost"]);
        assert_eq!(shown(&a, "Cost").as_ref().map(badge_text), Some("Low"));
        assert_eq!(
            shown(&a, "Security").as_ref().map(badge_text),
            Some("Security")
        );
        assert_eq!(shown(&b, "Security"), None);
    }

    #[test]
    fn perspectives_need_a_name_each_once_and_a_web_link() {
        assert!(check(&json!({})).is_ok());
        assert!(check(&json!({"perspectives": [{"name": "Security", "value": "High"}]})).is_ok());
        assert_eq!(
            check(&json!({"perspectives": []})).unwrap_err(),
            "“Orders”: “perspectives” must be left out when it’s empty or the default."
        );
        assert_eq!(
            check(&json!({"perspectives": [{"value": "High"}]})).unwrap_err(),
            "“Orders” perspective 1: Enter the perspective’s name."
        );
        assert_eq!(
            check(&json!({"perspectives": [{"name": "A"}, {"name": "A"}]})).unwrap_err(),
            "“Orders”: The perspective “A” is there twice."
        );
        assert_eq!(
            check(&json!({"perspectives": [{"name": "A", "url": "ftp://x"}]})).unwrap_err(),
            "“Orders” perspective 1: A URL must start with http:// or https://."
        );
        // A badge's colour, one of five, and a dashed border, left out when solid.
        assert!(
            check(&json!({"perspectives": [{"name": "A", "color": "red", "dashed": true}]}))
                .is_ok()
        );
        assert_eq!(
            check(&json!({"perspectives": [{"name": "A", "color": "purple"}]})).unwrap_err(),
            "“Orders” perspective 1: “color” must be one of: blue, green, red, yellow, grey."
        );
        assert_eq!(
            check(&json!({"perspectives": [{"name": "A", "dashed": false}]})).unwrap_err(),
            "“Orders” perspective 1: “dashed” must be left out when it’s empty or the default."
        );
        // A C4 element's keep to Structurizr's: no badge colour or border.
        let c4 = json!({"perspectives": [{"name": "A", "color": "red"}]});
        assert_eq!(
            check_perspectives(&Fields::new("“Orders”", c4.as_object().unwrap()), false)
                .unwrap_err(),
            "“Orders” perspective 1: “color” isn’t a field a perspective has."
        );
        let p: Perspective =
            serde_json::from_value(json!({"name": "A", "color": "grey", "dashed": true})).unwrap();
        assert_eq!(p.color, Some(PerspectiveColor::Grey));
        assert_eq!(
            serde_json::to_value(&p).unwrap(),
            json!({"name": "A", "color": "grey", "dashed": true})
        );
    }
}
