//! Changes to a C4 model's elements and relationships, made in its workspace: each gives a new
//! workspace, so a change is undone by going back to the one before. They work on the
//! workspace's JSON, as the prototype's `model-edits.ts` does, and read the model through its
//! index.

mod delete;
mod deployment;
mod elements;
mod relationships;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};

use serde_json::{Map, Value, json};

use super::walk::{each_element_mut, list_mut, views_mut};
use crate::Workspace;
use crate::index::{ModelType, index_model};
use crate::style::tags_of;
use crate::workspace::{DSL_IDENTIFIER_PROPERTY, Perspective, built_in_tags};
use hiero_core::model::NAME_MAX;

pub use delete::{Deleted, without_environment, without_items};
pub use deployment::{
    NodePlace, copy_environment_name, environment_name_problem, first_deployable,
    new_environment_name, with_duplicated_environment, with_environment_name, with_instance_of,
    with_moved_deployment, with_new_deployment_node, with_new_environment,
    with_new_infrastructure_node, with_new_instance,
};
pub use elements::{
    AddableType, ElementFields, ElementInModel, a_of, element_in, element_name_problem, type_label,
    with_details, with_element_fields, with_new_element,
};
pub use relationships::{
    RelationshipFields, RelationshipInModel, can_relate, relationship_in, with_new_relationship,
    with_reconnected_relationship, with_relationship_fields,
};

/// The longest name an element can have.
pub const ELEMENT_NAME_MAX: usize = NAME_MAX;

/// An element's or relationship's Structurizr details, as its properties show them: its own
/// tags, not the built-in ones, its link, its properties but its DSL identifier, and its
/// perspectives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details {
    pub labels: Vec<String>,
    pub url: Option<String>,
    pub properties: BTreeMap<String, String>,
    pub perspectives: Vec<Perspective>,
}

/// The tags Structurizr gives everything of a kind, which aren't typed.
pub(super) const BUILT_IN: [&str; 12] = [
    built_in_tags::ELEMENT,
    built_in_tags::RELATIONSHIP,
    built_in_tags::PERSON,
    built_in_tags::SOFTWARE_SYSTEM,
    built_in_tags::CONTAINER,
    built_in_tags::COMPONENT,
    built_in_tags::DEPLOYMENT_NODE,
    built_in_tags::INFRASTRUCTURE_NODE,
    built_in_tags::SOFTWARE_SYSTEM_INSTANCE,
    built_in_tags::CONTAINER_INSTANCE,
    built_in_tags::SYNCHRONOUS,
    built_in_tags::ASYNCHRONOUS,
];

/// The tags an element of each type is given, when it has none written.
pub const fn default_tags(t: ModelType) -> &'static [&'static str] {
    match t {
        ModelType::Person => &["Element", "Person"],
        ModelType::SoftwareSystem => &["Element", "Software System"],
        ModelType::Container => &["Element", "Container"],
        ModelType::Component => &["Element", "Component"],
        ModelType::CustomElement => &["Element"],
        ModelType::DeploymentNode => &["Element", "Deployment Node"],
        ModelType::InfrastructureNode => &["Element", "Infrastructure Node"],
        ModelType::SoftwareSystemInstance => &["Software System Instance"],
        ModelType::ContainerInstance => &["Container Instance"],
    }
}

pub(super) const RELATIONSHIP_TAGS: &str = "Relationship";

/// The lists of views of the model's elements.
pub(super) const VIEW_LISTS: [&str; 7] = [
    "systemLandscapeViews",
    "systemContextViews",
    "containerViews",
    "componentViews",
    "dynamicViews",
    "deploymentViews",
    "customViews",
];

pub(super) fn text<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(Value::as_str)
}

pub(super) fn trimmed(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

pub(super) const fn is_instance(t: ModelType) -> bool {
    matches!(
        t,
        ModelType::SoftwareSystemInstance | ModelType::ContainerInstance
    )
}

/// Whether `t` has a technology: a container, component, or node.
pub(super) const fn is_technical(t: ModelType) -> bool {
    matches!(
        t,
        ModelType::Container
            | ModelType::Component
            | ModelType::DeploymentNode
            | ModelType::InfrastructureNode
    )
}

pub(super) fn split_tags(tags: Option<&str>) -> Vec<String> {
    tags_of(tags)
}

pub(super) fn details_of(item: &Map<String, Value>) -> Details {
    let labels = split_tags(text(item, "tags"))
        .into_iter()
        .filter(|t| !BUILT_IN.contains(&t.as_str()))
        .collect();
    let properties = item
        .get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(k, _)| k.as_str() != DSL_IDENTIFIER_PROPERTY)
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
        .collect();
    let perspectives = item
        .get("perspectives")
        .and_then(|p| serde_json::from_value::<Vec<Perspective>>(p.clone()).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|p| Perspective {
            description: p.description.filter(|d| !d.is_empty()),
            ..p
        })
        .collect();
    Details {
        labels,
        url: text(item, "url").map(str::to_owned),
        properties,
        perspectives,
    }
}

/// The id after the highest number among the model's elements' and relationships' ids.
pub fn next_id(workspace: &Workspace) -> String {
    let index = index_model(workspace);
    let ids: HashSet<&str> = index
        .elements()
        .iter()
        .map(|e| e.id.as_str())
        .chain(
            index
                .relationships()
                .iter()
                .map(|r| r.relationship.item.id.as_str()),
        )
        .collect();
    let mut next = ids
        .iter()
        .filter_map(|id| id.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    while ids.contains(next.to_string().as_str()) {
        next += 1;
    }
    next.to_string()
}

/// Gives out ids after the model's highest, each once.
pub(super) struct Ids {
    pub(super) taken: HashSet<String>,
    next: u64,
}

impl Ids {
    pub(super) fn of(workspace: &Workspace) -> Self {
        let index = index_model(workspace);
        let taken: HashSet<String> = index
            .elements()
            .iter()
            .map(|e| e.id.clone())
            .chain(
                index
                    .relationships()
                    .iter()
                    .map(|r| r.relationship.item.id.clone()),
            )
            .collect();
        let next = next_id(workspace).parse().unwrap_or(1);
        Self { taken, next }
    }

    pub(super) fn take(&mut self) -> String {
        while self.taken.contains(&self.next.to_string()) {
            self.next += 1;
        }
        let id = self.next.to_string();
        self.next += 1;
        self.taken.insert(id.clone());
        id
    }
}

/// `name`, or it numbered, such as "Deployment Node 2", when `taken` has it.
pub(super) fn free_name(name: &str, taken: &HashSet<&str>) -> String {
    if !taken.contains(name) {
        return name.to_owned();
    }
    (2..=taken.len() + 2)
        .map(|n| format!("{name} {n}"))
        .find(|n| !taken.contains(n.as_str()))
        .unwrap_or_default()
}

/// `workspace` with `added` relationships on their sources.
pub(super) fn add_relationships(value: &mut Value, added: &[Value]) {
    each_element_mut(value, &mut |element| {
        let id = text(element, "id").unwrap_or_default().to_owned();
        let mine: Vec<Value> = added
            .iter()
            .filter(|r| r.get("sourceId").and_then(Value::as_str) == Some(id.as_str()))
            .cloned()
            .collect();
        if !mine.is_empty() {
            list_mut(element, "relationships").extend(mine);
        }
    });
}

/// Each of `added` included in every stored view that holds both its ends, unless it's hidden
/// there, so the views and the DSL written from them show it.
pub(super) fn relationships_in_views(value: &mut Value, added: &[Value]) {
    if added.is_empty() || value.get("views").is_none() {
        return;
    }
    let views = views_mut(value);
    for list in VIEW_LISTS.iter().filter(|l| **l != "dynamicViews") {
        let Some(items) = views.get_mut(*list).and_then(Value::as_array_mut) else {
            continue;
        };
        for view in items.iter_mut().filter_map(Value::as_object_mut) {
            let elements: HashSet<String> = view
                .get("elements")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|e| e.get("id").and_then(Value::as_str).map(str::to_owned))
                .collect();
            if elements.is_empty() {
                continue;
            }
            let hidden: HashSet<String> = view
                .get("properties")
                .and_then(|p| p.get(super::views::HIDDEN_RELATIONSHIPS_PROPERTY))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            let existing: HashSet<String> = view
                .get("relationships")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_owned))
                .collect();
            let extra: Vec<Value> = added
                .iter()
                .filter(|r| {
                    let s = r["sourceId"].as_str().unwrap_or_default();
                    let d = r["destinationId"].as_str().unwrap_or_default();
                    let id = r["id"].as_str().unwrap_or_default();
                    elements.contains(s)
                        && elements.contains(d)
                        && !existing.contains(id)
                        && !hidden.contains(&format!("{s}->{d}"))
                })
                .map(|r| json!({"id": r["id"]}))
                .collect();
            if !extra.is_empty() {
                list_mut(view, "relationships").extend(extra);
            }
        }
    }
}
