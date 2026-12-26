//! The C4 Model type's workspace: a Structurizr workspace kept whole, as a diagram's
//! `workspace` field, whose views are drawn from its model rather than kept as diagrams. UI-free,
//! so the app's C4 Model page and the MCP server share it. Follows the prototype's
//! `model-views.ts`, `model-edits.ts`, `model-display.ts`, `style-edits.ts`, and
//! `default-styles.ts`.
//!
//! Reading goes through the typed [`Workspace`] and its model index; edits work on the
//! workspace's JSON, as the prototype's do, then read it back as a workspace, which keeps only
//! what a workspace can hold.

pub mod display;
pub mod edits;
pub mod styles;
pub mod views;
mod walk;

use serde_json::Value;

use super::Workspace;
use super::json::whole_numbers;

/// The diagram field a C4 model keeps its workspace in.
pub const WORKSPACE_FIELD: &str = "workspace";

/// The most a C4 model's workspace can take up, as JSON, in characters.
pub const MAX_WORKSPACE_LENGTH: usize = 5_000_000;

/// `workspace` as a C4 model keeps it: its JSON, with whole numbers written without a fraction.
pub fn to_stored(workspace: &Workspace) -> Value {
    whole_numbers(serde_json::to_value(workspace).unwrap_or_default())
}

/// The workspace a C4 model keeps as `stored`, or an empty one when it keeps none.
pub fn from_stored(stored: Option<&Value>) -> Workspace {
    stored
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// What an empty C4 model's DSL starts as, and what a new C4 model is started with.
pub const STARTER_DSL: &str = r#"workspace {
    model {
        user = person "User"
        system = softwareSystem "Software System" {
            web = container "Web Application" {
                ui = component "User Interface"
                data = component "Data Access"
            }
            db = container "Database"
        }
        user -> ui "Uses"
        ui -> data "Calls"
        data -> db "Reads from and writes to"
    }
}
"#;
