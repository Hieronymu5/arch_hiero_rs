//! Deployment environments, deployment and infrastructure nodes, and deployed instances.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::super::views::{
    deployment_groups_of, environment_in, environment_named, environments_of,
    same_deployment_groups, view_keys,
};
use super::super::walk::{
    NODE_LISTS, each_element_mut, element, element_mut, list_mut, model_mut, take_element,
    views_mut,
};
use super::super::{from_stored, to_stored};
use super::delete::without_in_views;
use super::{
    Ids, add_relationships, default_tags, free_name, is_instance, next_id, relationships_in_views,
    text,
};
use crate::Workspace;
use crate::index::{ModelType, index_model};
use crate::workspace::DSL_IDENTIFIER_PROPERTY;
use hiero_core::model::validate_name;

/// The names a new environment takes, the first free one, before "Environment 2" and on.
const ENVIRONMENT_NAMES: [&str; 3] = ["Production", "Staging", "Development"];

fn environments(workspace: &Workspace) -> Vec<String> {
    environments_of(workspace)
}

/// A name for a new deployment environment that the model hasn't.
pub fn new_environment_name(workspace: &Workspace) -> String {
    let taken = environments(workspace);
    if let Some(free) = ENVIRONMENT_NAMES
        .iter()
        .find(|n| !taken.iter().any(|t| t == *n))
    {
        return (*free).to_owned();
    }
    (2..=taken.len() + 2)
        .map(|n| format!("Environment {n}"))
        .find(|n| !taken.contains(n))
        .unwrap_or_default()
}

/// `workspace` with a new deployment environment named `name`, with its first deployment node,
/// as Structurizr keeps an environment only as the name on its top-level nodes, and the node's
/// id.
pub fn with_new_environment(workspace: &Workspace, name: &str) -> (Workspace, String) {
    let id = next_id(workspace);
    let mut value = to_stored(workspace);
    list_mut(model_mut(&mut value), "deploymentNodes").push(json!({
        "id": id,
        "name": "Deployment Node",
        "environment": name.trim(),
        "tags": default_tags(ModelType::DeploymentNode).join(","),
    }));
    (from_stored(Some(&value)), id)
}

/// Where a new deployment node goes: at the top of an environment, or in a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodePlace {
    Environment(String),
    Node(String),
}

/// `workspace` with a new deployment node, named "Deployment Node", or numbered after it when
/// that's taken where it goes, with its id. None when the node it goes in isn't in the model.
pub fn with_new_deployment_node(
    workspace: &Workspace,
    place: &NodePlace,
) -> Option<(Workspace, String)> {
    let index = index_model(workspace);
    let id = next_id(workspace);
    let tags = default_tags(ModelType::DeploymentNode).join(",");
    let mut value = to_stored(workspace);
    match place {
        NodePlace::Environment(environment) => {
            let taken: HashSet<&str> = index
                .elements()
                .iter()
                .filter(|e| {
                    e.model_type == ModelType::DeploymentNode
                        && e.parent_id.is_none()
                        && environment_named(e.environment.as_deref()) == *environment
                })
                .map(|e| e.name.as_str())
                .collect();
            list_mut(model_mut(&mut value), "deploymentNodes").push(json!({
                "id": id,
                "name": free_name("Deployment Node", &taken),
                "environment": environment,
                "tags": tags,
            }));
        }
        NodePlace::Node(parent) => {
            if index.element(parent).map(|e| e.model_type) != Some(ModelType::DeploymentNode) {
                return None;
            }
            let environment = environment_in(&index, parent).unwrap_or_default();
            let taken: HashSet<&str> = index
                .elements()
                .iter()
                .filter(|e| {
                    e.model_type == ModelType::DeploymentNode
                        && e.parent_id.as_deref() == Some(parent.as_str())
                })
                .map(|e| e.name.as_str())
                .collect();
            let node = json!({
                "id": id,
                "name": free_name("Deployment Node", &taken),
                "environment": environment,
                "tags": tags,
            });
            list_mut(element_mut(&mut value, parent)?, "children").push(node);
        }
    }
    Some((from_stored(Some(&value)), id))
}

/// `workspace` with a new infrastructure node in the deployment node `node`, named
/// "Infrastructure Node", or numbered after it, with its id. None when the node isn't in the
/// model.
pub fn with_new_infrastructure_node(
    workspace: &Workspace,
    node: &str,
) -> Option<(Workspace, String)> {
    let index = index_model(workspace);
    if index.element(node).map(|e| e.model_type) != Some(ModelType::DeploymentNode) {
        return None;
    }
    let id = next_id(workspace);
    let taken: HashSet<&str> = index
        .elements()
        .iter()
        .filter(|e| {
            e.model_type == ModelType::InfrastructureNode && e.parent_id.as_deref() == Some(node)
        })
        .map(|e| e.name.as_str())
        .collect();
    let mut value = to_stored(workspace);
    let infrastructure = json!({
        "id": id,
        "name": free_name("Infrastructure Node", &taken),
        "environment": environment_in(&index, node).unwrap_or_default(),
        "tags": default_tags(ModelType::InfrastructureNode).join(","),
    });
    list_mut(element_mut(&mut value, node)?, "infrastructureNodes").push(infrastructure);
    Some((from_stored(Some(&value)), id))
}

/// An instance being deployed again, as another thing's: its id, what it keeps, and its own
/// relationships.
struct Redeployed {
    id: String,
    fields: Map<String, Value>,
    relationships: Vec<Value>,
}

/// `workspace` with an instance of the container or software system `of` deployed on the node
/// `node`, numbered after the others of it there, with its id. As Structurizr does, it gains a
/// copy of each relationship between what it's an instance of and what another instance in its
/// environment is, each way. None when the node isn't in the model, or `of` isn't a container
/// or software system.
pub fn with_new_instance(
    workspace: &Workspace,
    node: &str,
    of: &str,
) -> Option<(Workspace, String)> {
    deploy(workspace, node, of, None)
}

fn deploy(
    workspace: &Workspace,
    node: &str,
    of: &str,
    existing: Option<Redeployed>,
) -> Option<(Workspace, String)> {
    let index = index_model(workspace);
    let what = index.element(of)?;
    if index.element(node).map(|e| e.model_type) != Some(ModelType::DeploymentNode)
        || !matches!(
            what.model_type,
            ModelType::Container | ModelType::SoftwareSystem
        )
    {
        return None;
    }
    let container = what.model_type == ModelType::Container;
    let environment = environment_in(&index, node).unwrap_or_default();
    let instance_id = index
        .elements()
        .iter()
        .filter(|e| e.parent_id.as_deref() == Some(node) && e.instance_of.as_deref() == Some(of))
        .count()
        + 1;
    let value_now = to_stored(workspace);
    let siblings_max = element(&value_now, node)
        .and_then(|n| {
            n.get(if container {
                "containerInstances"
            } else {
                "softwareSystemInstances"
            })
        })
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|i| {
            i.get(if container {
                "containerId"
            } else {
                "softwareSystemId"
            })
            .and_then(Value::as_str)
                == Some(of)
        })
        .map(|i| i.get("instanceId").and_then(Value::as_f64).unwrap_or(1.0) as usize)
        .max()
        .unwrap_or(0);
    let instance_number = siblings_max.max(instance_id - 1) + 1;
    let mut ids = Ids::of(workspace);
    if let Some(e) = &existing {
        ids.taken.remove(&e.id);
    }
    let id = existing
        .as_ref()
        .map_or_else(|| ids.take(), |e| e.id.clone());
    let mut groups = deployment_groups_of(&index, node);
    if let Some(e) = &existing {
        groups.extend(
            e.fields
                .get("deploymentGroups")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned),
        );
    }
    let others: Vec<&crate::index::ModelEntry> = index
        .elements()
        .iter()
        .filter(|e| {
            is_instance(e.model_type)
                && e.id != id
                && environment_in(&index, &e.id).as_deref() == Some(environment.as_str())
                && same_deployment_groups(&groups, &deployment_groups_of(&index, &e.id))
        })
        .collect();
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    let mut outgoing: Vec<Value> = Vec::new();
    let mut incoming: Vec<Value> = Vec::new();
    let copy = |ids: &mut Ids, from: &str, to: &str, r: &crate::workspace::Relationship| {
        let mut m = json!({
            "id": ids.take(),
            "sourceId": from,
            "destinationId": to,
            "linkedRelationshipId": r.item.id,
        });
        if let Some(d) = r.description.as_deref().filter(|d| !d.is_empty()) {
            m["description"] = json!(d);
        }
        if let Some(t) = r.technology.as_deref().filter(|t| !t.is_empty()) {
            m["technology"] = json!(t);
        }
        m
    };
    for other in &others {
        let other_of = other.instance_of.as_deref().unwrap_or_default();
        for r in index.relationships().iter().map(|r| &r.relationship) {
            let text = r.description.clone().unwrap_or_default();
            if r.source_id == of
                && r.destination_id == other_of
                && seen.insert((id.clone(), other.id.clone(), text.clone()))
            {
                outgoing.push(copy(&mut ids, &id, &other.id, r));
            }
            if r.source_id == other_of
                && r.destination_id == of
                && seen.insert((other.id.clone(), id.clone(), text))
            {
                incoming.push(copy(&mut ids, &other.id, &id, r));
            }
        }
    }
    let mut instance = existing
        .as_ref()
        .map(|e| e.fields.clone())
        .unwrap_or_default();
    instance.insert("id".into(), json!(id));
    instance.insert("environment".into(), json!(environment));
    instance.insert("instanceId".into(), json!(instance_number));
    let mut kept: Vec<Value> = existing
        .as_ref()
        .map(|e| e.relationships.clone())
        .unwrap_or_default();
    kept.extend(outgoing.iter().cloned());
    if !kept.is_empty() {
        instance.insert("relationships".into(), Value::Array(kept));
    }
    if container {
        instance.insert("containerId".into(), json!(of));
        instance.insert(
            "tags".into(),
            json!(default_tags(ModelType::ContainerInstance).join(",")),
        );
    } else {
        instance.insert("softwareSystemId".into(), json!(of));
        instance.insert(
            "tags".into(),
            json!(default_tags(ModelType::SoftwareSystemInstance).join(",")),
        );
    }
    let mut value = value_now;
    let list = if container {
        "containerInstances"
    } else {
        "softwareSystemInstances"
    };
    list_mut(element_mut(&mut value, node)?, list).push(Value::Object(instance));
    add_relationships(&mut value, &incoming);
    let mut replicated = outgoing;
    replicated.extend(incoming);
    relationships_in_views(&mut value, &replicated);
    Some((from_stored(Some(&value)), id))
}

/// What a new instance is an instance of, to start with: the model's first container, else
/// its first software system.
pub fn first_deployable(workspace: &Workspace) -> Option<String> {
    let index = index_model(workspace);
    let elements = index.elements();
    elements
        .iter()
        .find(|e| e.model_type == ModelType::Container)
        .or_else(|| {
            elements
                .iter()
                .find(|e| e.model_type == ModelType::SoftwareSystem)
        })
        .map(|e| e.id.clone())
}

/// `workspace` with the instance `id` made an instance of the container or software system
/// `of`, on the same node, keeping its id, description, and its own relationships: the copies
/// of what it was an instance of's relationships give way to those of `of`'s. The same
/// workspace when it's one of `of` already, or either isn't in the model.
pub fn with_instance_of(workspace: &Workspace, id: &str, of: &str) -> Workspace {
    let index = index_model(workspace);
    let (Some(entry), Some(what)) = (index.element(id), index.element(of)) else {
        return workspace.clone();
    };
    let Some(node) = entry.parent_id.clone() else {
        return workspace.clone();
    };
    if !is_instance(entry.model_type)
        || !matches!(
            what.model_type,
            ModelType::Container | ModelType::SoftwareSystem
        )
        || entry.instance_of.as_deref() == Some(of)
    {
        return workspace.clone();
    }
    // The copies to and from it go; it's taken off its node, then deployed there again.
    let mut value = to_stored(workspace);
    let mut removed: HashSet<String> = HashSet::new();
    each_element_mut(&mut value, &mut |element| {
        if let Some(list) = element
            .get_mut("relationships")
            .and_then(Value::as_array_mut)
        {
            list.retain(|r| {
                let copy = r.get("linkedRelationshipId").is_some()
                    && (r["sourceId"] == id || r["destinationId"] == id);
                if copy {
                    removed.insert(r["id"].as_str().unwrap_or_default().to_owned());
                }
                !copy
            });
        }
    });
    without_in_views(&mut value, &HashSet::new(), &removed);
    let Some(mut old) = take_element(&mut value, id) else {
        return workspace.clone();
    };
    let own: Vec<Value> = old
        .remove("relationships")
        .and_then(|r| r.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.get("linkedRelationshipId").is_none())
        .collect();
    for key in [
        "containerId",
        "softwareSystemId",
        "instanceId",
        "tags",
        "environment",
    ] {
        old.remove(key);
    }
    let detached = from_stored(Some(&value));
    deploy(
        &detached,
        &node,
        of,
        Some(Redeployed {
            id: id.to_owned(),
            fields: old,
            relationships: own,
        }),
    )
    .map_or_else(|| workspace.clone(), |(w, _)| w)
}

/// `workspace` with what's deployed `id` (an instance, an infrastructure node, or a deployment
/// node) moved onto the deployment node `to`, keeping its relationships, or, for a deployment
/// node, to the top of its environment when `to` is `None`. A moved instance is numbered after
/// the others of the same thing already there. The same workspace when it's there already, or
/// the move can't be made.
pub fn with_moved_deployment(workspace: &Workspace, id: &str, to: Option<&str>) -> Workspace {
    let index = index_model(workspace);
    let Some(entry) = index.element(id) else {
        return workspace.clone();
    };
    let list = match entry.model_type {
        ModelType::DeploymentNode => "children",
        ModelType::InfrastructureNode => "infrastructureNodes",
        ModelType::ContainerInstance => "containerInstances",
        ModelType::SoftwareSystemInstance => "softwareSystemInstances",
        _ => return workspace.clone(),
    };
    if entry.parent_id.as_deref() == to || (to.is_none() && list != "children") {
        return workspace.clone();
    }
    // Not inside itself.
    let mut at = to.map(str::to_owned);
    while let Some(a) = at {
        if a == id {
            return workspace.clone();
        }
        at = index.element(&a).and_then(|e| e.parent_id.clone());
    }
    if let Some(to) = to
        && index.element(to).map(|e| e.model_type) != Some(ModelType::DeploymentNode)
    {
        return workspace.clone();
    }
    let from_environment = environment_in(&index, id).unwrap_or_default();
    let mut value = to_stored(workspace);
    let Some(mut moved) = take_element(&mut value, id) else {
        return workspace.clone();
    };
    let Some(to) = to else {
        // A node at the top of the environment it was in.
        moved.insert("environment".into(), json!(from_environment));
        list_mut(model_mut(&mut value), "deploymentNodes").push(Value::Object(moved));
        return from_stored(Some(&value));
    };
    let environment = environment_in(&index, to).unwrap_or_default();
    if is_instance(entry.model_type) {
        let of_key = if entry.model_type == ModelType::ContainerInstance {
            "containerId"
        } else {
            "softwareSystemId"
        };
        let of = moved.get(of_key).cloned();
        let highest = element(&value, to)
            .and_then(|n| n.get(list))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|i| i.get(of_key) == of.as_ref())
            .map(|i| i.get("instanceId").and_then(Value::as_f64).unwrap_or(1.0) as u64)
            .max()
            .unwrap_or(0);
        moved.insert("instanceId".into(), json!(highest + 1));
    }
    moved.insert("environment".into(), json!(environment));
    match element_mut(&mut value, to) {
        Some(node) => list_mut(node, list).push(Value::Object(moved)),
        None => return workspace.clone(),
    }
    from_stored(Some(&value))
}

/// A name for a copy of the environment `name`: "Production Copy", or "Production Copy 2" on.
pub fn copy_environment_name(workspace: &Workspace, name: &str) -> String {
    let taken = environments(workspace);
    let taken: HashSet<&str> = taken.iter().map(String::as_str).collect();
    free_name(&format!("{name} Copy"), &taken)
}

/// `workspace` with a copy of the environment `name`, called `copy_name`: its nodes, the
/// infrastructure and instances on them, and the relationships between them, each with an id
/// of its own, and its deployment views, placing the copies where the originals are. Copies
/// keep no DSL identifier, as those are the originals'. The same workspace when there's no
/// such environment.
pub fn with_duplicated_environment(
    workspace: &Workspace,
    name: &str,
    copy_name: &str,
) -> Workspace {
    let value = to_stored(workspace);
    let originals: Vec<Value> = value
        .get("model")
        .and_then(|m| m.get("deploymentNodes"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|n| environment_named(n.get("environment").and_then(Value::as_str)) == name)
        .cloned()
        .collect();
    if originals.is_empty() {
        return workspace.clone();
    }
    let mut ids = Ids::of(workspace);
    let mut new_ids: HashMap<String, String> = HashMap::new();
    fn collect(node: &Value, ids: &mut Ids, new_ids: &mut HashMap<String, String>) {
        if let Some(id) = node.get("id").and_then(Value::as_str) {
            new_ids.insert(id.to_owned(), ids.take());
        }
        for list in &NODE_LISTS[1..] {
            for item in node
                .get(*list)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(id) = item.get("id").and_then(Value::as_str) {
                    new_ids.insert(id.to_owned(), ids.take());
                }
            }
        }
        for child in node
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            collect(child, ids, new_ids);
        }
    }
    for node in &originals {
        collect(node, &mut ids, &mut new_ids);
    }
    fn without_identifier(item: &mut Map<String, Value>) {
        if let Some(properties) = item.get_mut("properties").and_then(Value::as_object_mut) {
            properties.remove(DSL_IDENTIFIER_PROPERTY);
            if properties.is_empty() {
                item.remove("properties");
            }
        }
    }
    fn copy(
        item: &Value,
        copy_name: &str,
        ids: &mut Ids,
        new_ids: &HashMap<String, String>,
    ) -> Value {
        let mut m = item.as_object().cloned().unwrap_or_default();
        without_identifier(&mut m);
        let id = m
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        m.insert("id".into(), json!(new_ids.get(&id).cloned().unwrap_or(id)));
        m.insert("environment".into(), json!(copy_name));
        if let Some(rs) = m.get_mut("relationships").and_then(Value::as_array_mut) {
            for r in rs.iter_mut().filter_map(Value::as_object_mut) {
                without_identifier(r);
                r.insert("id".into(), json!(ids.take()));
                for end in ["sourceId", "destinationId"] {
                    if let Some(new) = r
                        .get(end)
                        .and_then(Value::as_str)
                        .and_then(|e| new_ids.get(e))
                    {
                        r.insert(end.into(), json!(new));
                    }
                }
            }
        }
        for list in &NODE_LISTS {
            if let Some(items) = m.get(*list).and_then(Value::as_array).cloned() {
                m.insert(
                    (*list).into(),
                    Value::Array(
                        items
                            .iter()
                            .map(|i| copy(i, copy_name, ids, new_ids))
                            .collect(),
                    ),
                );
            }
        }
        Value::Object(m)
    }
    let copies: Vec<Value> = originals
        .iter()
        .map(|n| copy(n, copy_name, &mut ids, &new_ids))
        .collect();
    let mut value = value;
    list_mut(model_mut(&mut value), "deploymentNodes").extend(copies);
    // Its deployment views, laid out as the originals are.
    let mut taken = view_keys(workspace);
    let view_copies: Vec<Value> = value
        .get("views")
        .and_then(|v| v.get("deploymentViews"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| v.get("environment").and_then(Value::as_str) == Some(name))
        .map(|v| {
            let mut m = v.as_object().cloned().unwrap_or_default();
            let base = format!("{}-copy", text(&m, "key").unwrap_or_default());
            let mut key = base.clone();
            let mut n = 2;
            while taken.contains(&key) {
                key = format!("{base}-{n}");
                n += 1;
            }
            taken.insert(key.clone());
            m.insert("key".into(), json!(key));
            m.insert("environment".into(), json!(copy_name));
            let elements: Vec<Value> = m
                .get("elements")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|e| {
                    let new = new_ids.get(e.get("id")?.as_str()?)?;
                    let mut e = e.clone();
                    e["id"] = json!(new);
                    Some(e)
                })
                .collect();
            m.insert("elements".into(), Value::Array(elements));
            m.insert("relationships".into(), Value::Array(Vec::new()));
            Value::Object(m)
        })
        .collect();
    if !view_copies.is_empty() {
        list_mut(views_mut(&mut value), "deploymentViews").extend(view_copies);
    }
    from_stored(Some(&value))
}

/// Why an environment can't be named `to` in place of `from`, if it can't.
pub fn environment_name_problem(workspace: &Workspace, from: &str, to: &str) -> Option<String> {
    let name = to.trim();
    if let Err(problem) = validate_name(name) {
        return Some(problem.to_owned());
    }
    let taken = environments(workspace)
        .iter()
        .any(|e| e == name && e != from);
    taken.then(|| format!("There’s an environment called {name} already."))
}

/// `workspace` with the environment `from` called `to`: on everything deployed in it, and on
/// its deployment views. The same workspace when nothing changed.
pub fn with_environment_name(workspace: &Workspace, from: &str, to: &str) -> Workspace {
    let name = to.trim();
    if name == from {
        return workspace.clone();
    }
    let mut value = to_stored(workspace);
    fn rename(node: &mut Value, name: &str) {
        if let Some(m) = node.as_object_mut() {
            m.insert("environment".into(), json!(name));
            for list in &NODE_LISTS {
                for item in m
                    .get_mut(*list)
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    rename(item, name);
                }
            }
        }
    }
    if let Some(nodes) = value
        .get_mut("model")
        .and_then(|m| m.get_mut("deploymentNodes"))
        .and_then(Value::as_array_mut)
    {
        for node in nodes {
            if environment_named(node.get("environment").and_then(Value::as_str)) == from {
                rename(node, name);
            }
        }
    }
    if let Some(views) = value
        .get_mut("views")
        .and_then(|v| v.get_mut("deploymentViews"))
        .and_then(Value::as_array_mut)
    {
        for view in views {
            if view.get("environment").and_then(Value::as_str) == Some(from) {
                view["environment"] = json!(name);
            }
        }
    }
    from_stored(Some(&value))
}
