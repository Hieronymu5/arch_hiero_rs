//! The C4 Model type: a whole Structurizr workspace kept as a diagram's `workspace` field,
//! whose views are drawn from its model as C4 diagrams, by the C4 type's rules. Following the
//! prototype's `model-views.ts` (`modelView`), `model-snapshot.ts`, `workspace-to-model.ts`,
//! and its C4 model exports.

use std::collections::BTreeMap;

use hiero_core::file::{DIAGRAM_FILE_FORMAT, DIAGRAM_FILE_VERSION};
use hiero_core::model::LineWeight;
use hiero_core::stored::StoredDiagram;
use hiero_structurizr::Workspace;
use hiero_structurizr::dsl::parse_dsl;
use hiero_structurizr::model::display::display_of;
use hiero_structurizr::model::{
    MAX_WORKSPACE_LENGTH, STARTER_DSL, WORKSPACE_FIELD, from_stored, to_stored,
};
use serde_json::json;

use crate::diagram_from_file;

mod exports;
mod snapshot;
mod type_ops;
mod view;
mod view_edit;

pub use exports::{model_drawio, model_dsl, model_structurizr_export, source_workspace};
pub use snapshot::model_snapshot;
pub use type_ops::{C4_MODEL, C4ModelOps};
pub use view::{DrawnModelView, model_view, places_of};
pub use view_edit::{ViewEdit, apply_view_edit};

/// The workspace a C4 model keeps, or an empty one.
pub fn workspace_of(diagram: &StoredDiagram) -> Workspace {
    from_stored(diagram.fields.get(WORKSPACE_FIELD))
}

/// `diagram` keeping `workspace`, or none when it's empty.
pub fn set_workspace(diagram: &mut StoredDiagram, workspace: &Workspace) {
    if *workspace == Workspace::default() {
        diagram.fields.remove(WORKSPACE_FIELD);
    } else {
        diagram
            .fields
            .insert(WORKSPACE_FIELD.into(), to_stored(workspace));
    }
}

/// The workspace a new C4 model starts with: the starter DSL's, without the name and
/// description Structurizr gives a workspace that has none, so the model's own show.
pub fn starter_workspace() -> Workspace {
    let mut workspace = parse_dsl(STARTER_DSL, None, &BTreeMap::new())
        .map(|r| r.workspace)
        .unwrap_or_default();
    workspace.name = None;
    workspace.description = None;
    workspace
}

/// `workspace` as a C4 model, named after the workspace, else `file_name`, with its id the
/// same each time the workspace is imported, so importing it again updates the model.
pub fn workspace_to_model(
    workspace: &Workspace,
    file_name: &str,
    now: &str,
) -> Result<StoredDiagram, String> {
    let stored = to_stored(workspace);
    if stored.to_string().len() > MAX_WORKSPACE_LENGTH {
        return Err("The workspace is too big: it can be at most 5 MB.".into());
    }
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    let named = workspace
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(stem);
    let name = shorten(named, hiero_core::model::NAME_MAX);
    let description = shorten(
        workspace.description.as_deref().unwrap_or("").trim(),
        hiero_core::model::DESCRIPTION_MAX,
    );
    let mut diagram = json!({
        "id": hiero_structurizr::ids::model_id(workspace),
        "name": if name.is_empty() { "C4 Model".to_owned() } else { name },
        "type": "c4-model",
        "workspace": stored,
        "elements": [],
        "createdAt": now,
        "updatedAt": now,
    });
    if !description.is_empty() {
        diagram["description"] = json!(description);
    }
    diagram_from_file(&json!({
        "format": DIAGRAM_FILE_FORMAT,
        "version": DIAGRAM_FILE_VERSION,
        "diagram": diagram,
    }))
    .map_err(|e| e.0)
}

/// `text` cut to `max` characters, with an ellipsis when it's longer.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(max - 1).collect();
    cut.push('…');
    cut
}

/// The line weight a C4 model's views are drawn with.
pub fn line_weight_of(workspace: &Workspace) -> LineWeight {
    display_of(workspace).line_weight
}

#[cfg(test)]
mod tests;
