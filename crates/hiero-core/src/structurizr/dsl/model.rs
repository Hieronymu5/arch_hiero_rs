//! A Structurizr model as the DSL parser builds it: its elements and relationships, with ids
//! given as Structurizr gives them, one after another, and the rules its Java model keeps, such
//! as unique names, implied relationships, and relationships copied to deployed instances. See
//! Structurizr's `Model.java` and the prototype's `dsl-model.ts`.
//!
//! Elements and relationships live in arenas and are referred to by index, as the prototype
//! refers to its objects. An element's index is also its place in the model's list of
//! elements, in the order they were added.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::structurizr::workspace::Perspective;

/// An element, by its index in the model.
pub type ElementRef = usize;
/// A relationship, by its index in the model's arena of them.
pub type RelationshipRef = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElementType {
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

impl ElementType {
    /// Its built-in tags, first in its list of tags.
    const fn built_in_tags(self) -> &'static [&'static str] {
        match self {
            Self::Person => &["Element", "Person"],
            Self::SoftwareSystem => &["Element", "Software System"],
            Self::Container => &["Element", "Container"],
            Self::Component => &["Element", "Component"],
            Self::CustomElement => &["Element"],
            Self::DeploymentNode => &["Element", "Deployment Node"],
            Self::InfrastructureNode => &["Element", "Infrastructure Node"],
            Self::SoftwareSystemInstance | Self::ContainerInstance => &[],
        }
    }

    /// Whether its relationships imply relationships between their parents.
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

    pub const fn is_instance(self) -> bool {
        matches!(self, Self::SoftwareSystemInstance | Self::ContainerInstance)
    }
}

/// Name and value pairs, kept in the order first set, and perspectives, sorted by name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Detailed {
    pub properties: Vec<(String, String)>,
    pub perspectives: Vec<Perspective>,
}

impl Detailed {
    pub fn set_property(&mut self, name: &str, value: &str) {
        match self.properties.iter_mut().find(|(n, _)| n == name) {
            Some(p) => p.1 = value.to_owned(),
            None => self.properties.push((name.to_owned(), value.to_owned())),
        }
    }

    pub fn add_property(&mut self, name: &str, value: &str) -> Result<(), String> {
        if name.is_empty() {
            return Err("A property name must be specified.".into());
        }
        if value.is_empty() {
            return Err("A property value must be specified.".into());
        }
        self.set_property(name, value);
        Ok(())
    }

    pub fn property(&self, name: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn add_perspective(&mut self, perspective: Perspective) -> Result<(), String> {
        if perspective.name.is_empty() {
            return Err("A perspective name must be specified.".into());
        }
        if self.perspectives.iter().any(|p| p.name == perspective.name) {
            return Err(format!(
                "A perspective named \"{}\" already exists.",
                perspective.name
            ));
        }
        self.perspectives.push(perspective);
        self.perspectives.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }
}

/// Adds each of `tags`, trimmed, to `own` unless it's there.
fn add_tags<'a>(own: &mut Vec<String>, tags: impl IntoIterator<Item = &'a str>) {
    for tag in tags {
        let tag = tag.trim();
        if !own.iter().any(|t| t == tag) {
            own.push(tag.to_owned());
        }
    }
}

/// A health check on a deployed instance.
#[derive(Debug, Clone, PartialEq)]
pub struct HealthCheck {
    pub name: String,
    pub url: String,
    pub interval: i64,
    pub timeout: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub id: String,
    pub element_type: ElementType,
    pub name: String,
    pub parent: Option<ElementRef>,
    pub details: Detailed,
    /// Its own tags, each once, in the order added.
    pub own_tags: Vec<String>,
    pub url: String,
    pub description: String,
    pub technology: String,
    /// A custom element's type line.
    pub metadata: String,
    pub group: String,
    /// For a deployment node: how many there are, such as "3" or "3..12".
    pub instances: String,
    pub environment: String,
    pub deployment_groups: BTreeSet<String>,
    pub relationships: Vec<RelationshipRef>,
    pub children: Vec<ElementRef>,
    /// What an instance is an instance of.
    pub instance_of: Option<ElementRef>,
    pub instance_id: Option<i64>,
    pub health_checks: Vec<HealthCheck>,
}

impl Element {
    fn new(id: String, element_type: ElementType, name: &str, parent: Option<ElementRef>) -> Self {
        let mut own_tags = Vec::new();
        match element_type {
            ElementType::SoftwareSystemInstance => own_tags.push("Software System Instance".into()),
            ElementType::ContainerInstance => own_tags.push("Container Instance".into()),
            _ => {}
        }
        Self {
            id,
            element_type,
            name: name.to_owned(),
            parent,
            details: Detailed::default(),
            own_tags,
            url: String::new(),
            description: String::new(),
            technology: String::new(),
            metadata: String::new(),
            group: String::new(),
            instances: "1".into(),
            environment: String::new(),
            deployment_groups: BTreeSet::new(),
            relationships: Vec::new(),
            children: Vec::new(),
            instance_of: None,
            instance_id: None,
            health_checks: Vec::new(),
        }
    }

    pub fn add_tags<'a>(&mut self, tags: impl IntoIterator<Item = &'a str>) {
        add_tags(&mut self.own_tags, tags);
    }

    /// All its tags, the built-in ones first, each once.
    pub fn tags(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        add_tags(&mut all, self.element_type.built_in_tags().iter().copied());
        add_tags(&mut all, self.own_tags.iter().map(String::as_str));
        all
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags().iter().any(|t| t == tag.trim())
    }

    pub fn is_static(&self) -> bool {
        self.element_type.is_static()
    }

    pub fn is_instance(&self) -> bool {
        self.element_type.is_instance()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Relationship {
    pub id: String,
    pub source: ElementRef,
    pub destination: ElementRef,
    pub description: String,
    pub technology: String,
    pub details: Detailed,
    pub own_tags: Vec<String>,
    pub url: String,
    pub linked_relationship_id: Option<String>,
}

impl Relationship {
    pub fn add_tags<'a>(&mut self, tags: impl IntoIterator<Item = &'a str>) {
        add_tags(&mut self.own_tags, tags);
    }

    /// All its tags: "Relationship" first, unless it was made from another, then its own.
    pub fn tags(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        if self.linked_relationship_id.is_none() {
            all.push("Relationship".into());
        }
        add_tags(&mut all, self.own_tags.iter().map(String::as_str));
        all
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags().iter().any(|t| t == tag.trim())
    }
}

/// Which relationships between parents a relationship between their children implies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImpliedRelationships {
    None,
    UnlessAnyExists,
    UnlessSameExists,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub details: Detailed,
    /// Every element, in the order added.
    pub elements: Vec<Element>,
    arena: Vec<Relationship>,
    /// Every relationship still in the model, in the order added.
    pub relationships: Vec<RelationshipRef>,
    pub implied_relationships: ImpliedRelationships,
    last_id: i64,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            details: Detailed::default(),
            elements: Vec::new(),
            arena: Vec::new(),
            relationships: Vec::new(),
            implied_relationships: ImpliedRelationships::UnlessAnyExists,
            last_id: 0,
        }
    }
}

impl Model {
    fn next_id(&mut self) -> String {
        self.last_id += 1;
        self.last_id.to_string()
    }

    /// Takes note of ids already used, as when extending a workspace.
    pub fn found(&mut self, id: &str) {
        if let Ok(n) = id.parse::<i64>()
            && n > self.last_id
        {
            self.last_id = n;
        }
    }

    pub fn element(&self, e: ElementRef) -> &Element {
        &self.elements[e]
    }

    pub fn element_mut(&mut self, e: ElementRef) -> &mut Element {
        &mut self.elements[e]
    }

    pub fn relationship(&self, r: RelationshipRef) -> &Relationship {
        &self.arena[r]
    }

    pub fn relationship_mut(&mut self, r: RelationshipRef) -> &mut Relationship {
        &mut self.arena[r]
    }

    pub fn element_count(&self) -> usize {
        self.elements.len()
    }

    /// The elements of `element_type` that are in nothing.
    pub fn top_level(&self, element_type: ElementType) -> Vec<ElementRef> {
        (0..self.elements.len())
            .filter(|&e| {
                self.elements[e].element_type == element_type && self.elements[e].parent.is_none()
            })
            .collect()
    }

    pub fn relationship_with_id(&self, id: &str) -> Option<RelationshipRef> {
        self.relationships
            .iter()
            .copied()
            .find(|&r| self.arena[r].id == id)
    }

    /// Structurizr's name for an element, such as "Container://Shop.Web".
    pub fn canonical_name(&self, e: ElementRef) -> String {
        let clean =
            |name: &str| -> String { name.chars().filter(|c| *c != '.' && *c != '/').collect() };
        let node = |element: Option<ElementRef>| -> String {
            let mut path = Vec::new();
            let mut at = element;
            while let Some(a) = at {
                path.insert(0, clean(&self.elements[a].name));
                at = self.elements[a].parent;
            }
            let environment = element.map_or("", |e| self.elements[e].environment.as_str());
            format!("{}/{}", clean(environment), path.join("/"))
        };
        let element = &self.elements[e];
        let parent = |e: &Element| e.parent.map(|p| &self.elements[p]);
        match element.element_type {
            ElementType::Person => format!("Person://{}", clean(&element.name)),
            ElementType::CustomElement => format!("Custom://{}", clean(&element.name)),
            ElementType::SoftwareSystem => format!("SoftwareSystem://{}", clean(&element.name)),
            ElementType::Container => format!(
                "Container://{}.{}",
                clean(parent(element).map_or("", |p| p.name.as_str())),
                clean(&element.name)
            ),
            ElementType::Component => {
                let container = parent(element);
                let system = container.and_then(parent);
                format!(
                    "Component://{}.{}.{}",
                    clean(system.map_or("", |s| s.name.as_str())),
                    clean(container.map_or("", |c| c.name.as_str())),
                    clean(&element.name)
                )
            }
            ElementType::DeploymentNode => format!("DeploymentNode://{}", node(Some(e))),
            ElementType::InfrastructureNode => format!(
                "InfrastructureNode://{}/{}",
                node(element.parent),
                clean(&element.name)
            ),
            ElementType::SoftwareSystemInstance => format!(
                "SoftwareSystemInstance://{}/{}[{}]",
                node(element.parent),
                clean(
                    &element
                        .instance_of
                        .map_or(String::new(), |o| self.elements[o].name.clone())
                ),
                element.instance_id.unwrap_or(1)
            ),
            ElementType::ContainerInstance => format!(
                "ContainerInstance://{}/{}[{}]",
                node(element.parent),
                element
                    .instance_of
                    .map_or(String::new(), |o| self.canonical_name(o).replacen(
                        "Container://",
                        "",
                        1
                    )),
                element.instance_id.unwrap_or(1)
            ),
        }
    }

    pub fn relationship_canonical_name(&self, r: RelationshipRef) -> String {
        let relationship = &self.arena[r];
        let description = if relationship.description.is_empty() {
            String::new()
        } else {
            format!(" ({})", relationship.description)
        };
        format!(
            "Relationship://{} -> {}{description}",
            self.canonical_name(relationship.source),
            self.canonical_name(relationship.destination)
        )
    }

    /// `source`'s first relationship to `destination`, with `description` when given.
    pub fn efferent(
        &self,
        source: ElementRef,
        destination: ElementRef,
        description: Option<&str>,
    ) -> Option<RelationshipRef> {
        self.elements[source]
            .relationships
            .iter()
            .copied()
            .find(|&r| {
                let r = &self.arena[r];
                r.destination == destination && description.is_none_or(|d| r.description == d)
            })
    }

    /// `element`'s deployment groups and its deployment nodes', for an instance.
    fn all_deployment_groups(&self, e: ElementRef) -> BTreeSet<String> {
        let mut groups = BTreeSet::new();
        let mut at = self.elements[e].parent;
        while let Some(a) = at {
            groups.extend(self.elements[a].deployment_groups.iter().cloned());
            at = self.elements[a].parent;
        }
        groups.extend(self.elements[e].deployment_groups.iter().cloned());
        groups
    }

    fn in_same_deployment_group(&self, a: ElementRef, b: ElementRef) -> bool {
        let mine = self.all_deployment_groups(a);
        let theirs = self.all_deployment_groups(b);
        (mine.is_empty() && theirs.is_empty()) || mine.iter().any(|g| theirs.contains(g))
    }

    /// Whether `parent` is one of `child`'s parents, however far up; people have none.
    pub fn is_child_of(&self, parent: ElementRef, child: ElementRef) -> bool {
        if self.elements[parent].element_type == ElementType::Person
            || self.elements[child].element_type == ElementType::Person
        {
            return false;
        }
        let mut at = self.elements[child].parent;
        while let Some(a) = at {
            if a == parent {
                return true;
            }
            at = self.elements[a].parent;
        }
        false
    }

    fn add(
        &mut self,
        element_type: ElementType,
        name: &str,
        parent: Option<ElementRef>,
    ) -> ElementRef {
        let id = self.next_id();
        self.push(Element::new(id, element_type, name, parent))
    }

    /// Adds `element` to the model, and to its parent's children.
    pub fn push(&mut self, element: Element) -> ElementRef {
        let at = self.elements.len();
        if let Some(parent) = element.parent {
            self.elements[parent].children.push(at);
        }
        self.elements.push(element);
        at
    }

    /// A new element with an id given, as when extending a workspace's JSON.
    pub fn element_with_id(
        id: &str,
        element_type: ElementType,
        name: &str,
        parent: Option<ElementRef>,
    ) -> Element {
        Element::new(id.to_owned(), element_type, name, parent)
    }

    /// Adds a person, software system, or custom element.
    pub fn add_top_level(
        &mut self,
        element_type: ElementType,
        name: &str,
    ) -> Result<ElementRef, String> {
        if self
            .top_level(element_type)
            .iter()
            .any(|&e| self.elements[e].name == name)
        {
            return Err(format!(
                "A top-level element named '{name}' already exists."
            ));
        }
        Ok(self.add(element_type, name, None))
    }

    pub fn add_container(&mut self, system: ElementRef, name: &str) -> Result<ElementRef, String> {
        if self.elements[system]
            .children
            .iter()
            .any(|&c| self.elements[c].name == name)
        {
            return Err(format!(
                "A container named '{name}' already exists for this software system."
            ));
        }
        Ok(self.add(ElementType::Container, name, Some(system)))
    }

    pub fn add_component(
        &mut self,
        container: ElementRef,
        name: &str,
    ) -> Result<ElementRef, String> {
        if self.elements[container]
            .children
            .iter()
            .any(|&c| self.elements[c].name == name)
        {
            return Err(format!(
                "A component named '{name}' already exists for this container."
            ));
        }
        Ok(self.add(ElementType::Component, name, Some(container)))
    }

    pub fn add_deployment_node(
        &mut self,
        environment: &str,
        name: &str,
        parent: Option<ElementRef>,
    ) -> Result<ElementRef, String> {
        if name.trim().is_empty() {
            return Err("A name must be specified.".into());
        }
        let is_node = |t: ElementType| {
            matches!(
                t,
                ElementType::DeploymentNode | ElementType::InfrastructureNode
            )
        };
        let taken = match parent {
            Some(p) => self.elements[p]
                .children
                .iter()
                .any(|&c| is_node(self.elements[c].element_type) && self.elements[c].name == name),
            None => self
                .top_level(ElementType::DeploymentNode)
                .iter()
                .any(|&n| {
                    self.elements[n].environment == environment && self.elements[n].name == name
                }),
        };
        if taken {
            return Err(match parent {
                Some(p) => format!(
                    "A deployment node named \"{name}\" already exists within \"{}\".",
                    self.elements[p].name
                ),
                None => format!(
                    "A top-level deployment node named \"{name}\" already exists for the environment named \"{environment}\"."
                ),
            });
        }
        let node = self.add(ElementType::DeploymentNode, name, parent);
        self.elements[node].environment = environment.to_owned();
        Ok(node)
    }

    pub fn add_infrastructure_node(
        &mut self,
        parent: ElementRef,
        name: &str,
    ) -> Result<ElementRef, String> {
        let is_node = |t: ElementType| {
            matches!(
                t,
                ElementType::DeploymentNode | ElementType::InfrastructureNode
            )
        };
        if self.elements[parent]
            .children
            .iter()
            .any(|&c| is_node(self.elements[c].element_type) && self.elements[c].name == name)
        {
            return Err(format!(
                "An infrastructure node named \"{name}\" already exists within \"{}\".",
                self.elements[parent].name
            ));
        }
        let node = self.add(ElementType::InfrastructureNode, name, Some(parent));
        self.elements[node].environment = self.elements[parent].environment.clone();
        Ok(node)
    }

    /// Deploys an instance of `of`, a software system or container, on `node`, and copies to
    /// it the relationships between what it's an instance of and what the environment's other
    /// instances, in the same deployment group, are instances of.
    pub fn add_instance(
        &mut self,
        node: ElementRef,
        of: ElementRef,
        deployment_groups: &[String],
    ) -> Result<ElementRef, String> {
        let instance_type = if self.elements[of].element_type == ElementType::SoftwareSystem {
            ElementType::SoftwareSystemInstance
        } else {
            ElementType::ContainerInstance
        };
        let number = self.elements[node]
            .children
            .iter()
            .filter(|&&c| {
                self.elements[c].element_type == instance_type
                    && self.elements[c].instance_of == Some(of)
            })
            .count() as i64
            + 1;
        let id = self.next_id();
        let mut element = Element::new(
            id,
            instance_type,
            &self.elements[of].name.clone(),
            Some(node),
        );
        element.instance_of = Some(of);
        element.instance_id = Some(number);
        element.environment = self.elements[node].environment.clone();
        element.deployment_groups = deployment_groups.iter().cloned().collect();
        // Copied before it's part of the model, as Structurizr does: the others are those
        // already in it.
        let instance = self.push(element);
        let mut others: Vec<ElementRef> = (0..instance)
            .filter(|&e| {
                self.elements[e].is_instance()
                    && self.elements[e].environment == self.elements[instance].environment
                    && self.in_same_deployment_group(e, instance)
            })
            .collect();
        others.sort_by_key(|&e| self.elements[e].id.parse::<i64>().unwrap_or(0));
        for other in others {
            let other_of = self.elements[other].instance_of.unwrap_or(other);
            for r in self.elements[of].relationships.clone() {
                if self.arena[r].destination == other_of {
                    self.copy_relationship(instance, other, r)?;
                }
            }
            for r in self.elements[other_of].relationships.clone() {
                if self.arena[r].destination == of {
                    self.copy_relationship(other, instance, r)?;
                }
            }
        }
        Ok(instance)
    }

    fn copy_relationship(
        &mut self,
        source: ElementRef,
        destination: ElementRef,
        from: RelationshipRef,
    ) -> Result<(), String> {
        let (description, technology, id) = {
            let r = &self.arena[from];
            (r.description.clone(), r.technology.clone(), r.id.clone())
        };
        if let Some(copy) =
            self.add_relationship(source, destination, &description, &technology, &[], false)?
        {
            self.arena[copy].own_tags.clear();
            self.arena[copy].linked_relationship_id = Some(id);
        }
        Ok(())
    }

    /// A relationship from `source` to `destination`, and the relationships it implies, unless
    /// `source` already has one to `destination` with this description, when it's `None`.
    pub fn add_relationship(
        &mut self,
        source: ElementRef,
        destination: ElementRef,
        description: &str,
        technology: &str,
        tags: &[String],
        implied: bool,
    ) -> Result<Option<RelationshipRef>, String> {
        if self.is_child_of(source, destination) || self.is_child_of(destination, source) {
            return Err("Relationships cannot be added between parents and children.".into());
        }
        if self
            .efferent(source, destination, Some(description))
            .is_some()
        {
            return Ok(None);
        }
        let id = self.next_id();
        let mut relationship = Relationship {
            id,
            source,
            destination,
            description: description.to_owned(),
            technology: technology.to_owned(),
            details: Detailed::default(),
            own_tags: Vec::new(),
            url: String::new(),
            linked_relationship_id: None,
        };
        relationship.add_tags(tags.iter().map(String::as_str));
        let r = self.push_relationship(relationship);
        if implied && self.elements[source].is_static() && self.elements[destination].is_static() {
            self.add_implied_relationships(r)?;
        }
        Ok(Some(r))
    }

    /// Adds `relationship` to the model, and to its source's relationships.
    pub fn push_relationship(&mut self, relationship: Relationship) -> RelationshipRef {
        let r = self.arena.len();
        self.elements[relationship.source].relationships.push(r);
        self.arena.push(relationship);
        self.relationships.push(r);
        r
    }

    /// Takes `r` out of the model.
    pub fn remove_relationship(&mut self, r: RelationshipRef) {
        let source = self.arena[r].source;
        self.elements[source].relationships.retain(|&x| x != r);
        self.relationships.retain(|&x| x != r);
    }

    fn add_implied_relationships(&mut self, r: RelationshipRef) -> Result<(), String> {
        if self.implied_relationships == ImpliedRelationships::None {
            return Ok(());
        }
        let (start_source, start_destination, description, technology, id) = {
            let rel = &self.arena[r];
            (
                rel.source,
                rel.destination,
                rel.description.clone(),
                rel.technology.clone(),
                rel.id.clone(),
            )
        };
        let mut source = Some(start_source);
        while let Some(s) = source {
            let mut destination = Some(start_destination);
            while let Some(d) = destination {
                if s != d && !self.is_child_of(s, d) && !self.is_child_of(d, s) {
                    let exists = match self.implied_relationships {
                        ImpliedRelationships::UnlessAnyExists => {
                            self.efferent(s, d, None).is_some()
                        }
                        _ => self.efferent(s, d, Some(&description)).is_some(),
                    };
                    if !exists
                        && let Some(implied) =
                            self.add_relationship(s, d, &description, &technology, &[], false)?
                    {
                        self.arena[implied].linked_relationship_id = Some(id.clone());
                    }
                }
                destination = self.elements[d].parent;
            }
            source = self.elements[s].parent;
        }
        Ok(())
    }

    // As JSON.

    fn details_json(map: &mut Map<String, Value>, details: &Detailed) {
        if !details.properties.is_empty() {
            map.insert(
                "properties".into(),
                Value::Object(
                    details
                        .properties
                        .iter()
                        .map(|(k, v)| (k.clone(), json!(v)))
                        .collect(),
                ),
            );
        }
        if !details.perspectives.is_empty() {
            map.insert("perspectives".into(), json!(details.perspectives));
        }
    }

    fn relationship_json(&self, r: RelationshipRef) -> Value {
        let rel = &self.arena[r];
        let mut map = Map::new();
        map.insert("id".into(), json!(rel.id));
        map.insert("sourceId".into(), json!(self.elements[rel.source].id));
        map.insert(
            "destinationId".into(),
            json!(self.elements[rel.destination].id),
        );
        text(&mut map, "description", &rel.description);
        text(&mut map, "technology", &rel.technology);
        text(&mut map, "tags", &rel.tags().join(","));
        text(&mut map, "url", &rel.url);
        Self::details_json(&mut map, &rel.details);
        if let Some(linked) = &rel.linked_relationship_id
            && !linked.is_empty()
        {
            map.insert("linkedRelationshipId".into(), json!(linked));
        }
        Value::Object(map)
    }

    fn base_json(&self, e: ElementRef) -> Map<String, Value> {
        let element = &self.elements[e];
        let mut map = Map::new();
        map.insert("id".into(), json!(element.id));
        map.insert("name".into(), json!(element.name));
        text(&mut map, "description", &element.description);
        text(&mut map, "tags", &element.tags().join(","));
        text(&mut map, "url", &element.url);
        Self::details_json(&mut map, &element.details);
        if !element.relationships.is_empty() {
            map.insert(
                "relationships".into(),
                Value::Array(
                    element
                        .relationships
                        .iter()
                        .map(|&r| self.relationship_json(r))
                        .collect(),
                ),
            );
        }
        text(&mut map, "group", &element.group);
        map
    }

    fn children_of(&self, e: ElementRef, element_type: ElementType) -> Vec<ElementRef> {
        self.elements[e]
            .children
            .iter()
            .copied()
            .filter(|&c| self.elements[c].element_type == element_type)
            .collect()
    }

    fn component_json(&self, e: ElementRef) -> Map<String, Value> {
        let mut map = self.base_json(e);
        text(&mut map, "technology", &self.elements[e].technology);
        map
    }

    fn instance_json(&self, e: ElementRef) -> Map<String, Value> {
        let element = &self.elements[e];
        let mut map = self.base_json(e);
        map.remove("name");
        map.insert("environment".into(), json!(element.environment));
        map.insert("instanceId".into(), json!(element.instance_id));
        if !element.deployment_groups.is_empty() {
            map.insert("deploymentGroups".into(), json!(element.deployment_groups));
        }
        if !element.health_checks.is_empty() {
            map.insert(
                "healthChecks".into(),
                Value::Array(
                    element
                        .health_checks
                        .iter()
                        .map(|h| json!({"name": h.name, "url": h.url, "interval": h.interval, "timeout": h.timeout}))
                        .collect(),
                ),
            );
        }
        map
    }

    fn node_json(&self, e: ElementRef) -> Value {
        let element = &self.elements[e];
        let mut map = self.base_json(e);
        map.insert("environment".into(), json!(element.environment));
        text(&mut map, "technology", &element.technology);
        map.insert("instances".into(), json!(element.instances));
        if !element.deployment_groups.is_empty() {
            map.insert("deploymentGroups".into(), json!(element.deployment_groups));
        }
        let nodes = self.children_of(e, ElementType::DeploymentNode);
        if !nodes.is_empty() {
            map.insert(
                "children".into(),
                Value::Array(nodes.into_iter().map(|n| self.node_json(n)).collect()),
            );
        }
        let infrastructure = self.children_of(e, ElementType::InfrastructureNode);
        if !infrastructure.is_empty() {
            map.insert(
                "infrastructureNodes".into(),
                Value::Array(
                    infrastructure
                        .into_iter()
                        .map(|i| {
                            let mut m = self.base_json(i);
                            m.insert("environment".into(), json!(self.elements[i].environment));
                            text(&mut m, "technology", &self.elements[i].technology);
                            Value::Object(m)
                        })
                        .collect(),
                ),
            );
        }
        for (key, instance_type, of_key) in [
            (
                "softwareSystemInstances",
                ElementType::SoftwareSystemInstance,
                "softwareSystemId",
            ),
            (
                "containerInstances",
                ElementType::ContainerInstance,
                "containerId",
            ),
        ] {
            let instances = self.children_of(e, instance_type);
            if !instances.is_empty() {
                map.insert(
                    key.into(),
                    Value::Array(
                        instances
                            .into_iter()
                            .map(|i| {
                                let mut m = self.instance_json(i);
                                let of = self.elements[i]
                                    .instance_of
                                    .map(|o| self.elements[o].id.clone());
                                m.insert(of_key.into(), json!(of));
                                Value::Object(m)
                            })
                            .collect(),
                    ),
                );
            }
        }
        Value::Object(map)
    }

    /// The model as a workspace's JSON holds it.
    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        Self::details_json(&mut map, &self.details);
        map.remove("perspectives");
        let people: Vec<Value> = self
            .top_level(ElementType::Person)
            .into_iter()
            .map(|e| Value::Object(self.base_json(e)))
            .collect();
        let systems: Vec<Value> = self
            .top_level(ElementType::SoftwareSystem)
            .into_iter()
            .map(|s| {
                let mut m = self.base_json(s);
                let containers = self.elements[s].children.clone();
                if !containers.is_empty() {
                    m.insert(
                        "containers".into(),
                        Value::Array(
                            containers
                                .into_iter()
                                .map(|c| {
                                    let mut cm = self.component_json(c);
                                    let components = self.elements[c].children.clone();
                                    if !components.is_empty() {
                                        cm.insert(
                                            "components".into(),
                                            Value::Array(
                                                components
                                                    .into_iter()
                                                    .map(|x| Value::Object(self.component_json(x)))
                                                    .collect(),
                                            ),
                                        );
                                    }
                                    Value::Object(cm)
                                })
                                .collect(),
                        ),
                    );
                }
                Value::Object(m)
            })
            .collect();
        let custom: Vec<Value> = self
            .top_level(ElementType::CustomElement)
            .into_iter()
            .map(|e| {
                let mut m = self.base_json(e);
                text(&mut m, "metadata", &self.elements[e].metadata);
                Value::Object(m)
            })
            .collect();
        let nodes: Vec<Value> = self
            .top_level(ElementType::DeploymentNode)
            .into_iter()
            .map(|n| self.node_json(n))
            .collect();
        for (key, list) in [
            ("people", people),
            ("softwareSystems", systems),
            ("customElements", custom),
            ("deploymentNodes", nodes),
        ] {
            if !list.is_empty() {
                map.insert(key.into(), Value::Array(list));
            }
        }
        Value::Object(map)
    }
}

/// Sets `key` to `value` when it isn't empty.
fn text(map: &mut Map<String, Value>, key: &str, value: &str) {
    if !value.is_empty() {
        map.insert(key.into(), json!(value));
    }
}
