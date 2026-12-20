//! The edits agents make to a C4 model, in batches applied in order, all or nothing, through
//! the same model edits the app's C4 Model page makes. An element or relationship an edit adds
//! can be named with `ref`, and later edits in the batch use `"$name"` in its place.

use std::collections::{BTreeMap, HashMap};

use hiero_core::model::LineWeight;
use hiero_core::structurizr::Workspace;
use hiero_core::structurizr::index::{ModelType, index_model};
use hiero_core::structurizr::model::display::{ModelDisplay, display_of, with_display};
use hiero_core::structurizr::model::edits::{
    AddableType, Details, ElementFields, NodePlace, RelationshipFields, copy_environment_name,
    element_in, element_name_problem, environment_name_problem, new_environment_name,
    relationship_in, with_details, with_duplicated_environment, with_element_fields,
    with_environment_name, with_instance_of, with_moved_deployment, with_new_deployment_node,
    with_new_element, with_new_environment, with_new_infrastructure_node, with_new_instance,
    with_new_relationship, with_reconnected_relationship, with_relationship_fields,
    without_environment, without_items,
};
use hiero_core::structurizr::model::styles::{
    StyleKey, with_default_element_styles, with_element_style, with_relationship_style,
};
use hiero_core::structurizr::model::views::{
    environments_of, with_all_shown_in_deployment, with_hidden_in_deployment,
};
use hiero_core::structurizr::workspace::{ElementStyle, InteractionStyle, RelationshipStyle};
use serde::Deserialize;

/// The kinds of element added outside deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ElementType {
    Person,
    SoftwareSystem,
    Container,
    Component,
    Element,
}

impl ElementType {
    const fn addable(self) -> AddableType {
        match self {
            Self::Person => AddableType::Person,
            Self::SoftwareSystem => AddableType::SoftwareSystem,
            Self::Container => AddableType::Container,
            Self::Component => AddableType::Component,
            Self::Element => AddableType::CustomElement,
        }
    }
}

/// One edit to a C4 model.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelOp {
    AddElement {
        #[serde(default, rename = "ref")]
        name_ref: Option<String>,
        #[serde(rename = "type")]
        element_type: ElementType,
        name: String,
        /// A container's system, or a component's container.
        #[serde(default)]
        parent_id: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        technology: Option<String>,
        #[serde(default)]
        group: Option<String>,
    },
    UpdateElement {
        id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        technology: Option<String>,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        tags: Option<Vec<String>>,
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        properties: Option<BTreeMap<String, String>>,
    },
    AddRelationship {
        #[serde(default, rename = "ref")]
        name_ref: Option<String>,
        source_id: String,
        destination_id: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        technology: Option<String>,
        #[serde(default)]
        interaction_style: Option<InteractionStyle>,
    },
    /// Moves a relationship's start or end, or both, onto other elements, keeping what it is.
    ReconnectRelationship {
        id: String,
        #[serde(default)]
        source_id: Option<String>,
        #[serde(default)]
        destination_id: Option<String>,
    },
    UpdateRelationship {
        id: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        technology: Option<String>,
        #[serde(default)]
        interaction_style: Option<InteractionStyle>,
        #[serde(default)]
        tags: Option<Vec<String>>,
    },
    /// Deletes elements, with what they hold, and relationships, with what they imply.
    Delete {
        ids: Vec<String>,
    },
    AddEnvironment {
        #[serde(default)]
        name: Option<String>,
        #[serde(default, rename = "ref")]
        name_ref: Option<String>,
    },
    RenameEnvironment {
        from: String,
        to: String,
    },
    DuplicateEnvironment {
        name: String,
        #[serde(default)]
        copy_name: Option<String>,
    },
    DeleteEnvironment {
        name: String,
    },
    AddDeploymentNode {
        #[serde(default, rename = "ref")]
        name_ref: Option<String>,
        /// The environment it's at the top of, or else the node it's in.
        #[serde(default)]
        environment: Option<String>,
        #[serde(default)]
        parent_id: Option<String>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        technology: Option<String>,
    },
    AddInfrastructureNode {
        #[serde(default, rename = "ref")]
        name_ref: Option<String>,
        node_id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        technology: Option<String>,
    },
    AddInstance {
        #[serde(default, rename = "ref")]
        name_ref: Option<String>,
        node_id: String,
        of: String,
    },
    MoveDeployment {
        id: String,
        #[serde(default)]
        to: Option<String>,
    },
    SetInstanceOf {
        id: String,
        of: String,
    },
    HideInDeployment {
        environment: String,
        #[serde(default)]
        element_id: Option<String>,
        #[serde(default)]
        source_id: Option<String>,
        #[serde(default)]
        destination_id: Option<String>,
    },
    ShowAllInDeployment {
        environment: String,
    },
    /// Sets the element or relationship style for `tag`, or removes it with `style` null.
    SetStyle {
        kind: StyleKind,
        tag: String,
        #[serde(default)]
        style: Option<serde_json::Value>,
    },
    LoadDefaultStyles {},
    SetDisplay {
        #[serde(default)]
        compact: Option<bool>,
        #[serde(default)]
        line_weight: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleKind {
    Element,
    Relationship,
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

/// `ops` applied to `workspace`, in order, all or nothing.
#[allow(clippy::too_many_lines)]
pub fn apply_model_ops(
    workspace: &Workspace,
    ops: &[ModelOp],
) -> Result<ModelEditOutcome, ModelEditError> {
    let mut ws = workspace.clone();
    let mut refs: HashMap<String, String> = HashMap::new();
    let mut created: BTreeMap<String, String> = BTreeMap::new();
    let mut messages = Vec::new();
    for (at, op) in ops.iter().enumerate() {
        let fail = |message: String| ModelEditError {
            index: at + 1,
            message,
        };
        let resolve = |id: &str| -> Result<String, ModelEditError> {
            match id.strip_prefix('$') {
                Some(name) => refs
                    .get(name)
                    .cloned()
                    .ok_or_else(|| fail(format!("No earlier edit is named “{name}”."))),
                None => Ok(id.to_owned()),
            }
        };
        let element = |ws: &Workspace, id: &str| -> Result<ModelType, ModelEditError> {
            index_model(ws)
                .element(id)
                .map(|e| e.model_type)
                .ok_or_else(|| fail(format!("There's no element “{id}” in the model.")))
        };
        let mut named: Option<(&Option<String>, String)> = None;
        match op {
            ModelOp::AddElement {
                name_ref,
                element_type,
                name,
                parent_id,
                description,
                technology,
                group,
            } => {
                let parent = parent_id.as_deref().map(resolve).transpose()?;
                let needs_parent = matches!(
                    element_type,
                    ElementType::Container | ElementType::Component
                );
                if needs_parent && parent.is_none() {
                    return Err(fail(
                        "A container goes in a software system, and a component in a container: give parent_id.".into(),
                    ));
                }
                let (next, id) = with_new_element(&ws, element_type.addable(), name, parent.as_deref())
                    .ok_or_else(|| fail("Its parent_id isn't a software system for a container, or a container for a component.".into()))?;
                ws = next;
                let current = element_in(&ws, &id).map(|e| e.fields).unwrap_or_default();
                if current.name != name.trim() {
                    messages.push(format!(
                        "“{}” was taken there, so it's called “{}”.",
                        name.trim(),
                        current.name
                    ));
                }
                ws = with_element_fields(
                    &ws,
                    &id,
                    &ElementFields {
                        description: blank_none(description.clone()),
                        technology: blank_none(technology.clone()),
                        group: blank_none(group.clone()),
                        ..current
                    },
                );
                messages.push(format!("Added “{}” ({id}).", name.trim()));
                named = Some((name_ref, id));
            }
            ModelOp::UpdateElement {
                id,
                name,
                description,
                technology,
                group,
                tags,
                url,
                properties,
            } => {
                let id = resolve(id)?;
                element(&ws, &id)?;
                let current = element_in(&ws, &id).ok_or_else(|| {
                    fail(
                        "An instance is named after what it's an instance of: use set_instance_of."
                            .into(),
                    )
                })?;
                if let Some(name) = name
                    && let Some(problem) = element_name_problem(&ws, &id, name)
                {
                    return Err(fail(problem));
                }
                let pick = |given: &Option<String>, now: Option<String>| match given {
                    Some(text) => blank_none(Some(text.clone())),
                    None => now,
                };
                let fields = ElementFields {
                    name: name
                        .clone()
                        .map_or(current.fields.name.clone(), |n| n.trim().to_owned()),
                    description: pick(description, current.fields.description.clone()),
                    technology: pick(technology, current.fields.technology.clone()),
                    group: pick(group, current.fields.group.clone()),
                };
                ws = with_element_fields(&ws, &id, &fields);
                if tags.is_some() || url.is_some() || properties.is_some() {
                    let details = Details {
                        labels: tags.clone().unwrap_or(current.details.labels),
                        url: match url {
                            Some(u) => blank_none(Some(u.clone())),
                            None => current.details.url,
                        },
                        properties: properties.clone().unwrap_or(current.details.properties),
                        perspectives: current.details.perspectives,
                    };
                    ws = with_details(&ws, &id, &details);
                }
                messages.push(format!("Updated “{}”.", fields.name));
            }
            ModelOp::AddRelationship {
                name_ref,
                source_id,
                destination_id,
                description,
                technology,
                interaction_style,
            } => {
                let (source, destination) = (resolve(source_id)?, resolve(destination_id)?);
                let (next, id) =
                    with_new_relationship(&ws, &source, &destination, description.as_deref())
                        .map_err(fail)?;
                ws = next;
                if technology.is_some() || interaction_style.is_some() {
                    let current = relationship_in(&ws, &id)
                        .map(|r| r.fields)
                        .ok_or_else(|| fail("It couldn't be added.".into()))?;
                    ws = with_relationship_fields(
                        &ws,
                        &id,
                        &RelationshipFields {
                            technology: blank_none(technology.clone()),
                            interaction_style: interaction_style
                                .unwrap_or(current.interaction_style),
                            ..current
                        },
                    );
                }
                messages.push(format!("Added relationship {id}."));
                named = Some((name_ref, id));
            }
            ModelOp::ReconnectRelationship {
                id,
                source_id,
                destination_id,
            } => {
                let id = resolve(id)?;
                let current = relationship_in(&ws, &id)
                    .ok_or_else(|| fail(format!("There's no relationship “{id}” in the model.")))?;
                let source = source_id
                    .as_ref()
                    .map(|s| resolve(s))
                    .transpose()?
                    .unwrap_or(current.source_id);
                let destination = destination_id
                    .as_ref()
                    .map(|s| resolve(s))
                    .transpose()?
                    .unwrap_or(current.destination_id);
                ws =
                    with_reconnected_relationship(&ws, &id, &source, &destination).map_err(fail)?;
                messages.push(format!("Reconnected relationship {id}."));
            }
            ModelOp::UpdateRelationship {
                id,
                description,
                technology,
                interaction_style,
                tags,
            } => {
                let id = resolve(id)?;
                let current = relationship_in(&ws, &id)
                    .ok_or_else(|| fail(format!("There's no relationship “{id}” in the model.")))?;
                let pick = |given: &Option<String>, now: Option<String>| match given {
                    Some(text) => blank_none(Some(text.clone())),
                    None => now,
                };
                ws = with_relationship_fields(
                    &ws,
                    &id,
                    &RelationshipFields {
                        description: pick(description, current.fields.description.clone()),
                        technology: pick(technology, current.fields.technology.clone()),
                        interaction_style: interaction_style
                            .unwrap_or(current.fields.interaction_style),
                    },
                );
                if let Some(tags) = tags {
                    ws = with_details(
                        &ws,
                        &id,
                        &Details {
                            labels: tags.clone(),
                            ..current.details
                        },
                    );
                }
                messages.push(format!("Updated relationship {id}."));
            }
            ModelOp::Delete { ids } => {
                let index = index_model(&ws);
                let mut elements = Vec::new();
                let mut relationships = Vec::new();
                for id in ids {
                    let id = resolve(id)?;
                    if index.element(&id).is_some() {
                        elements.push(id);
                    } else if index.relationship(&id).is_some() {
                        relationships.push(id);
                    } else {
                        return Err(fail(format!(
                            "There's nothing with the id “{id}” in the model."
                        )));
                    }
                }
                let deleted = without_items(&ws, &elements, &relationships);
                messages.push(deleted.summary());
                ws = deleted.workspace;
            }
            ModelOp::AddEnvironment { name, name_ref } => {
                let name = blank_none(name.clone()).unwrap_or_else(|| new_environment_name(&ws));
                if environments_of(&ws).contains(&name) {
                    return Err(fail(format!(
                        "There’s an environment called {name} already."
                    )));
                }
                let (next, node) = with_new_environment(&ws, &name);
                ws = next;
                messages.push(format!(
                    "Added the environment “{name}”, with its first deployment node ({node})."
                ));
                named = Some((name_ref, node));
            }
            ModelOp::RenameEnvironment { from, to } => {
                if !environments_of(&ws).contains(from) {
                    return Err(fail(format!("There's no environment “{from}”.")));
                }
                if let Some(problem) = environment_name_problem(&ws, from, to) {
                    return Err(fail(problem));
                }
                ws = with_environment_name(&ws, from, to);
                messages.push(format!("Renamed the environment “{from}” “{}”.", to.trim()));
            }
            ModelOp::DuplicateEnvironment { name, copy_name } => {
                if !environments_of(&ws).contains(name) {
                    return Err(fail(format!("There's no environment “{name}”.")));
                }
                let copy = blank_none(copy_name.clone())
                    .unwrap_or_else(|| copy_environment_name(&ws, name));
                if let Some(problem) = environment_name_problem(&ws, "", &copy) {
                    return Err(fail(problem));
                }
                ws = with_duplicated_environment(&ws, name, &copy);
                messages.push(format!("Copied the environment “{name}” as “{copy}”."));
            }
            ModelOp::DeleteEnvironment { name } => {
                if !environments_of(&ws).contains(name) {
                    return Err(fail(format!("There's no environment “{name}”.")));
                }
                let deleted = without_environment(&ws, name);
                messages.push(deleted.summary());
                ws = deleted.workspace;
            }
            ModelOp::AddDeploymentNode {
                name_ref,
                environment,
                parent_id,
                name,
                technology,
            } => {
                let place = match (environment, parent_id) {
                    (_, Some(parent)) => NodePlace::Node(resolve(parent)?),
                    (Some(environment), None) => NodePlace::Environment(environment.trim().to_owned()),
                    (None, None) => return Err(fail("Give the environment it's at the top of, or the parent_id of the node it's in.".into())),
                };
                let (next, id) = with_new_deployment_node(&ws, &place)
                    .ok_or_else(|| fail("Its parent_id isn't a deployment node.".into()))?;
                ws = named_fields(&next, &id, name.as_deref(), technology.as_deref())
                    .map_err(fail)?;
                messages.push(format!("Added a deployment node ({id})."));
                named = Some((name_ref, id));
            }
            ModelOp::AddInfrastructureNode {
                name_ref,
                node_id,
                name,
                technology,
            } => {
                let node = resolve(node_id)?;
                let (next, id) = with_new_infrastructure_node(&ws, &node)
                    .ok_or_else(|| fail("Its node_id isn't a deployment node.".into()))?;
                ws = named_fields(&next, &id, name.as_deref(), technology.as_deref())
                    .map_err(fail)?;
                messages.push(format!("Added an infrastructure node ({id})."));
                named = Some((name_ref, id));
            }
            ModelOp::AddInstance {
                name_ref,
                node_id,
                of,
            } => {
                let (node, of) = (resolve(node_id)?, resolve(of)?);
                let (next, id) = with_new_instance(&ws, &node, &of).ok_or_else(|| {
                    fail("Its node_id isn't a deployment node, or what it's of isn't a container or software system.".into())
                })?;
                ws = next;
                messages.push(format!("Deployed an instance ({id})."));
                named = Some((name_ref, id));
            }
            ModelOp::MoveDeployment { id, to } => {
                let id = resolve(id)?;
                let to = to.as_deref().map(resolve).transpose()?;
                let moved = with_moved_deployment(&ws, &id, to.as_deref());
                if moved == ws {
                    return Err(fail("It can't be moved there: only what's deployed moves, onto a deployment node, and a node never into itself.".into()));
                }
                ws = moved;
                messages.push(format!("Moved {id}."));
            }
            ModelOp::SetInstanceOf { id, of } => {
                let (id, of) = (resolve(id)?, resolve(of)?);
                let next = with_instance_of(&ws, &id, &of);
                if next == ws {
                    return Err(fail("It must be an instance, and what it's of a container or software system it isn't of already.".into()));
                }
                ws = next;
                messages.push(format!("{id} is an instance of {of} now."));
            }
            ModelOp::HideInDeployment {
                environment,
                element_id,
                source_id,
                destination_id,
            } => {
                let element = element_id.as_deref().map(resolve).transpose()?;
                let ends =
                    match (source_id, destination_id) {
                        (Some(s), Some(d)) => Some((resolve(s)?, resolve(d)?)),
                        (None, None) => None,
                        _ => return Err(fail(
                            "A relationship is hidden by both its source_id and destination_id."
                                .into(),
                        )),
                    };
                ws = with_hidden_in_deployment(
                    &ws,
                    environment,
                    element.as_deref(),
                    ends.as_ref().map(|(s, d)| (s.as_str(), d.as_str())),
                );
                messages.push(format!(
                    "Hid it from the deployment view of “{environment}”."
                ));
            }
            ModelOp::ShowAllInDeployment { environment } => {
                ws = with_all_shown_in_deployment(&ws, environment);
                messages.push(format!(
                    "Showed everything on the deployment view of “{environment}”."
                ));
            }
            ModelOp::SetStyle { kind, tag, style } => {
                let key = StyleKey::tag(tag);
                let mut value = style.clone().unwrap_or(serde_json::Value::Null);
                if let Some(map) = value.as_object_mut() {
                    map.insert("tag".into(), serde_json::json!(tag));
                }
                ws = match kind {
                    StyleKind::Element => {
                        let style: Option<ElementStyle> = if value.is_null() {
                            None
                        } else {
                            Some(serde_json::from_value(value).map_err(|e| {
                                fail(format!("The style isn't one Structurizr has: {e}."))
                            })?)
                        };
                        with_element_style(&ws, &key, style)
                    }
                    StyleKind::Relationship => {
                        let style: Option<RelationshipStyle> = if value.is_null() {
                            None
                        } else {
                            Some(serde_json::from_value(value).map_err(|e| {
                                fail(format!("The style isn't one Structurizr has: {e}."))
                            })?)
                        };
                        with_relationship_style(&ws, &key, style)
                    }
                };
                messages.push(format!("Styled “{tag}”."));
            }
            ModelOp::LoadDefaultStyles {} => {
                ws = with_default_element_styles(&ws);
                messages.push("Added the default styles it hadn't.".into());
            }
            ModelOp::SetDisplay {
                compact,
                line_weight,
            } => {
                let current = display_of(&ws);
                let line_weight = match line_weight {
                    Some(w) => LineWeight::parse(w).ok_or_else(|| {
                        fail("line_weight must be \"thin\", \"medium\", or \"thick\".".into())
                    })?,
                    None => current.line_weight,
                };
                ws = with_display(
                    &ws,
                    ModelDisplay {
                        compact: compact.unwrap_or(current.compact),
                        line_weight,
                    },
                );
                messages.push("Set how the views are drawn.".into());
            }
        }
        if let Some((Some(name), id)) = named {
            refs.insert(name.clone(), id.clone());
            created.insert(name.clone(), id);
        }
    }
    Ok(ModelEditOutcome {
        workspace: ws,
        messages,
        created,
    })
}

/// `workspace` with node `id` named `name` and its technology `technology`, where given.
fn named_fields(
    workspace: &Workspace,
    id: &str,
    name: Option<&str>,
    technology: Option<&str>,
) -> Result<Workspace, String> {
    let Some(current) = element_in(workspace, id) else {
        return Ok(workspace.clone());
    };
    if let Some(name) = name
        && let Some(problem) = element_name_problem(workspace, id, name)
    {
        return Err(problem);
    }
    Ok(with_element_fields(
        workspace,
        id,
        &ElementFields {
            name: name.map_or(current.fields.name.clone(), |n| n.trim().to_owned()),
            technology: technology
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .or(current.fields.technology.clone()),
            ..current.fields
        },
    ))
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
