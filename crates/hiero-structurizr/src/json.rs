//! Reads and writes a Structurizr workspace's JSON form (`workspace.json`), as Structurizr
//! writes it and as its older versions did, following the prototype's `workspace-json.ts`.
//!
//! Reading is forgiving where it can be and strict where it must be. Fields Structurizr no
//! longer writes, or that aren't known here, such as `defaultTags`, `branding`, or a Graphviz
//! layout, are left out and listed, as are values from newer versions, such as a shape this
//! version doesn't have. A number where text belongs, such as an older file's `instances: 2`,
//! is read as text. `null` reads as left out. What can't be read, such as a person without a
//! name or a relationship to an element that isn't there, is refused with the path to it, such
//! as `model.people[0].name`.

use serde_json::{Number, Value};

use crate::workspace::Workspace;

mod read;
mod references;
mod spec;

use read::{At, Ignored, read};
use references::check_references;
use spec::SPECS;

/// Why a workspace's JSON couldn't be read: the message names where, and what's wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError(pub String);

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for JsonError {}

/// A workspace read from JSON, with what was left out of it.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceRead {
    pub workspace: Workspace,
    /// What was left out, each once, in the order found: fields, such as
    /// `model.people[].defaultTags`, and values, such as
    /// `views.configuration.styles.elements[].shape = "Octagon"`. List items are written `[]`,
    /// so a field left out of every item is listed once.
    pub ignored: Vec<String>,
}

/// The workspace in `text`, a Structurizr `workspace.json`, or why it isn't one or can't be
/// read, as a message to show.
pub fn read_workspace_json(text: &str) -> Result<WorkspaceRead, JsonError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let parsed: Value =
        serde_json::from_str(text).map_err(|_| JsonError("The file isn’t valid JSON.".into()))?;
    if !parsed
        .as_object()
        .is_some_and(|o| o.contains_key("model") || o.contains_key("views"))
    {
        return Err(JsonError(
            "The file isn’t a Structurizr workspace: it has no model and no views.".into(),
        ));
    }
    let mut ignored = Ignored::default();
    let root = At {
        path: String::new(),
        pattern: String::new(),
    };
    let kept = read(&parsed, &SPECS.workspace, &root, &mut ignored)?.unwrap_or_default();
    let mut workspace: Workspace = serde_json::from_value(kept.clone())
        .map_err(|e| JsonError(format!("The workspace can’t be read: {e}.")))?;
    // Every field the spec keeps has a place in the workspace's types, so none is lost.
    debug_assert_eq!(
        whole_numbers(serde_json::to_value(&workspace).unwrap_or_default()),
        whole_numbers(kept),
        "a field the spec keeps has no place in the workspace's types"
    );
    check_references(&mut workspace, &mut ignored)?;
    Ok(WorkspaceRead {
        workspace,
        ignored: ignored.0,
    })
}

/// `workspace` as a `workspace.json`, as Structurizr writes one: indented by two spaces, each
/// object's keys in alphabetical order, so the same workspace is always written the same.
pub fn write_workspace_json(workspace: &Workspace) -> String {
    let value = serde_json::to_value(workspace).unwrap_or_default();
    let mut text = serde_json::to_string_pretty(&whole_numbers(value)).unwrap_or_default();
    text.push('\n');
    text
}

/// `value` with each whole number written without a fraction, as JavaScript writes them.
/// serde_json's maps are sorted by key, so the keys come out in alphabetical order.
pub fn whole_numbers(value: Value) -> Value {
    match value {
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 9.0e15 => {
                Value::Number(Number::from(f as i64))
            }
            _ => Value::Number(n),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(whole_numbers).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, whole_numbers(v)))
                .collect(),
        ),
        other => other,
    }
}
