//! A workspace's model elements and relationships, found by id, each with what it is, what
//! it's in, and the id it keeps on diagrams (`model_id`), so the same element on several
//! diagrams is known to be one. Follows the prototype's `model-index.ts`.

use std::collections::HashMap;

use super::style::tags_of;
use super::workspace::{
    DSL_IDENTIFIER_PROPERTY, DeploymentNode, Element, Instance, ModelItem, Perspective, Properties,
    Relationship, Workspace,
};

/// The most characters an id kept on a diagram can have.
pub const MODEL_ID_MAX: usize = 200;

/// What a model element is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelType {
    Person,
    SoftwareSystem,
    Container,
    Component,
    CustomElement,
    DeploymentNode,
    InfrastructureNode,
    SoftwareSystemInstance,
    ContainerInstance,
}

impl ModelType {
    /// Whether it's outside deployment: a person, system, container, component, or custom
    /// element.
    pub const fn is_static(self) -> bool {
        matches!(
            self,
            Self::Person
                | Self::SoftwareSystem
                | Self::Container
                | Self::Component
                | Self::CustomElement
        )
    }
}

/// A model element, with what every kind can have, whichever it is.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelEntry {
    pub id: String,
    pub model_type: ModelType,
    /// Its name: its own, or for an instance, the name of what it's an instance of.
    pub name: String,
    pub description: Option<String>,
    pub url: Option<String>,
    pub properties: Properties,
    pub perspectives: Vec<Perspective>,
    pub relationships: Vec<Relationship>,
    /// A person's, system's, container's, component's, or custom element's group.
    pub group: Option<String>,
    pub technology: Option<String>,
    /// A custom element's type line, such as "Policy".
    pub metadata: Option<String>,
    /// A deployment node's count, such as "3..12".
    pub instances: Option<String>,
    pub environment: Option<String>,
    /// For an instance: the system or container it's an instance of.
    pub instance_of: Option<String>,
    /// Whether it has health checks, which aren't imported.
    pub has_health_checks: bool,
    /// A deployment node's or instance's own deployment groups, by name.
    pub deployment_groups: Vec<String>,
    /// What it's in: a container's system, a component's container, or a node's node.
    pub parent_id: Option<String>,
    /// Its tags, in order, the built-in ones first.
    pub tags: Vec<String>,
    /// Structurizr's canonical name for it, such as "Container://Shop.Web".
    pub canonical_name: String,
    /// The id it keeps on diagrams: see `model_id_of`. Unset when it has none that lasts.
    pub model_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RelationshipEntry {
    pub relationship: Relationship,
    pub tags: Vec<String>,
    pub model_id: Option<String>,
}

/// Every element and relationship of a workspace's model, by id, in the model's order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelIndex {
    elements: Vec<ModelEntry>,
    element_at: HashMap<String, usize>,
    relationships: Vec<RelationshipEntry>,
    relationship_at: HashMap<String, usize>,
}

impl ModelIndex {
    pub fn element(&self, id: &str) -> Option<&ModelEntry> {
        self.element_at.get(id).map(|&i| &self.elements[i])
    }

    pub fn relationship(&self, id: &str) -> Option<&RelationshipEntry> {
        self.relationship_at
            .get(id)
            .map(|&i| &self.relationships[i])
    }

    /// Every element, in the model's order: people, custom elements, systems with their
    /// containers and components, then deployment nodes with what's on them.
    pub fn elements(&self) -> &[ModelEntry] {
        &self.elements
    }

    /// Every relationship, in the order of the elements they're from.
    pub fn relationships(&self) -> &[RelationshipEntry] {
        &self.relationships
    }

    fn add(&mut self, entry: ModelEntry) {
        self.element_at
            .insert(entry.id.clone(), self.elements.len());
        self.elements.push(entry);
    }
}

/// What's in a name in a canonical name: the name without dots or slashes.
fn clean(name: &str) -> String {
    name.chars().filter(|c| *c != '.' && *c != '/').collect()
}

/// An entry with what an element has, before its kind's own fields are added.
fn entry_of(
    item: &ModelItem,
    name: &str,
    description: Option<&String>,
    relationships: Option<&Vec<Relationship>>,
    model_type: ModelType,
    canonical_name: String,
    parent_id: Option<&str>,
) -> ModelEntry {
    ModelEntry {
        id: item.id.clone(),
        model_type,
        name: name.to_owned(),
        description: description.cloned(),
        url: item.url.clone(),
        properties: item.properties.clone().unwrap_or_default(),
        perspectives: item.perspectives.clone().unwrap_or_default(),
        relationships: relationships.cloned().unwrap_or_default(),
        group: None,
        technology: None,
        metadata: None,
        instances: None,
        environment: None,
        instance_of: None,
        has_health_checks: false,
        deployment_groups: Vec::new(),
        parent_id: parent_id.map(str::to_owned),
        tags: tags_of(item.tags.as_deref()),
        model_id: model_id_of(item.properties.as_ref(), &canonical_name),
        canonical_name,
    }
}

fn element_entry(
    element: &Element,
    model_type: ModelType,
    canonical_name: String,
    parent_id: Option<&str>,
) -> ModelEntry {
    entry_of(
        &element.item,
        &element.name,
        element.description.as_ref(),
        element.relationships.as_ref(),
        model_type,
        canonical_name,
        parent_id,
    )
}

/// Every element and relationship of `workspace`'s model, by id.
pub fn index_model(workspace: &Workspace) -> ModelIndex {
    let mut index = ModelIndex::default();
    let Some(model) = &workspace.model else {
        return index;
    };
    for person in model.people.iter().flatten() {
        let name = format!("Person://{}", clean(&person.element.name));
        let mut entry = element_entry(&person.element, ModelType::Person, name, None);
        entry.group.clone_from(&person.group);
        index.add(entry);
    }
    for custom in model.custom_elements.iter().flatten() {
        let name = format!("Custom://{}", clean(&custom.element.name));
        let mut entry = element_entry(&custom.element, ModelType::CustomElement, name, None);
        entry.group.clone_from(&custom.group);
        entry.metadata.clone_from(&custom.metadata);
        index.add(entry);
    }
    for system in model.software_systems.iter().flatten() {
        let system_name = clean(&system.element.name);
        let mut entry = element_entry(
            &system.element,
            ModelType::SoftwareSystem,
            format!("SoftwareSystem://{system_name}"),
            None,
        );
        entry.group.clone_from(&system.group);
        index.add(entry);
        for container in system.containers.iter().flatten() {
            let container_name = format!("{system_name}.{}", clean(&container.element.name));
            let mut entry = element_entry(
                &container.element,
                ModelType::Container,
                format!("Container://{container_name}"),
                Some(&system.element.item.id),
            );
            entry.group.clone_from(&container.group);
            entry.technology.clone_from(&container.technology);
            index.add(entry);
            for component in container.components.iter().flatten() {
                let mut entry = element_entry(
                    &component.element,
                    ModelType::Component,
                    format!(
                        "Component://{container_name}.{}",
                        clean(&component.element.name)
                    ),
                    Some(&container.element.item.id),
                );
                entry.group.clone_from(&component.group);
                entry.technology.clone_from(&component.technology);
                index.add(entry);
            }
        }
    }
    // Instances are named after what they're instances of, so after the static elements.
    for node in model.deployment_nodes.iter().flatten() {
        let environment = node.environment.as_deref().unwrap_or("Default");
        add_node(&mut index, node, &clean(environment), None);
    }

    let relationships: Vec<RelationshipEntry> = index
        .elements
        .iter()
        .flat_map(|entry| &entry.relationships)
        .map(|relationship| {
            let canonical = |id: &str| {
                index
                    .element(id)
                    .map_or_else(|| "undefined".to_owned(), |e| e.canonical_name.clone())
            };
            let description = relationship
                .description
                .as_deref()
                .filter(|d| !d.is_empty())
                .map_or_else(String::new, |d| format!(" ({d})"));
            let canonical_name = format!(
                "Relationship://{} -> {}{description}",
                canonical(&relationship.source_id),
                canonical(&relationship.destination_id)
            );
            RelationshipEntry {
                relationship: relationship.clone(),
                tags: tags_of(relationship.item.tags.as_deref()),
                model_id: model_id_of(relationship.item.properties.as_ref(), &canonical_name),
            }
        })
        .collect();
    for entry in relationships {
        index.relationship_at.insert(
            entry.relationship.item.id.clone(),
            index.relationships.len(),
        );
        index.relationships.push(entry);
    }
    index
}

fn add_node(index: &mut ModelIndex, node: &DeploymentNode, path: &str, parent_id: Option<&str>) {
    let at = format!("{path}/{}", clean(&node.element.name));
    let mut entry = element_entry(
        &node.element,
        ModelType::DeploymentNode,
        format!("DeploymentNode://{at}"),
        parent_id,
    );
    entry.technology.clone_from(&node.technology);
    entry.instances.clone_from(&node.instances);
    entry.environment.clone_from(&node.environment);
    entry.deployment_groups = node.deployment_groups.clone().unwrap_or_default();
    index.add(entry);
    let node_id = node.element.item.id.as_str();
    for infrastructure in node.infrastructure_nodes.iter().flatten() {
        let mut entry = element_entry(
            &infrastructure.element,
            ModelType::InfrastructureNode,
            format!(
                "InfrastructureNode://{at}/{}",
                clean(&infrastructure.element.name)
            ),
            Some(node_id),
        );
        entry.technology.clone_from(&infrastructure.technology);
        entry.environment.clone_from(&infrastructure.environment);
        index.add(entry);
    }
    let add_instance = |index: &mut ModelIndex, instance: &Instance, of: &str, system: bool| {
        let name = index
            .element(of)
            .map_or_else(|| of.to_owned(), |e| e.name.clone());
        let number = instance.instance_id.map_or(1, |n| n as i64);
        let canonical = if system {
            format!("SoftwareSystemInstance://{at}/{}[{number}]", clean(&name))
        } else {
            let of_name = index.element(of).map_or_else(
                || clean(&name),
                |e| e.canonical_name.replacen("Container://", "", 1),
            );
            format!("ContainerInstance://{at}/{of_name}[{number}]")
        };
        let mut entry = entry_of(
            &instance.item,
            &name,
            instance.description.as_ref(),
            instance.relationships.as_ref(),
            if system {
                ModelType::SoftwareSystemInstance
            } else {
                ModelType::ContainerInstance
            },
            canonical,
            Some(node_id),
        );
        entry.environment.clone_from(&instance.environment);
        entry.instance_of = Some(of.to_owned());
        entry.deployment_groups = instance.deployment_groups.clone().unwrap_or_default();
        entry.has_health_checks = instance
            .health_checks
            .as_ref()
            .is_some_and(|h| !h.is_empty());
        index.add(entry);
    };
    for instance in node.software_system_instances.iter().flatten() {
        add_instance(
            index,
            &instance.instance,
            &instance.software_system_id,
            true,
        );
    }
    for instance in node.container_instances.iter().flatten() {
        add_instance(index, &instance.instance, &instance.container_id, false);
    }
    for child in node.children.iter().flatten() {
        add_node(index, child, &at, Some(node_id));
    }
}

/// The id an element or relationship keeps on diagrams: its DSL identifier, such as
/// "voyago.booking", unless it was made up by the parser, which gives a random one to each
/// element without one; or else its canonical name, unless that's too long to keep.
fn model_id_of(properties: Option<&Properties>, canonical_name: &str) -> Option<String> {
    let identifier = properties
        .and_then(|p| p.get(DSL_IDENTIFIER_PROPERTY))
        .map(|i| i.trim())
        .filter(|i| !i.is_empty() && !has_uuid(i) && i.chars().count() <= MODEL_ID_MAX);
    if let Some(identifier) = identifier {
        return Some(identifier.to_owned());
    }
    (canonical_name.chars().count() <= MODEL_ID_MAX).then(|| canonical_name.to_owned())
}

/// Whether `text` holds a UUID, such as one the DSL parser makes up.
fn has_uuid(text: &str) -> bool {
    let groups = [8, 4, 4, 4, 12];
    let bytes = text.as_bytes();
    (0..bytes.len()).any(|start| {
        let mut at = start;
        for (i, len) in groups.iter().enumerate() {
            if i > 0 {
                if bytes.get(at) != Some(&b'-') {
                    return false;
                }
                at += 1;
            }
            let Some(part) = bytes.get(at..at + len) else {
                return false;
            };
            if !part.iter().all(u8::is_ascii_hexdigit) {
                return false;
            }
            at += len;
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_made_up_identifier_isnt_kept() {
        assert!(has_uuid("e0b3a7f2-1c2d-4e5f-8a9b-0c1d2e3f4a5b"));
        assert!(has_uuid("x.E0B3A7F2-1C2D-4E5F-8A9B-0C1D2E3F4A5B"));
        assert!(!has_uuid("voyago.booking"));
        let mut properties = Properties::new();
        properties.insert(DSL_IDENTIFIER_PROPERTY.into(), "voyago.booking".into());
        assert_eq!(
            model_id_of(Some(&properties), "SoftwareSystem://X").as_deref(),
            Some("voyago.booking")
        );
        properties.insert(
            DSL_IDENTIFIER_PROPERTY.into(),
            "e0b3a7f2-1c2d-4e5f-8a9b-0c1d2e3f4a5b".into(),
        );
        assert_eq!(
            model_id_of(Some(&properties), "SoftwareSystem://X").as_deref(),
            Some("SoftwareSystem://X")
        );
        assert_eq!(model_id_of(None, &"x".repeat(201)), None);
    }
}
