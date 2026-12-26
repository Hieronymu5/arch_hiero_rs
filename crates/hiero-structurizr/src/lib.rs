//! Structurizr workspaces (<https://structurizr.com>): their model and views, and their JSON
//! form. UI-free, so C4 diagrams, the C4 Model type, and the MCP server share them.

pub mod dsl;
pub mod ids;
pub mod index;
pub mod json;
pub mod layout;
pub mod model;
pub mod report;
pub mod style;
pub mod workspace;

pub use json::{JsonError, WorkspaceRead, read_workspace_json, write_workspace_json};
pub use workspace::Workspace;

/// Checks a file's `workspace` field: at most `MAX_WORKSPACE_LENGTH` bytes and valid
/// Structurizr workspace JSON.
pub fn check_workspace_value(workspace: &serde_json::Value) -> Result<(), String> {
    let text = workspace.to_string();
    if text.len() > model::MAX_WORKSPACE_LENGTH {
        return Err("“workspace” is too big: it can be at most 5 MB.".into());
    }
    read_workspace_json(&text)
        .map(|_| ())
        .map_err(|e| format!("“workspace” isn’t a Structurizr workspace: {}", e.0))
}
