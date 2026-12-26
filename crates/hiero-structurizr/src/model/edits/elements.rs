//! Reading, validating, adding, and editing elements and Structurizr details in a model.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::super::views::environment_named;
use super::super::walk::{each_relationship_mut, element, element_mut, list_mut, model_mut};
use super::super::{from_stored, to_stored};
use super::{
    BUILT_IN, Details, RELATIONSHIP_TAGS, default_tags, details_of, free_name, is_instance,
    is_technical, next_id, split_tags, text, trimmed,
};
use crate::Workspace;
use crate::index::{ModelIndex, ModelType, index_model};
use crate::workspace::DSL_IDENTIFIER_PROPERTY;
use hiero_core::model::validate_name;

/// What can be changed about an element besides its Structurizr details.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElementFields {
    pub name: String,
    pub description: Option<String>,
    /// A container's, component's, or node's technology, or a custom element's type line.
    pub technology: Option<String>,
    pub group: Option<String>,
}

/// An element of the model, as its properties show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementInModel {
    pub model_type: ModelType,
    pub fields: ElementFields,
    pub details: Details,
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
    let environment = |e: Option<&crate::index::ModelEntry>| {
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
