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
