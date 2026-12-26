//! Deleting elements, relationships, and deployment environments from a model and its views.

use std::collections::HashSet;

use serde_json::Value;

use super::super::views::environment_named;
use super::super::walk::{each_element_mut, path_to, take_element, views_mut};
use super::super::{from_stored, to_stored};
use super::{VIEW_LISTS, is_instance};
use crate::Workspace;
use crate::index::{ModelType, index_model};

/// What a deletion took out of the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Deleted {
    pub workspace: Workspace,
    /// The elements deleted, what they held too, each with its name and type.
    pub elements: Vec<(String, String, ModelType)>,
    /// How many relationships went, those to and from the elements deleted too.
    pub relationships: usize,
    /// How many of those were copies implied from others.
    pub implied: usize,
}

impl Deleted {
    /// What was deleted, such as "Deleted Web, with 2 relationships."
    pub fn summary(&self) -> String {
        let names: Vec<&str> = self.elements.iter().map(|(_, n, _)| n.as_str()).collect();
        let own = self.relationships - self.implied;
        let relationships = match own {
            0 => String::new(),
            1 => "1 relationship".to_owned(),
            n => format!("{n} relationships"),
        };
        match (names.as_slice(), relationships.is_empty()) {
            ([], true) => "Nothing was deleted.".to_owned(),
            ([], false) => format!("Deleted {relationships}."),
            (names, true) => format!("Deleted {}.", list_of(names)),
            (names, false) => format!("Deleted {}, with {relationships}.", list_of(names)),
        }
    }
}

fn list_of(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// `workspace` without the environment `name`: its nodes, with everything deployed on them and
/// their relationships, and its deployment views.
pub fn without_environment(workspace: &Workspace, name: &str) -> Deleted {
    let nodes: Vec<String> = index_model(workspace)
        .elements()
        .iter()
        .filter(|e| {
            e.model_type == ModelType::DeploymentNode
                && e.parent_id.is_none()
                && environment_named(e.environment.as_deref()) == name
        })
        .map(|e| e.id.clone())
        .collect();
    let mut deleted = without_items(workspace, &nodes, &[]);
    if let Some(views) = deleted
        .workspace
        .views
        .as_mut()
        .and_then(|v| v.deployment_views.as_mut())
    {
        views.retain(|v| v.environment != name);
    }
    deleted
}

/// The views of `value` without what's gone, nor the views of what's gone, nor the filtered
/// views of those.
pub(super) fn without_in_views(
    value: &mut Value,
    gone: &HashSet<String>,
    gone_relationships: &HashSet<String>,
) {
    if value.get("views").is_none() {
        return;
    }
    let views = views_mut(value);
    let mut removed_keys: HashSet<String> = HashSet::new();
    let keep_ids = |list: &mut Value, drop: &HashSet<String>| {
        if let Some(items) = list.as_array_mut() {
            items.retain(|i| {
                let id = i.get("id").and_then(Value::as_str).or_else(|| i.as_str());
                !id.is_some_and(|id| drop.contains(id))
            });
        }
    };
    for list in VIEW_LISTS {
        let Some(items) = views.get_mut(list).and_then(Value::as_array_mut) else {
            continue;
        };
        items.retain(|view| {
            let scope = ["softwareSystemId", "containerId", "elementId"]
                .iter()
                .find_map(|k| view.get(*k).and_then(Value::as_str));
            if scope.is_some_and(|s| gone.contains(s)) {
                if let Some(key) = view.get("key").and_then(Value::as_str) {
                    removed_keys.insert(key.to_owned());
                }
                return false;
            }
            true
        });
        for view in items.iter_mut() {
            if let Some(e) = view.get_mut("elements") {
                keep_ids(e, gone);
            }
            if let Some(r) = view.get_mut("relationships") {
                keep_ids(r, gone_relationships);
            }
            for step in view
                .get_mut("animations")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(e) = step.get_mut("elements") {
                    keep_ids(e, gone);
                }
                if let Some(r) = step.get_mut("relationships") {
                    keep_ids(r, gone_relationships);
                }
            }
        }
    }
    if let Some(items) = views.get_mut("imageViews").and_then(Value::as_array_mut) {
        items.retain(|view| {
            let of_gone = view
                .get("elementId")
                .and_then(Value::as_str)
                .is_some_and(|e| gone.contains(e));
            if of_gone && let Some(key) = view.get("key").and_then(Value::as_str) {
                removed_keys.insert(key.to_owned());
            }
            !of_gone
        });
    }
    if let Some(items) = views.get_mut("filteredViews").and_then(Value::as_array_mut) {
        items.retain(|v| {
            !v.get("baseViewKey")
                .and_then(Value::as_str)
                .is_some_and(|k| removed_keys.contains(k))
        });
    }
}

/// `workspace` without the elements `element_ids`, with everything they hold, and without the
/// relationships `relationship_ids`, and each relationship to or from what's deleted, and each
/// copied from what's deleted. The instances deployed of what's deleted go too, and what's
/// deleted is taken out of every view, as are the views of it.
pub fn without_items(
    workspace: &Workspace,
    element_ids: &[String],
    relationship_ids: &[String],
) -> Deleted {
    let index = index_model(workspace);
    let holds = |id: &str, ancestor: &str| {
        let mut at = index.element(id);
        while let Some(entry) = at {
            if entry.id == ancestor {
                return true;
            }
            at = entry.parent_id.as_deref().and_then(|p| index.element(p));
        }
        false
    };
    let mut gone: HashSet<String> = index
        .elements()
        .iter()
        .filter(|e| element_ids.iter().any(|id| holds(&e.id, id)))
        .map(|e| e.id.clone())
        .collect();
    let deployed: Vec<String> = index
        .elements()
        .iter()
        .filter(|e| {
            is_instance(e.model_type) && e.instance_of.as_ref().is_some_and(|o| gone.contains(o))
        })
        .map(|e| e.id.clone())
        .collect();
    // Instances of what's deleted go, with what's on them, which is nothing.
    gone.extend(deployed);
    let mut gone_relationships: HashSet<String> = relationship_ids.iter().cloned().collect();
    for r in index.relationships().iter().map(|r| &r.relationship) {
        if gone.contains(&r.source_id) || gone.contains(&r.destination_id) {
            gone_relationships.insert(r.item.id.clone());
        }
    }
    let mut added = true;
    while added {
        added = false;
        for r in index.relationships().iter().map(|r| &r.relationship) {
            if r.linked_relationship_id
                .as_ref()
                .is_some_and(|l| gone_relationships.contains(l))
                && gone_relationships.insert(r.item.id.clone())
            {
                added = true;
            }
        }
    }
    let counted: Vec<&String> = gone_relationships
        .iter()
        .filter(|id| index.relationship(id).is_some())
        .collect();
    if gone.is_empty() && counted.is_empty() {
        return Deleted {
            workspace: workspace.clone(),
            elements: Vec::new(),
            relationships: 0,
            implied: 0,
        };
    }
    let mut value = to_stored(workspace);
    // Each element gone taken out, outermost first, so what they hold goes with them.
    let mut order: Vec<&String> = gone.iter().collect();
    order.sort_by_key(|id| path_to(&value, id).map_or(0, |p| p.len()));
    for id in order {
        let _ = take_element(&mut value, id);
    }
    each_element_mut(&mut value, &mut |element| {
        if let Some(list) = element
            .get_mut("relationships")
            .and_then(Value::as_array_mut)
        {
            list.retain(|r| {
                !r.get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| gone_relationships.contains(id))
            });
        }
    });
    without_in_views(&mut value, &gone, &gone_relationships);
    let implied = counted
        .iter()
        .filter(|id| {
            index
                .relationship(id)
                .is_some_and(|r| r.relationship.linked_relationship_id.is_some())
        })
        .count();
    let elements = index
        .elements()
        .iter()
        .filter(|e| gone.contains(&e.id))
        // Instances deployed of what's deleted go unnamed, but not those asked for.
        .filter(|e| element_ids.contains(&e.id) || !is_instance(e.model_type))
        .map(|e| (e.id.clone(), e.name.clone(), e.model_type))
        .collect();
    Deleted {
        workspace: from_stored(Some(&value)),
        elements,
        relationships: counted.len(),
        implied,
    }
}
