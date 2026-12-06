//! Perspectives: views of an element from one angle, such as "Security", each with an
//! optional value, such as "High", shown on the element while a diagram is viewed from it.
//! C4 elements and relationships have them, as Structurizr's do, and so do conceptual, Conceptual
//! - High Level, and physical elements.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::file_check::{Fields, chars, must_be};
pub use crate::structurizr::workspace::Perspective;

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

/// What `perspectives` show from the perspective `name`: its value, or its name when it has
/// none; nothing when there's no such perspective.
pub fn shown(perspectives: &[Perspective], name: &str) -> Option<String> {
    perspectives
        .iter()
        .find(|p| p.name == name)
        .map(|p| p.value.clone().unwrap_or_else(|| p.name.clone()))
}

/// Checks the perspectives of an element or relationship in a file: a list, each an object
/// with a name, its own once, and an optional description, value, and link.
///
/// # Errors
///
/// The first rule they break, as the prototype words it.
pub fn check_perspectives(at: &Fields<'_>) -> Result<(), String> {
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
        one.no_unknown(&["name", "description", "value", "url"], "a perspective")?;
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
        check_perspectives(&Fields::new("“Orders”", element.as_object().unwrap()))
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
        assert_eq!(shown(&a, "Cost").as_deref(), Some("Low"));
        assert_eq!(shown(&a, "Security").as_deref(), Some("Security"));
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
    }
}
