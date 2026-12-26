//! The edits agents make to a C4 model, in batches applied in order, all or nothing, through
//! the same model edits the app's C4 Model page makes. An element or relationship an edit adds
//! can be named with `ref`, and later edits in the batch use `"$name"` in its place.

use std::collections::BTreeMap;

use hiero_core::model::LineWeight;
use hiero_structurizr::Workspace;
use hiero_structurizr::index::{ModelType, index_model};
use hiero_structurizr::model::display::{ModelDisplay, display_of, with_display};
use hiero_structurizr::model::edits::{
    AddableType, Details, ElementFields, NodePlace, RelationshipFields, copy_environment_name,
    element_in, element_name_problem, environment_name_problem, new_environment_name,
    relationship_in, with_details, with_duplicated_environment, with_element_fields,
    with_environment_name, with_instance_of, with_moved_deployment, with_new_deployment_node,
    with_new_element, with_new_environment, with_new_infrastructure_node, with_new_instance,
    with_new_relationship, with_reconnected_relationship, with_relationship_fields,
    without_environment, without_items,
};
use hiero_structurizr::model::styles::{
    StyleKey, with_default_element_styles, with_element_style, with_relationship_style,
};
use hiero_structurizr::model::views::{
    environments_of, with_all_shown_in_deployment, with_hidden_in_deployment,
};
use hiero_structurizr::workspace::{ElementStyle, InteractionStyle, RelationshipStyle};
use serde::Deserialize;

mod deployment;
mod elements;
mod relationships;
mod styles;

pub use deployment::{
    AddDeploymentNode, AddEnvironment, AddInfrastructureNode, AddInstance, DeleteEnvironment,
    DuplicateEnvironment, HideInDeployment, MoveDeployment, RenameEnvironment, SetInstanceOf,
    ShowAllInDeployment,
};
pub use elements::{AddElement, Delete, ElementType, UpdateElement};
pub use relationships::{AddRelationship, ReconnectRelationship, UpdateRelationship};
pub use styles::{SetDisplay, SetStyle, StyleKind};

/// One edit to a C4 model.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelOp {
    AddElement(AddElement),
    UpdateElement(UpdateElement),
    AddRelationship(AddRelationship),
    ReconnectRelationship(ReconnectRelationship),
    UpdateRelationship(UpdateRelationship),
    Delete(Delete),
    AddEnvironment(AddEnvironment),
    RenameEnvironment(RenameEnvironment),
    DuplicateEnvironment(DuplicateEnvironment),
    DeleteEnvironment(DeleteEnvironment),
    AddDeploymentNode(AddDeploymentNode),
    AddInfrastructureNode(AddInfrastructureNode),
    AddInstance(AddInstance),
    MoveDeployment(MoveDeployment),
    SetInstanceOf(SetInstanceOf),
    HideInDeployment(HideInDeployment),
    ShowAllInDeployment(ShowAllInDeployment),
    SetStyle(SetStyle),
    LoadDefaultStyles {},
    SetDisplay(SetDisplay),
}

/// What a batch did.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelEditOutcome {
    pub workspace: Workspace,
    /// A sentence for each edit.
    pub messages: Vec<String>,
    /// The ids the refs stand for.
    pub created: BTreeMap<String, String>,
}

/// Why a batch was refused: the edit, from 1, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelEditError {
    pub index: usize,
    pub message: String,
}

impl std::fmt::Display for ModelEditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Edit {} was rejected: {}", self.index, self.message)
    }
}

fn blank_none(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// A batch as it's applied: the workspace so far, and what its refs stand for.
struct Batch {
    ws: Workspace,
    created: BTreeMap<String, String>,
    messages: Vec<String>,
}

impl Batch {
    /// The id `id` stands for: itself, or that of the ref after its `$`.
    fn resolve(&self, id: &str) -> Result<String, String> {
        match id.strip_prefix('$') {
            Some(name) => self
                .created
                .get(name)
                .cloned()
                .ok_or_else(|| format!("No earlier edit is named “{name}”.")),
            None => Ok(id.to_owned()),
        }
    }

    /// Keeps the id of what an edit added under its ref, if it gave one.
    fn name(&mut self, name_ref: Option<&String>, id: String) {
        if let Some(name) = name_ref {
            self.created.insert(name.clone(), id);
        }
    }

    fn element_type(&self, id: &str) -> Result<ModelType, String> {
        index_model(&self.ws)
            .element(id)
            .map(|e| e.model_type)
            .ok_or_else(|| format!("There's no element “{id}” in the model."))
    }

    fn apply(&mut self, op: &ModelOp) -> Result<(), String> {
        match op {
            ModelOp::AddElement(op) => self.add_element(op),
            ModelOp::UpdateElement(op) => self.update_element(op),
            ModelOp::AddRelationship(op) => self.add_relationship(op),
            ModelOp::ReconnectRelationship(op) => self.reconnect_relationship(op),
            ModelOp::UpdateRelationship(op) => self.update_relationship(op),
            ModelOp::Delete(op) => self.delete(op),
            ModelOp::AddEnvironment(op) => self.add_environment(op),
            ModelOp::RenameEnvironment(op) => self.rename_environment(op),
            ModelOp::DuplicateEnvironment(op) => self.duplicate_environment(op),
            ModelOp::DeleteEnvironment(op) => self.delete_environment(op),
            ModelOp::AddDeploymentNode(op) => self.add_deployment_node(op),
            ModelOp::AddInfrastructureNode(op) => self.add_infrastructure_node(op),
            ModelOp::AddInstance(op) => self.add_instance(op),
            ModelOp::MoveDeployment(op) => self.move_deployment(op),
            ModelOp::SetInstanceOf(op) => self.set_instance_of(op),
            ModelOp::HideInDeployment(op) => self.hide_in_deployment(op),
            ModelOp::ShowAllInDeployment(op) => {
                self.show_all_in_deployment(op);
                Ok(())
            }
            ModelOp::SetStyle(op) => self.set_style(op),
            ModelOp::LoadDefaultStyles {} => {
                self.load_default_styles();
                Ok(())
            }
            ModelOp::SetDisplay(op) => self.set_display(op),
        }
    }
}

/// `ops` applied to `workspace`, in order, all or nothing.
pub fn apply_model_ops(
    workspace: &Workspace,
    ops: &[ModelOp],
) -> Result<ModelEditOutcome, ModelEditError> {
    let mut batch = Batch {
        ws: workspace.clone(),
        created: BTreeMap::new(),
        messages: Vec::new(),
    };
    for (at, op) in ops.iter().enumerate() {
        batch.apply(op).map_err(|message| ModelEditError {
            index: at + 1,
            message,
        })?;
    }
    Ok(ModelEditOutcome {
        workspace: batch.ws,
        messages: batch.messages,
        created: batch.created,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ops(value: serde_json::Value) -> Vec<ModelOp> {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn applies_a_batch_with_refs_all_or_nothing() {
        let w = Workspace::default();
        let batch = ops(json!([
            {"op": "add_element", "ref": "shop", "type": "softwareSystem", "name": "Shop"},
            {"op": "add_element", "ref": "web", "type": "container", "name": "Web", "parent_id": "$shop", "technology": "Angular"},
            {"op": "add_element", "ref": "user", "type": "person", "name": "User"},
            {"op": "add_relationship", "source_id": "$user", "destination_id": "$web", "description": "Uses"},
            {"op": "add_environment", "name": "Live", "ref": "node"},
            {"op": "add_instance", "node_id": "$node", "of": "$web"},
            {"op": "set_display", "compact": true},
        ]));
        let outcome = apply_model_ops(&w, &batch).unwrap();
        let index = index_model(&outcome.workspace);
        assert_eq!(
            index
                .element(&outcome.created["web"])
                .unwrap()
                .technology
                .as_deref(),
            Some("Angular")
        );
        // The user's relationship is implied to the shop too.
        assert_eq!(index.relationships().len(), 2);
        assert!(display_of(&outcome.workspace).compact);
        let bad = ops(json!([
            {"op": "add_element", "type": "person", "name": "A"},
            {"op": "add_element", "type": "component", "name": "X", "parent_id": "nowhere"},
        ]));
        let err = apply_model_ops(&w, &bad).unwrap_err();
        assert_eq!(err.index, 2);
    }

    #[test]
    fn refuses_fields_an_edit_doesnt_have() {
        for op in [
            json!({"op": "delete", "ids": [], "name": "A"}),
            json!({"op": "load_default_styles", "tag": "A"}),
        ] {
            let err = serde_json::from_value::<ModelOp>(op).unwrap_err();
            assert!(err.to_string().contains("unknown field"), "{err}");
        }
    }

    #[test]
    fn reconnects_a_relationship_by_its_ends() {
        let batch = ops(json!([
            {"op": "add_element", "ref": "a", "type": "softwareSystem", "name": "A"},
            {"op": "add_element", "ref": "b", "type": "softwareSystem", "name": "B"},
            {"op": "add_element", "ref": "c", "type": "softwareSystem", "name": "C"},
            {"op": "add_relationship", "ref": "r", "source_id": "$a", "destination_id": "$b",
             "description": "Calls", "technology": "HTTPS"},
            {"op": "reconnect_relationship", "id": "$r", "destination_id": "$c"},
        ]));
        let outcome = apply_model_ops(&Workspace::default(), &batch).unwrap();
        let r = relationship_in(&outcome.workspace, &outcome.created["r"]).unwrap();
        assert_eq!(
            (r.source_name.as_str(), r.destination_name.as_str()),
            ("A", "C")
        );
        assert_eq!(r.fields.technology.as_deref(), Some("HTTPS"));
        let onto_itself = ops(json!([
            {"op": "reconnect_relationship", "id": outcome.created["r"],
             "source_id": outcome.created["c"]},
        ]));
        let err = apply_model_ops(&outcome.workspace, &onto_itself).unwrap_err();
        assert!(err.to_string().contains("itself"), "{err}");
    }
}
