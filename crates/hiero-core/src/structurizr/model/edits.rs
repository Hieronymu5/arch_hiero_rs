//! Changes to a C4 model's elements and relationships, made in its workspace: each gives a new
//! workspace, so a change is undone by going back to the one before. They work on the
//! workspace's JSON, as the prototype's `model-edits.ts` does, and read the model through its
//! index.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::views::{
    deployment_groups_of, environment_in, environment_named, is_deployment_type,
    same_deployment_groups,
};
use super::walk::{
    NODE_LISTS, each_element_mut, each_relationship_mut, element, element_mut, list_mut, model_mut,
    path_to, take_element, views_mut,
};
use super::{from_stored, to_stored};
use crate::model::{NAME_MAX, validate_name};
use crate::structurizr::Workspace;
use crate::structurizr::index::{ModelIndex, ModelType, index_model};
use crate::structurizr::style::tags_of;
use crate::structurizr::workspace::{
    DSL_IDENTIFIER_PROPERTY, InteractionStyle, Perspective, built_in_tags,
};

/// What can be changed about an element besides its Structurizr details.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElementFields {
    pub name: String,
    pub description: Option<String>,
    /// A container's, component's, or node's technology, or a custom element's type line.
    pub technology: Option<String>,
    pub group: Option<String>,
}

/// What can be changed about a relationship besides its Structurizr details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipFields {
    pub description: Option<String>,
    pub technology: Option<String>,
    pub interaction_style: InteractionStyle,
}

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

impl Eq for Perspective {}

/// An element of the model, as its properties show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementInModel {
    pub model_type: ModelType,
    pub fields: ElementFields,
    pub details: Details,
}

/// A relationship of the model, as its properties show it, with the names of what it joins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipInModel {
    pub source_id: String,
    pub destination_id: String,
    pub source_name: String,
    pub destination_name: String,
    pub fields: RelationshipFields,
    pub details: Details,
}

/// The tags Structurizr gives everything of a kind, which aren't typed.
const BUILT_IN: [&str; 12] = [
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

const RELATIONSHIP_TAGS: &str = "Relationship";

fn text<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(Value::as_str)
}

fn trimmed(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

const fn is_instance(t: ModelType) -> bool {
    matches!(
        t,
        ModelType::SoftwareSystemInstance | ModelType::ContainerInstance
    )
}

/// Whether `t` has a technology: a container, component, or node.
const fn is_technical(t: ModelType) -> bool {
    matches!(
        t,
        ModelType::Container
            | ModelType::Component
            | ModelType::DeploymentNode
            | ModelType::InfrastructureNode
    )
}

/// "a person", "a software system", and so on.
pub const fn a_of(t: ModelType) -> &'static str {
    match t {
        ModelType::Person => "a person",
        ModelType::SoftwareSystem => "a software system",
        ModelType::Container => "a container",
        ModelType::Component => "a component",
        ModelType::DeploymentNode => "a deployment node",
        ModelType::InfrastructureNode => "an infrastructure node",
        _ => "an element",
    }
}

/// What an element of each type is called, such as "Software System".
pub const fn type_label(t: ModelType) -> &'static str {
    match t {
        ModelType::Person => "Person",
        ModelType::SoftwareSystem => "Software System",
        ModelType::Container => "Container",
        ModelType::Component => "Component",
        ModelType::CustomElement => "Element",
        ModelType::DeploymentNode => "Deployment Node",
        ModelType::InfrastructureNode => "Infrastructure Node",
        ModelType::SoftwareSystemInstance => "Software System Instance",
        ModelType::ContainerInstance => "Container Instance",
    }
}

fn split_tags(tags: Option<&str>) -> Vec<String> {
    tags_of(tags)
}

fn details_of(item: &Map<String, Value>) -> Details {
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

/// The element `id` of `workspace`, as its properties show it. None when there's none, or
/// it's an instance, which is shown as what it's an instance of.
pub fn element_in(workspace: &Workspace, id: &str) -> Option<ElementInModel> {
    let index = index_model(workspace);
    let entry = index.element(id)?;
    if is_instance(entry.model_type) {
        return None;
    }
    let value = to_stored(workspace);
    let item = element(&value, id)?;
    let technology = if entry.model_type == ModelType::CustomElement {
        text(item, "metadata")
    } else {
        text(item, "technology")
    };
    Some(ElementInModel {
        model_type: entry.model_type,
        fields: ElementFields {
            name: text(item, "name").unwrap_or_default().to_owned(),
            description: trimmed(text(item, "description")),
            technology: trimmed(technology),
            group: trimmed(text(item, "group")),
        },
        details: details_of(item),
    })
}

/// The relationship `id` of `workspace`, as its properties show it.
pub fn relationship_in(workspace: &Workspace, id: &str) -> Option<RelationshipInModel> {
    let index = index_model(workspace);
    let entry = index.relationship(id)?;
    let r = &entry.relationship;
    let name_of = |e: &str| {
        index
            .element(e)
            .map_or_else(|| e.to_owned(), |x| x.name.clone())
    };
    let style = r.interaction_style.unwrap_or(
        if entry.tags.iter().any(|t| t == built_in_tags::ASYNCHRONOUS) {
            InteractionStyle::Asynchronous
        } else {
            InteractionStyle::Synchronous
        },
    );
    let value = serde_json::to_value(r).unwrap_or_default();
    Some(RelationshipInModel {
        source_id: r.source_id.clone(),
        destination_id: r.destination_id.clone(),
        source_name: name_of(&r.source_id),
        destination_name: name_of(&r.destination_id),
        fields: RelationshipFields {
            description: trimmed(r.description.as_deref()),
            technology: trimmed(r.technology.as_deref()),
            interaction_style: style,
        },
        details: details_of(value.as_object().unwrap_or(&Map::new())),
    })
}

/// Why `name` can't be element `id`'s, or None when it can: it's blank, too long, or another
/// element of the same type in the same place has it, which Structurizr doesn't allow.
pub fn element_name_problem(workspace: &Workspace, id: &str, name: &str) -> Option<String> {
    let trimmed = name.trim();
    if let Err(problem) = validate_name(trimmed) {
        return Some(problem.to_owned());
    }
    let index = index_model(workspace);
    let me = index.element(id);
    // Top-level deployment nodes are in their environment, so the same name can be in each.
    let environment = |e: Option<&crate::structurizr::index::ModelEntry>| {
        e.filter(|e| e.model_type == ModelType::DeploymentNode && e.parent_id.is_none())
            .map(|e| environment_named(e.environment.as_deref()))
    };
    let clash = index.elements().iter().any(|other| {
        other.id != id
            && Some(other.model_type) == me.map(|m| m.model_type)
            && other.parent_id == me.and_then(|m| m.parent_id.clone())
            && environment(Some(other)) == environment(me)
            && other.name == trimmed
    });
    clash.then(|| {
        format!(
            "There’s already {} called {trimmed} there.",
            a_of(me.map_or(ModelType::CustomElement, |m| m.model_type))
        )
    })
}

/// `workspace` with element `id`'s fields as `fields`, each left out when blank: a container's,
/// component's, or node's technology, or a custom element's type line, which people and
/// systems haven't.
pub fn with_element_fields(workspace: &Workspace, id: &str, fields: &ElementFields) -> Workspace {
    let index = index_model(workspace);
    let Some(t) = index.element(id).map(|e| e.model_type) else {
        return workspace.clone();
    };
    let technology_key = if t == ModelType::CustomElement {
        Some("metadata")
    } else if is_technical(t) {
        Some("technology")
    } else {
        None
    };
    let mut value = to_stored(workspace);
    if let Some(e) = element_mut(&mut value, id) {
        for key in ["description", "technology", "metadata", "group"] {
            e.remove(key);
        }
        e.insert("name".into(), json!(fields.name.trim()));
        if let Some(d) = trimmed(fields.description.as_deref()) {
            e.insert("description".into(), json!(d));
        }
        if let (Some(key), Some(t)) = (technology_key, trimmed(fields.technology.as_deref())) {
            e.insert(key.into(), json!(t));
        }
        if let Some(g) = trimmed(fields.group.as_deref()) {
            e.insert("group".into(), json!(g));
        }
    }
    from_stored(Some(&value))
}

/// The relationships copied from `id`, and those copied from them, on and on.
fn copies_of(index: &ModelIndex, id: &str) -> HashSet<String> {
    let mut linked: HashSet<String> = HashSet::from([id.to_owned()]);
    let mut added = true;
    while added {
        added = false;
        for r in index.relationships() {
            let r = &r.relationship;
            if let Some(l) = &r.linked_relationship_id
                && linked.contains(l)
                && linked.insert(r.item.id.clone())
            {
                added = true;
            }
        }
    }
    linked
}

/// `workspace` with relationship `id`'s fields as `fields`, each left out when blank. Those
/// copied from it, on and on, take its description and technology too.
pub fn with_relationship_fields(
    workspace: &Workspace,
    id: &str,
    fields: &RelationshipFields,
) -> Workspace {
    let index = index_model(workspace);
    let linked = copies_of(&index, id);
    let description = trimmed(fields.description.as_deref());
    let technology = trimmed(fields.technology.as_deref());
    let asynchronous = fields.interaction_style == InteractionStyle::Asynchronous;
    let mut value = to_stored(workspace);
    each_relationship_mut(&mut value, &mut |r| {
        let rid = text(r, "id").unwrap_or_default().to_owned();
        if !linked.contains(&rid) {
            return;
        }
        r.remove("description");
        r.remove("technology");
        if let Some(d) = &description {
            r.insert("description".into(), json!(d));
        }
        if let Some(t) = &technology {
            r.insert("technology".into(), json!(t));
        }
        if rid == id {
            // The built-in tag that says which it is, in place of the other.
            let swapped: Vec<String> = split_tags(text(r, "tags"))
                .into_iter()
                .map(|t| {
                    if t == built_in_tags::SYNCHRONOUS || t == built_in_tags::ASYNCHRONOUS {
                        if asynchronous {
                            built_in_tags::ASYNCHRONOUS.to_owned()
                        } else {
                            built_in_tags::SYNCHRONOUS.to_owned()
                        }
                    } else {
                        t
                    }
                })
                .collect();
            if !swapped.is_empty() {
                r.insert("tags".into(), json!(swapped.join(",")));
            }
            r.insert(
                "interactionStyle".into(),
                json!(fields.interaction_style.as_str()),
            );
        }
    });
    from_stored(Some(&value))
}

/// `workspace` with item `id`'s Structurizr details as `details`: its own tags after the
/// built-in ones it has, its link, its properties, keeping its DSL identifier, and its
/// perspectives.
pub fn with_details(workspace: &Workspace, id: &str, details: &Details) -> Workspace {
    let index = index_model(workspace);
    let relationship = index.relationship(id).is_some();
    let model_type = index.element(id).map(|e| e.model_type);
    let apply = |item: &mut Map<String, Value>, defaults: &[&str]| {
        let built_in: Vec<String> = split_tags(text(item, "tags"))
            .into_iter()
            .filter(|t| BUILT_IN.contains(&t.as_str()))
            .collect();
        let mut tags: Vec<String> = if built_in.is_empty() {
            defaults.iter().map(|t| (*t).to_owned()).collect()
        } else {
            built_in
        };
        tags.extend(details.labels.iter().cloned());
        let identifier = item
            .get("properties")
            .and_then(|p| p.get(DSL_IDENTIFIER_PROPERTY))
            .cloned();
        let mut properties: Map<String, Value> = Map::new();
        if let Some(i) = identifier {
            properties.insert(DSL_IDENTIFIER_PROPERTY.into(), i);
        }
        for (k, v) in &details.properties {
            properties.insert(k.clone(), json!(v));
        }
        for key in ["tags", "url", "properties", "perspectives"] {
            item.remove(key);
        }
        item.insert("tags".into(), json!(tags.join(",")));
        if let Some(url) = details.url.as_deref().filter(|u| !u.is_empty()) {
            item.insert("url".into(), json!(url));
        }
        if !properties.is_empty() {
            item.insert("properties".into(), Value::Object(properties));
        }
        if !details.perspectives.is_empty() {
            let perspectives: Vec<Value> = details
                .perspectives
                .iter()
                .map(|p| {
                    let mut m = Map::new();
                    m.insert("name".into(), json!(p.name));
                    m.insert(
                        "description".into(),
                        json!(p.description.clone().unwrap_or_default()),
                    );
                    if let Some(v) = p.value.as_deref().filter(|v| !v.is_empty()) {
                        m.insert("value".into(), json!(v));
                    }
                    if let Some(u) = p.url.as_deref().filter(|u| !u.is_empty()) {
                        m.insert("url".into(), json!(u));
                    }
                    Value::Object(m)
                })
                .collect();
            item.insert("perspectives".into(), Value::Array(perspectives));
        }
    };
    let mut value = to_stored(workspace);
    if relationship {
        each_relationship_mut(&mut value, &mut |r| {
            if text(r, "id") == Some(id) {
                apply(r, &[RELATIONSHIP_TAGS]);
            }
        });
    } else if let Some(e) = element_mut(&mut value, id) {
        apply(
            e,
            default_tags(model_type.unwrap_or(ModelType::CustomElement)),
        );
    }
    from_stored(Some(&value))
}

/// The kinds of element that can be added to a C4 model outside deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddableType {
    Person,
    SoftwareSystem,
    Container,
    Component,
    CustomElement,
}

impl AddableType {
    pub const fn model_type(self) -> ModelType {
        match self {
            Self::Person => ModelType::Person,
            Self::SoftwareSystem => ModelType::SoftwareSystem,
            Self::Container => ModelType::Container,
            Self::Component => ModelType::Component,
            Self::CustomElement => ModelType::CustomElement,
        }
    }

    /// The name a new one is given.
    pub const fn new_name(self) -> &'static str {
        match self {
            Self::Person => "Person",
            Self::SoftwareSystem => "Software System",
            Self::Container => "Container",
            Self::Component => "Component",
            Self::CustomElement => "Element",
        }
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
struct Ids {
    taken: HashSet<String>,
    next: u64,
}

impl Ids {
    fn of(workspace: &Workspace) -> Self {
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

    fn take(&mut self) -> String {
        while self.taken.contains(&self.next.to_string()) {
            self.next += 1;
        }
        let id = self.next.to_string();
        self.next += 1;
        self.taken.insert(id.clone());
        id
    }
}

/// `name`, or it numbered, such as "Container 2", so no element of `t` in `parent` has it.
fn unique_name(index: &ModelIndex, t: ModelType, parent: Option<&str>, name: &str) -> String {
    let taken: HashSet<&str> = index
        .elements()
        .iter()
        .filter(|e| e.model_type == t && e.parent_id.as_deref() == parent)
        .map(|e| e.name.as_str())
        .collect();
    let base = if name.trim().is_empty() {
        "Element"
    } else {
        name.trim()
    };
    free_name(base, &taken)
}

/// `name`, or it numbered, such as "Deployment Node 2", when `taken` has it.
fn free_name(name: &str, taken: &HashSet<&str>) -> String {
    if !taken.contains(name) {
        return name.to_owned();
    }
    (2..=taken.len() + 2)
        .map(|n| format!("{name} {n}"))
        .find(|n| !taken.contains(n.as_str()))
        .unwrap_or_default()
}

/// `workspace` with a new element of `t` named after `name`, or after it numbered when that's
/// taken there: a container in the system `parent`, a component in the container `parent`, and
/// anything else at the top of the model. With its id. None when the parent isn't in the
/// model.
pub fn with_new_element(
    workspace: &Workspace,
    t: AddableType,
    name: &str,
    parent: Option<&str>,
) -> Option<(Workspace, String)> {
    let index = index_model(workspace);
    let id = next_id(workspace);
    let model_type = t.model_type();
    let parent = match t {
        AddableType::Container | AddableType::Component => parent,
        _ => None,
    };
    let element = json!({
        "id": id,
        "name": unique_name(&index, model_type, parent, name),
        "tags": default_tags(model_type).join(","),
    });
    let mut value = to_stored(workspace);
    match t {
        AddableType::Person | AddableType::SoftwareSystem | AddableType::CustomElement => {
            let list = match t {
                AddableType::Person => "people",
                AddableType::SoftwareSystem => "softwareSystems",
                _ => "customElements",
            };
            list_mut(model_mut(&mut value), list).push(element);
        }
        AddableType::Container | AddableType::Component => {
            let wanted = if t == AddableType::Container {
                ModelType::SoftwareSystem
            } else {
                ModelType::Container
            };
            let parent = parent?;
            if index.element(parent).map(|e| e.model_type) != Some(wanted) {
                return None;
            }
            let holder = element_mut(&mut value, parent)?;
            let list = if t == AddableType::Container {
                "containers"
            } else {
                "components"
            };
            list_mut(holder, list).push(element);
        }
    }
    Some((from_stored(Some(&value)), id))
}

/// Whether Structurizr allows a relationship from an element of type `source` to one of type
/// `destination`. Relationships between deployed instances, or between a deployment node and
/// an instance, aren't allowed: those between instances come from the model's relationships
/// between what they're instances of.
pub const fn can_relate(source: ModelType, destination: ModelType) -> bool {
    matches!(source, ModelType::CustomElement)
        || matches!(destination, ModelType::CustomElement)
        || (source.is_static() && destination.is_static())
        || (matches!(source, ModelType::DeploymentNode)
            && matches!(
                destination,
                ModelType::DeploymentNode | ModelType::InfrastructureNode
            ))
        || (matches!(source, ModelType::InfrastructureNode) && is_deployment_type(destination))
        || (is_instance(source) && matches!(destination, ModelType::InfrastructureNode))
}

fn is_inside(index: &ModelIndex, inner: &str, outer: &str) -> bool {
    let mut at = index.element(inner);
    while let Some(entry) = at {
        if entry.parent_id.as_deref() == Some(outer) {
            return true;
        }
        at = entry.parent_id.as_deref().and_then(|p| index.element(p));
    }
    false
}

fn lineage(index: &ModelIndex, id: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut at = index.element(id);
    while let Some(entry) = at {
        ids.push(entry.id.clone());
        at = entry.parent_id.as_deref().and_then(|p| index.element(p));
    }
    ids
}

/// `workspace` with `added` relationships on their sources.
fn add_relationships(value: &mut Value, added: &[Value]) {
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

/// The lists of views of the model's elements.
const VIEW_LISTS: [&str; 7] = [
    "systemLandscapeViews",
    "systemContextViews",
    "containerViews",
    "componentViews",
    "dynamicViews",
    "deploymentViews",
    "customViews",
];

/// Each of `added` included in every stored view that holds both its ends, unless it's hidden
/// there, so the views and the DSL written from them show it.
fn relationships_in_views(value: &mut Value, added: &[Value]) {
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

/// `workspace` with a new relationship from `source` to `destination`, with its id, or why
/// there can't be one: either end isn't in the model, both are the same, one is inside the
/// other, Structurizr doesn't allow one between their types or across environments, or
/// there's one between them already without a description, as Structurizr allows only one
/// with each description.
///
/// One between static elements also adds the relationships it implies between what they're
/// in, as Structurizr's default strategy does, and copies each onto the instances deployed of
/// its ends in the same environment and deployment group; each new one is included in the
/// stored views that hold both its ends.
pub fn with_new_relationship(
    workspace: &Workspace,
    source: &str,
    destination: &str,
    description: Option<&str>,
) -> Result<(Workspace, String), String> {
    let index = index_model(workspace);
    let description = trimmed(description);
    if let Some(problem) =
        relationship_problem(&index, source, destination, description.as_deref(), None)
    {
        return Err(problem);
    }
    let mut ids = Ids::of(workspace);
    let id = ids.take();
    let mut relationship = json!({
        "id": id,
        "sourceId": source,
        "destinationId": destination,
        "tags": RELATIONSHIP_TAGS,
    });
    if let Some(text) = &description {
        relationship["description"] = json!(text);
    }
    Ok((insert_relationship(workspace, relationship, ids), id))
}

/// Why there can't be a relationship from `source` to `destination` described as
/// `description`, or None when there can; `moving` names one being reconnected there, which
/// with its copies doesn't count as one already between them.
fn relationship_problem(
    index: &ModelIndex,
    source: &str,
    destination: &str,
    description: Option<&str>,
    moving: Option<&str>,
) -> Option<String> {
    let (Some(s), Some(d)) = (index.element(source), index.element(destination)) else {
        return Some("Relationships join elements of the model.".into());
    };
    if source == destination {
        return Some("An element can’t have a relationship with itself.".into());
    }
    if is_inside(index, source, destination) || is_inside(index, destination, source) {
        return Some(format!(
            "{} and {} can’t have a relationship, as one is inside the other.",
            s.name, d.name
        ));
    }
    if is_instance(s.model_type) && is_instance(d.model_type) {
        return Some(if s.instance_of == d.instance_of {
            format!(
                "Instances of {} can’t have a relationship with each other.",
                s.name
            )
        } else if moving.is_some() {
            "Relationships between deployed instances come from the model: reconnect the relationship in the model instead."
                .into()
        } else {
            format!(
                "Relationships between deployed instances come from the model: add a relationship from {} to {} in the model instead.",
                s.name, d.name
            )
        });
    }
    if (s.model_type == ModelType::DeploymentNode && is_instance(d.model_type))
        || (is_instance(s.model_type) && d.model_type == ModelType::DeploymentNode)
    {
        return Some(
            "A deployment node can’t have a relationship with a deployed instance.".into(),
        );
    }
    if !can_relate(s.model_type, d.model_type) {
        return Some(
            "A deployed element can only have relationships with other deployed elements in the same environment."
                .into(),
        );
    }
    if is_deployment_type(s.model_type)
        && is_deployment_type(d.model_type)
        && environment_in(index, source) != environment_in(index, destination)
    {
        return Some(
            "Deployed elements in different environments can’t have a relationship.".into(),
        );
    }
    let description = trimmed(description);
    let already = index.relationships().iter().any(|r| {
        let r = &r.relationship;
        moving.is_none_or(|m| r.item.id != m && r.linked_relationship_id.as_deref() != Some(m))
            && r.source_id == source
            && r.destination_id == destination
            && trimmed(r.description.as_deref()) == description
    });
    if !already {
        return None;
    }
    Some(match &description {
        None if moving.is_none() => format!(
            "There’s already a relationship from {} to {} without a description: describe it, then draw another.",
            s.name, d.name
        ),
        None => format!(
            "There’s already a relationship from {} to {}.",
            s.name, d.name
        ),
        Some(text) => format!(
            "There’s already a relationship from {} to {} described as “{text}”.",
            s.name, d.name
        ),
    })
}

/// `workspace` with the relationship `relationship` (its stored JSON, with its id) added to
/// its source, with the relationships it implies between what its ends are in, as
/// Structurizr's default strategy does, and its copies onto the instances deployed of its ends
/// in the same environment and deployment group, their ids from `ids`; each is included in the
/// stored views that hold both its ends.
fn insert_relationship(workspace: &Workspace, relationship: Value, mut ids: Ids) -> Workspace {
    let index = index_model(workspace);
    let text_of = |key: &str| relationship[key].as_str().unwrap_or_default().to_owned();
    let (id, source, destination) = (text_of("id"), text_of("sourceId"), text_of("destinationId"));
    let (source, destination) = (source.as_str(), destination.as_str());
    ids.taken.insert(id.clone());
    let description = trimmed(relationship["description"].as_str());
    let (Some(s), Some(d)) = (index.element(source), index.element(destination)) else {
        return workspace.clone();
    };
    let mut added: Vec<Value> = vec![relationship.clone()];
    if s.model_type.is_static() && d.model_type.is_static() {
        let existing: Vec<&crate::structurizr::workspace::Relationship> = index
            .relationships()
            .iter()
            .map(|r| &r.relationship)
            .collect();
        let mut pairs: HashSet<(String, String)> = existing
            .iter()
            .map(|r| (r.source_id.clone(), r.destination_id.clone()))
            .collect();
        pairs.insert((source.to_owned(), destination.to_owned()));
        let sources = lineage(&index, source);
        let destinations = lineage(&index, destination);
        let mut statics: Vec<Value> = vec![relationship];
        for src in &sources {
            for dst in &destinations {
                if destinations.contains(src)
                    || sources.contains(dst)
                    || !pairs.insert((src.clone(), dst.clone()))
                {
                    continue;
                }
                let mut implied = json!({
                    "id": ids.take(),
                    "sourceId": src,
                    "destinationId": dst,
                    "tags": RELATIONSHIP_TAGS,
                    "linkedRelationshipId": id,
                });
                if let Some(text) = &description {
                    implied["description"] = json!(text);
                }
                added.push(implied.clone());
                statics.push(implied);
            }
        }
        // Each new one copied onto the instances deployed of its ends.
        struct Deployed {
            id: String,
            of: String,
            environment: Option<String>,
            groups: BTreeSet<String>,
        }
        let instances: Vec<Deployed> = index
            .elements()
            .iter()
            .filter(|e| is_instance(e.model_type))
            .map(|e| Deployed {
                id: e.id.clone(),
                of: e.instance_of.clone().unwrap_or_default(),
                environment: environment_in(&index, &e.id),
                groups: deployment_groups_of(&index, &e.id),
            })
            .collect();
        let mut described: HashSet<(String, String, String)> = existing
            .iter()
            .map(|r| {
                (
                    r.source_id.clone(),
                    r.destination_id.clone(),
                    r.description.clone().unwrap_or_default(),
                )
            })
            .collect();
        for st in &statics {
            let (ss, sd) = (
                st["sourceId"].as_str().unwrap_or_default(),
                st["destinationId"].as_str().unwrap_or_default(),
            );
            let text = st["description"].as_str().unwrap_or_default();
            for from in instances.iter().filter(|i| i.of == ss) {
                for to in &instances {
                    if to.of != sd
                        || from.id == to.id
                        || from.environment != to.environment
                        || !same_deployment_groups(&from.groups, &to.groups)
                        || !described.insert((from.id.clone(), to.id.clone(), text.to_owned()))
                    {
                        continue;
                    }
                    let mut copy = json!({
                        "id": ids.take(),
                        "sourceId": from.id,
                        "destinationId": to.id,
                        "linkedRelationshipId": st["id"],
                    });
                    if !text.is_empty() {
                        copy["description"] = json!(text);
                    }
                    added.push(copy);
                }
            }
        }
    }
    let mut value = to_stored(workspace);
    add_relationships(&mut value, &added);
    relationships_in_views(&mut value, &added);
    from_stored(Some(&value))
}

/// `workspace` with the relationship `id` moved to join `source` and `destination`, keeping
/// its id, description, technology, tags, properties, and perspectives, and on each view that
/// still shows it, its line style and where its caption is; its corners, drawn for its old
/// ends, are dropped. The relationships it implied and its copies on instances are made again
/// for its new ends. Unchanged when its ends are already those; or why it can't be moved: it's
/// gone, it's implied from or copied off another, or a new one between those ends couldn't be
/// drawn.
pub fn with_reconnected_relationship(
    workspace: &Workspace,
    id: &str,
    source: &str,
    destination: &str,
) -> Result<Workspace, String> {
    let index = index_model(workspace);
    let Some(entry) = index.relationship(id) else {
        return Err("This relationship is no longer in the model.".into());
    };
    let current = &entry.relationship;
    if current.linked_relationship_id.is_some() {
        return Err(
            "This relationship is implied from a child element: reconnect the relationship between the child elements instead."
                .into(),
        );
    }
    if current.source_id == source && current.destination_id == destination {
        return Ok(workspace.clone());
    }
    if let Some(problem) = relationship_problem(
        &index,
        source,
        destination,
        current.description.as_deref(),
        Some(id),
    ) {
        return Err(problem);
    }
    let mut moved = serde_json::to_value(current).unwrap_or_default();
    moved["sourceId"] = json!(source);
    moved["destinationId"] = json!(destination);
    // Each view's line style and caption place for it, kept by view key.
    let stored = to_stored(workspace);
    let mut kept: HashMap<String, Map<String, Value>> = HashMap::new();
    for list in VIEW_LISTS.iter().filter(|l| **l != "dynamicViews") {
        for view in stored["views"][*list].as_array().into_iter().flatten() {
            let Some(key) = view["key"].as_str() else {
                continue;
            };
            let line = view["relationships"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["id"].as_str() == Some(id));
            let prefs: Map<String, Value> = line
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter(|(k, _)| matches!(k.as_str(), "routing" | "position"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if !prefs.is_empty() {
                kept.insert(key.to_owned(), prefs);
            }
        }
    }
    let without = without_items(workspace, &[], &[id.to_owned()]).workspace;
    let ids = Ids::of(&without);
    let next = insert_relationship(&without, moved, ids);
    if kept.is_empty() {
        return Ok(next);
    }
    let mut value = to_stored(&next);
    if value.get("views").is_some() {
        let views = views_mut(&mut value);
        for list in VIEW_LISTS.iter().filter(|l| **l != "dynamicViews") {
            for view in views
                .get_mut(*list)
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                let Some(prefs) = view["key"].as_str().and_then(|k| kept.get(k)) else {
                    continue;
                };
                for line in view
                    .get_mut("relationships")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                    .filter(|r| r["id"].as_str() == Some(id))
                    .filter_map(Value::as_object_mut)
                {
                    line.extend(prefs.clone());
                }
            }
        }
    }
    Ok(from_stored(Some(&value)))
}

/// The names a new environment takes, the first free one, before "Environment 2" and on.
const ENVIRONMENT_NAMES: [&str; 3] = ["Production", "Staging", "Development"];

fn environments(workspace: &Workspace) -> Vec<String> {
    super::views::environments_of(workspace)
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
    let others: Vec<&crate::structurizr::index::ModelEntry> = index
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
    let copy =
        |ids: &mut Ids, from: &str, to: &str, r: &crate::structurizr::workspace::Relationship| {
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
    let mut taken = super::views::view_keys(workspace);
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
fn without_in_views(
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

/// The longest name an element can have.
pub const ELEMENT_NAME_MAX: usize = NAME_MAX;

#[cfg(test)]
mod tests {
    use super::*;

    fn shop() -> Workspace {
        serde_json::from_value(json!({
            "name": "Shop",
            "model": {
                "people": [{"id": "1", "name": "User", "tags": "Element,Person"}],
                "softwareSystems": [{"id": "2", "name": "Shop", "tags": "Element,Software System",
                    "containers": [
                        {"id": "3", "name": "Web", "tags": "Element,Container"},
                        {"id": "4", "name": "Database", "tags": "Element,Container"}]}],
                "deploymentNodes": [{"id": "5", "name": "Cloud", "environment": "Live",
                    "containerInstances": [
                        {"id": "6", "containerId": "3", "instanceId": 1},
                        {"id": "7", "containerId": "4", "instanceId": 1}]}],
            },
        }))
        .unwrap()
    }

    #[test]
    fn adds_elements_named_apart() {
        let w = shop();
        let (w, id) = with_new_element(&w, AddableType::Container, "Web", Some("2")).unwrap();
        assert_eq!(id, "8");
        assert_eq!(element_in(&w, "8").unwrap().fields.name, "Web 2");
        assert!(with_new_element(&w, AddableType::Component, "X", Some("1")).is_none());
        assert_eq!(
            element_name_problem(&w, "8", "Database").as_deref(),
            Some("There’s already a container called Database there.")
        );
        assert_eq!(
            element_name_problem(&w, "8", " ").as_deref(),
            Some("Enter a name.")
        );
    }

    #[test]
    fn reconnects_a_relationship_keeping_what_it_is_and_how_views_draw_it() {
        let mut value = to_stored(&shop());
        value["views"] = json!({"containerViews": [{"key": "Containers", "softwareSystemId": "2",
            "elements": [{"id": "1"}, {"id": "3"}, {"id": "4"}]}]});
        let w = from_stored(Some(&value));
        let (w, id) = with_new_relationship(&w, "1", "3", Some("Uses")).unwrap();
        let w = with_relationship_fields(
            &w,
            &id,
            &RelationshipFields {
                description: Some("Uses".into()),
                technology: Some("HTTPS".into()),
                interaction_style: InteractionStyle::Synchronous,
            },
        );
        let mut value = to_stored(&w);
        value["views"]["containerViews"][0]["relationships"] = json!([{"id": id,
            "routing": "Curved", "position": 70, "vertices": [{"x": 10, "y": 20}]}]);
        let w = from_stored(Some(&value));

        let moved = with_reconnected_relationship(&w, &id, "1", "4").unwrap();
        let r = relationship_in(&moved, &id).unwrap();
        assert_eq!(
            (r.source_id.as_str(), r.destination_id.as_str()),
            ("1", "4")
        );
        assert_eq!(r.fields.technology.as_deref(), Some("HTTPS"));
        // What it implies is made again for its new end: User uses Shop still.
        let index = index_model(&moved);
        let implied: Vec<(&str, &str)> = index
            .relationships()
            .iter()
            .filter(|r| r.relationship.linked_relationship_id.as_deref() == Some(id.as_str()))
            .map(|r| {
                (
                    r.relationship.source_id.as_str(),
                    r.relationship.destination_id.as_str(),
                )
            })
            .collect();
        assert_eq!(implied, [("1", "2")]);
        // The view keeps its line style and caption place, without its old corners.
        let line = &to_stored(&moved)["views"]["containerViews"][0]["relationships"];
        let line = line
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == json!(id))
            .unwrap();
        assert_eq!(line["routing"], json!("Curved"));
        assert_eq!(line["position"], json!(70));
        assert!(line.get("vertices").is_none());

        // Unchanged when it's already there; refused where it can't go.
        assert_eq!(
            with_reconnected_relationship(&moved, &id, "1", "4").unwrap(),
            moved
        );
        assert_eq!(
            with_reconnected_relationship(&moved, &id, "4", "4").unwrap_err(),
            "An element can’t have a relationship with itself."
        );
        assert!(
            with_reconnected_relationship(&moved, &id, "1", "6")
                .unwrap_err()
                .contains("deployed")
        );
        let implied_id = index
            .relationships()
            .iter()
            .find(|r| r.relationship.linked_relationship_id.as_deref() == Some(id.as_str()))
            .unwrap()
            .relationship
            .item
            .id
            .clone();
        assert!(
            with_reconnected_relationship(&moved, &implied_id, "1", "3")
                .unwrap_err()
                .contains("implied")
        );
        assert_eq!(
            with_reconnected_relationship(&moved, "99", "1", "3").unwrap_err(),
            "This relationship is no longer in the model."
        );
        // Not onto the ends of another with the same description.
        let (with_other, _) = with_new_relationship(&moved, "1", "3", Some("Uses")).unwrap();
        assert!(
            with_reconnected_relationship(&with_other, &id, "1", "3")
                .unwrap_err()
                .contains("already")
        );
    }

    #[test]
    fn relates_elements_implying_and_copying_onto_instances() {
        let w = shop();
        let (w, id) = with_new_relationship(&w, "3", "4", Some("Reads from")).unwrap();
        let index = index_model(&w);
        let copies: Vec<(String, String)> = index
            .relationships()
            .iter()
            .filter(|r| r.relationship.linked_relationship_id.as_deref() == Some(id.as_str()))
            .map(|r| {
                (
                    r.relationship.source_id.clone(),
                    r.relationship.destination_id.clone(),
                )
            })
            .collect();
        assert_eq!(copies, [("6".to_owned(), "7".to_owned())]);
        assert!(with_new_relationship(&w, "3", "4", Some("Reads from")).is_err());
        assert_eq!(
            with_new_relationship(&w, "6", "7", None).unwrap_err(),
            "Relationships between deployed instances come from the model: add a relationship from Web to Database in the model instead."
        );
        assert!(
            with_new_relationship(&w, "2", "3", None)
                .unwrap_err()
                .contains("inside")
        );
        // Changing it changes its copy too.
        let changed = with_relationship_fields(
            &w,
            &id,
            &RelationshipFields {
                description: Some("Writes to".into()),
                technology: Some("SQL".into()),
                interaction_style: InteractionStyle::Asynchronous,
            },
        );
        let copy = index_model(&changed)
            .relationships()
            .iter()
            .find(|r| r.relationship.source_id == "6")
            .unwrap()
            .relationship
            .clone();
        assert_eq!(copy.description.as_deref(), Some("Writes to"));
        assert_eq!(
            relationship_in(&changed, &id)
                .unwrap()
                .fields
                .interaction_style,
            InteractionStyle::Asynchronous
        );
        // Deleting a container deletes its instance, and the relationships of both.
        let deleted = without_items(&changed, &["4".to_owned()], &[]);
        assert_eq!(
            deleted.elements,
            [("4".to_owned(), "Database".to_owned(), ModelType::Container)]
        );
        assert_eq!((deleted.relationships, deleted.implied), (2, 1));
        assert_eq!(deleted.summary(), "Deleted Database, with 1 relationship.");
        assert!(index_model(&deleted.workspace).element("7").is_none());
        assert!(index_model(&deleted.workspace).relationships().is_empty());
    }

    #[test]
    fn deploys_moves_and_redeploys_instances() {
        let w = shop();
        let (w, _) = with_new_relationship(&w, "3", "4", None).unwrap();
        let (w, node) =
            with_new_deployment_node(&w, &NodePlace::Environment("Live".into())).unwrap();
        assert_eq!(
            index_model(&w).element(&node).unwrap().name,
            "Deployment Node"
        );
        let (w, instance) = with_new_instance(&w, &node, "3").unwrap();
        let index = index_model(&w);
        // It has a copy of the web container's relationship, to the database's instance.
        assert!(
            index
                .relationships()
                .iter()
                .any(|r| r.relationship.source_id == instance
                    && r.relationship.destination_id == "7")
        );
        let moved = with_moved_deployment(&w, &instance, Some("5"));
        let entry = index_model(&moved).element(&instance).unwrap().clone();
        assert_eq!(entry.parent_id.as_deref(), Some("5"));
        let again = with_instance_of(&moved, &instance, "4");
        let entry = index_model(&again).element(&instance).unwrap().clone();
        assert_eq!(entry.instance_of.as_deref(), Some("4"));
        assert!(
            !index_model(&again)
                .relationships()
                .iter()
                .any(|r| r.relationship.source_id == instance)
        );
    }

    #[test]
    fn names_copies_renames_and_deletes_environments() {
        let w = shop();
        assert_eq!(new_environment_name(&w), "Production");
        let copy = with_duplicated_environment(&w, "Live", &copy_environment_name(&w, "Live"));
        assert_eq!(
            super::super::views::environments_of(&copy),
            ["Live", "Live Copy"]
        );
        let renamed = with_environment_name(&copy, "Live Copy", "Test");
        assert_eq!(
            super::super::views::environments_of(&renamed),
            ["Live", "Test"]
        );
        assert_eq!(
            environment_name_problem(&renamed, "Test", "Live").as_deref(),
            Some("There’s an environment called Live already.")
        );
        let deleted = without_environment(&renamed, "Test");
        assert_eq!(
            super::super::views::environments_of(&deleted.workspace),
            ["Live"]
        );
    }

    #[test]
    fn sets_details_keeping_built_in_tags_and_the_identifier() {
        let w = shop();
        let details = Details {
            labels: vec!["Legacy".into()],
            url: Some("https://example.com".into()),
            properties: BTreeMap::from([("Owner".to_owned(), "Team A".to_owned())]),
            perspectives: vec![],
        };
        let with = with_details(&w, "3", &details);
        let index = index_model(&with);
        assert_eq!(
            index.element("3").unwrap().tags,
            ["Element", "Container", "Legacy"]
        );
        assert_eq!(element_in(&with, "3").unwrap().details, details);
    }
}
