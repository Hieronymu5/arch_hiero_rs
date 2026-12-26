//! A C4 model's model, as a tree, and its views, each drawn from the model with everything at
//! its level, whatever the workspace's own views include: the whole model's context, each
//! system's containers, each container's components, and each environment's deployment. Each
//! system or container in one opens the view of what's in it. Where each element is in a view
//! is kept in the workspace's view of the same kind and scope, as Structurizr keeps it, so it
//! comes back from its JSON; elements without a place are laid out automatically.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::walk::each_element_mut;
use super::{from_stored, to_stored};
use crate::Workspace;
use crate::index::{ModelIndex, ModelType, index_model};
use crate::style::{relationship_style, structurizr_routing};
use crate::workspace::{
    ColorScheme, ComponentView, ContainerView, DeploymentView, ElementView, LandscapeView,
    ModelView, Properties, Relationship, RelationshipView, Routing as StructurizrRouting, Vertex,
    View,
};
use hiero_core::arrow_path::Routing;

/// What a tree entry is: an element of the model, or a deployment environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeKind {
    Element(ModelType),
    Environment,
}

/// An element of the model, with what it holds: a system's containers, a container's
/// components, a deployment node's nodes and what's deployed on it. A deployment environment,
/// which Structurizr keeps as a name on its nodes, is one too, by an id of its own (see
/// [`environment_id`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ModelTreeNode {
    pub id: String,
    pub kind: TreeKind,
    pub name: String,
    pub description: Option<String>,
    pub technology: Option<String>,
    pub children: Vec<ModelTreeNode>,
}

/// The views a C4 model draws, from the least detailed, then each environment's deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelViewKind {
    Context,
    Container,
    Component,
    Deployment,
}

impl ModelViewKind {
    /// Each view's tab's name.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Context => "System Context",
            Self::Container => "Container",
            Self::Component => "Component",
            Self::Deployment => "Deployment",
        }
    }
}

/// A view to draw: its kind, and what it's of.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModelViewChoice {
    pub kind: ModelViewKind,
    /// The system a container view is of, or the container a component view is of. The
    /// context view is of the whole model, so has none.
    pub scope_id: Option<String>,
    /// The deployment environment a deployment view is of.
    pub environment: Option<String>,
}

impl ModelViewChoice {
    pub const fn context() -> Self {
        Self {
            kind: ModelViewKind::Context,
            scope_id: None,
            environment: None,
        }
    }

    pub fn of(kind: ModelViewKind, scope_id: &str) -> Self {
        Self {
            kind,
            scope_id: Some(scope_id.to_owned()),
            environment: None,
        }
    }

    pub fn deployment(environment: &str) -> Self {
        Self {
            kind: ModelViewKind::Deployment,
            scope_id: None,
            environment: Some(environment.to_owned()),
        }
    }
}

/// The key that stands for `choice`, unique in the model, such as "container-12".
pub fn view_key(choice: &ModelViewChoice) -> String {
    match (choice.kind, &choice.scope_id) {
        (ModelViewKind::Deployment, _) => {
            format!("deployment-{}", choice.environment.as_deref().unwrap_or(""))
        }
        (ModelViewKind::Context, _) | (_, None) => kind_word(choice.kind).to_owned(),
        (kind, Some(scope)) => format!("{}-{scope}", kind_word(kind)),
    }
}

const fn kind_word(kind: ModelViewKind) -> &'static str {
    match kind {
        ModelViewKind::Context => "context",
        ModelViewKind::Container => "container",
        ModelViewKind::Component => "component",
        ModelViewKind::Deployment => "deployment",
    }
}

/// The choice `key` stands for, as [`view_key`] makes it.
pub fn choice_of_key(key: &str) -> Option<ModelViewChoice> {
    if key == "context" {
        return Some(ModelViewChoice::context());
    }
    if let Some(environment) = key.strip_prefix("deployment-") {
        return Some(ModelViewChoice::deployment(environment));
    }
    let (kind, scope) = key.split_once('-')?;
    let kind = match kind {
        "container" => ModelViewKind::Container,
        "component" => ModelViewKind::Component,
        _ => return None,
    };
    Some(ModelViewChoice::of(kind, scope))
}

/// The environment a node's tree entry stands for, by an id no element of the model has.
pub fn environment_id(environment: &str) -> String {
    format!("environment:{environment}")
}

/// The environment a tree entry's id stands for, if it stands for one.
pub fn environment_of_id(id: &str) -> Option<&str> {
    id.strip_prefix("environment:")
}

/// Whether `t` is deployment's: a node, infrastructure, or an instance.
pub const fn is_deployment_type(t: ModelType) -> bool {
    matches!(
        t,
        ModelType::DeploymentNode
            | ModelType::InfrastructureNode
            | ModelType::SoftwareSystemInstance
            | ModelType::ContainerInstance
    )
}

/// The environment a top-level node's `environment` says it's in: its own, or Structurizr's
/// default.
pub fn environment_named(environment: Option<&str>) -> String {
    environment
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .unwrap_or("Default")
        .to_owned()
}

/// The environment what's deployed is in: its outermost node's. None for anything else.
pub fn environment_in(index: &ModelIndex, id: &str) -> Option<String> {
    let mut entry = index.element(id)?;
    if !is_deployment_type(entry.model_type) {
        return None;
    }
    while let Some(parent) = entry.parent_id.as_deref().and_then(|p| index.element(p)) {
        entry = parent;
    }
    Some(environment_named(entry.environment.as_deref()))
}

/// The model's deployment environments, in the order their first nodes come.
pub fn environments_of(workspace: &Workspace) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for node in workspace
        .model
        .iter()
        .flat_map(|m| m.deployment_nodes.iter().flatten())
    {
        let name = environment_named(node.environment.as_deref());
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn trimmed(text: Option<&String>) -> Option<String> {
    text.map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

/// The model's deployment as a tree: each environment, with its deployment nodes, and under
/// each node its nested deployment nodes, infrastructure nodes, software system instances, and
/// container instances.
pub fn deployment_tree(workspace: &Workspace) -> Vec<ModelTreeNode> {
    let index = index_model(workspace);
    fn node_of(index: &ModelIndex, node: &crate::workspace::DeploymentNode) -> ModelTreeNode {
        let mut children: Vec<ModelTreeNode> = node
            .children
            .iter()
            .flatten()
            .map(|c| node_of(index, c))
            .collect();
        children.extend(
            node.infrastructure_nodes
                .iter()
                .flatten()
                .map(|i| ModelTreeNode {
                    id: i.element.item.id.clone(),
                    kind: TreeKind::Element(ModelType::InfrastructureNode),
                    name: i.element.name.clone(),
                    description: trimmed(i.element.description.as_ref()),
                    technology: trimmed(i.technology.as_ref()),
                    children: Vec::new(),
                }),
        );
        let instance = |id: &str, of: &str, description: Option<&String>, t: ModelType| {
            let target = index.element(of);
            ModelTreeNode {
                id: id.to_owned(),
                kind: TreeKind::Element(t),
                name: target.map_or_else(|| of.to_owned(), |e| e.name.clone()),
                description: trimmed(description)
                    .or_else(|| target.and_then(|e| trimmed(e.description.as_ref()))),
                technology: if t == ModelType::ContainerInstance {
                    target.and_then(|e| trimmed(e.technology.as_ref()))
                } else {
                    None
                },
                children: Vec::new(),
            }
        };
        children.extend(node.software_system_instances.iter().flatten().map(|i| {
            instance(
                &i.instance.item.id,
                &i.software_system_id,
                i.instance.description.as_ref(),
                ModelType::SoftwareSystemInstance,
            )
        }));
        children.extend(node.container_instances.iter().flatten().map(|i| {
            instance(
                &i.instance.item.id,
                &i.container_id,
                i.instance.description.as_ref(),
                ModelType::ContainerInstance,
            )
        }));
        ModelTreeNode {
            id: node.element.item.id.clone(),
            kind: TreeKind::Element(ModelType::DeploymentNode),
            name: node.element.name.clone(),
            description: trimmed(node.element.description.as_ref()),
            technology: trimmed(node.technology.as_ref()),
            children,
        }
    }
    let top: Vec<_> = workspace
        .model
        .iter()
        .flat_map(|m| m.deployment_nodes.iter().flatten())
        .collect();
    environments_of(workspace)
        .into_iter()
        .map(|environment| ModelTreeNode {
            id: environment_id(&environment),
            kind: TreeKind::Environment,
            children: top
                .iter()
                .filter(|n| environment_named(n.environment.as_deref()) == environment)
                .map(|n| node_of(&index, n))
                .collect(),
            name: environment,
            description: None,
            technology: None,
        })
        .collect()
}

/// The deployment views there are for `selected`: the one of the environment it is or is in,
/// or, with nothing selected, one for each environment.
pub fn deployment_views_for(workspace: &Workspace, selected: Option<&str>) -> Vec<ModelViewChoice> {
    let environments = environments_of(workspace);
    let chosen: Vec<String> = match selected {
        None => environments,
        Some(id) => match environment_of_id(id) {
            Some(e) => environments.into_iter().filter(|x| x == e).collect(),
            None => environment_in(&index_model(workspace), id)
                .into_iter()
                .collect(),
        },
    };
    chosen
        .iter()
        .map(|e| ModelViewChoice::deployment(e))
        .collect()
}

/// The model's people, software systems, with their containers and components, and other
/// elements.
pub fn model_tree(workspace: &Workspace) -> Vec<ModelTreeNode> {
    let Some(model) = &workspace.model else {
        return Vec::new();
    };
    let node = |id: &str,
                t: ModelType,
                name: &str,
                description: Option<&String>,
                technology: Option<&String>,
                children: Vec<ModelTreeNode>| ModelTreeNode {
        id: id.to_owned(),
        kind: TreeKind::Element(t),
        name: name.to_owned(),
        description: trimmed(description),
        technology: trimmed(technology),
        children,
    };
    let mut tree: Vec<ModelTreeNode> = model
        .people
        .iter()
        .flatten()
        .map(|p| {
            let e = &p.element;
            node(
                &e.item.id,
                ModelType::Person,
                &e.name,
                e.description.as_ref(),
                None,
                Vec::new(),
            )
        })
        .collect();
    for system in model.software_systems.iter().flatten() {
        let containers = system
            .containers
            .iter()
            .flatten()
            .map(|c| {
                let components = c
                    .components
                    .iter()
                    .flatten()
                    .map(|x| {
                        let e = &x.element;
                        node(
                            &e.item.id,
                            ModelType::Component,
                            &e.name,
                            e.description.as_ref(),
                            x.technology.as_ref(),
                            Vec::new(),
                        )
                    })
                    .collect();
                let e = &c.element;
                node(
                    &e.item.id,
                    ModelType::Container,
                    &e.name,
                    e.description.as_ref(),
                    c.technology.as_ref(),
                    components,
                )
            })
            .collect();
        let e = &system.element;
        tree.push(node(
            &e.item.id,
            ModelType::SoftwareSystem,
            &e.name,
            e.description.as_ref(),
            None,
            containers,
        ));
    }
    tree.extend(model.custom_elements.iter().flatten().map(|c| {
        let e = &c.element;
        node(
            &e.item.id,
            ModelType::CustomElement,
            &e.name,
            e.description.as_ref(),
            None,
            Vec::new(),
        )
    }));
    tree
}

/// What the context of the whole model shows: every person, system, and other element.
const OVERVIEW_TYPES: [ModelType; 3] = [
    ModelType::Person,
    ModelType::SoftwareSystem,
    ModelType::CustomElement,
];

/// The containers of a system, or the components of a container, in the model's order.
fn children_of<'a>(index: &'a ModelIndex, id: &str) -> Vec<&'a crate::index::ModelEntry> {
    index
        .elements()
        .iter()
        .filter(|e| {
            e.parent_id.as_deref() == Some(id)
                && matches!(e.model_type, ModelType::Container | ModelType::Component)
        })
        .collect()
}

/// The views there are for `selected`, in order: the whole model's context, then the
/// container view of the system it is or is in, when it holds a container, then the component
/// view of the container it is or is in, when it holds a component, as there's nothing to show
/// of one that holds nothing. An empty model has none.
pub fn views_for(workspace: &Workspace, selected: Option<&str>) -> Vec<ModelViewChoice> {
    let index = index_model(workspace);
    if !index
        .elements()
        .iter()
        .any(|e| OVERVIEW_TYPES.contains(&e.model_type))
    {
        return Vec::new();
    }
    let mut views = vec![ModelViewChoice::context()];
    let chosen = selected.and_then(|id| index.element(id));
    let container = match chosen {
        Some(e) if e.model_type == ModelType::Component => {
            e.parent_id.as_deref().and_then(|p| index.element(p))
        }
        Some(e) if e.model_type == ModelType::Container => Some(e),
        _ => None,
    };
    let system = match chosen {
        Some(e) if e.model_type == ModelType::SoftwareSystem => Some(e),
        _ => container.and_then(|c| c.parent_id.as_deref().and_then(|p| index.element(p))),
    };
    if let Some(system) = system
        && !children_of(&index, &system.id).is_empty()
    {
        views.push(ModelViewChoice::of(ModelViewKind::Container, &system.id));
    }
    if let Some(container) = container
        && !children_of(&index, &container.id).is_empty()
    {
        views.push(ModelViewChoice::of(ModelViewKind::Component, &container.id));
    }
    views
}

/// Every view the model has, in the order of its tree: the whole model's context, then each
/// software system's container view, each followed by the component views of its containers,
/// for those that hold something, then each environment's deployment. An empty model has none.
pub fn all_views(workspace: &Workspace) -> Vec<ModelViewChoice> {
    if views_for(workspace, None).is_empty() {
        return Vec::new();
    }
    let index = index_model(workspace);
    let mut views = vec![ModelViewChoice::context()];
    for system in index
        .elements()
        .iter()
        .filter(|e| e.model_type == ModelType::SoftwareSystem)
    {
        let containers = children_of(&index, &system.id);
        if containers.is_empty() {
            continue;
        }
        views.push(ModelViewChoice::of(ModelViewKind::Container, &system.id));
        for container in containers {
            if !children_of(&index, &container.id).is_empty() {
                views.push(ModelViewChoice::of(ModelViewKind::Component, &container.id));
            }
        }
    }
    views.extend(deployment_views_for(workspace, None));
    views
}

/// What a view is called, such as "Container View: Voyago". The context view is named after
/// the workspace.
pub fn view_name(workspace: &Workspace, choice: &ModelViewChoice) -> String {
    let index = index_model(workspace);
    let scope = choice.scope_id.as_deref().and_then(|s| index.element(s));
    let scope_name = scope.map_or("", |s| s.name.as_str());
    match choice.kind {
        ModelViewKind::Context => match workspace.name.as_deref().map(str::trim) {
            Some(name) if !name.is_empty() => format!("System Context View: {name}"),
            _ => "System Context View".to_owned(),
        },
        ModelViewKind::Container => format!("Container View: {scope_name}"),
        ModelViewKind::Component => {
            let system = scope
                .and_then(|s| s.parent_id.as_deref())
                .and_then(|p| index.element(p));
            match system {
                Some(system) => format!("Component View: {} - {scope_name}", system.name),
                None => format!("Component View: {scope_name}"),
            }
        }
        ModelViewKind::Deployment => format!(
            "Deployment View: {}",
            choice.environment.as_deref().unwrap_or("")
        ),
    }
}

/// The deployment view property keeping the elements hidden from it, by id, separated by
/// commas.
pub const HIDDEN_ELEMENTS_PROPERTY: &str = "archhiero.hiddenElements";
/// The deployment view property keeping the relationships hidden from it, each as
/// "source->destination", separated by commas.
pub const HIDDEN_RELATIONSHIPS_PROPERTY: &str = "archhiero.hiddenRelationships";

fn split_hidden(value: Option<&String>) -> Vec<String> {
    value
        .map(|v| {
            v.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The workspace's own view `choice` is kept as: the first system landscape view for the
/// whole model's context, the first container view of the system, the first component view
/// of the container, or the first deployment view of the environment that's of no one system.
pub fn stored_view<'a>(
    workspace: &'a Workspace,
    choice: &ModelViewChoice,
) -> Option<&'a ModelView> {
    let views = workspace.views.as_ref()?;
    match choice.kind {
        ModelViewKind::Context => views
            .system_landscape_views
            .as_ref()?
            .first()
            .map(|v| &v.view),
        ModelViewKind::Container => views
            .container_views
            .as_ref()?
            .iter()
            .find(|v| v.view.software_system_id == choice.scope_id)
            .map(|v| &v.view),
        ModelViewKind::Component => views
            .component_views
            .as_ref()?
            .iter()
            .find(|v| Some(&v.container_id) == choice.scope_id.as_ref())
            .map(|v| &v.view),
        ModelViewKind::Deployment => views
            .deployment_views
            .as_ref()?
            .iter()
            .find(|v| {
                Some(&v.environment) == choice.environment.as_ref()
                    && v.view.software_system_id.is_none()
            })
            .map(|v| &v.view),
    }
}

/// Elements and relationships hidden from `environment`'s deployment view, those still in the
/// model: elements by id, and relationships as "source->destination".
pub fn hidden_in_deployment(
    workspace: &Workspace,
    environment: &str,
) -> (Vec<String>, Vec<String>) {
    let choice = ModelViewChoice::deployment(environment);
    let Some(properties) = stored_view(workspace, &choice).and_then(|v| v.view.properties.as_ref())
    else {
        return (Vec::new(), Vec::new());
    };
    let full = with_implied_relationships(workspace);
    let index = index_model(&full);
    let in_environment: HashSet<&str> = index
        .elements()
        .iter()
        .filter(|e| environment_in(&index, &e.id).as_deref() == Some(environment))
        .map(|e| e.id.as_str())
        .collect();
    let elements = split_hidden(properties.get(HIDDEN_ELEMENTS_PROPERTY))
        .into_iter()
        .filter(|id| in_environment.contains(id.as_str()))
        .collect();
    let pairs: HashSet<String> = index
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .filter(|r| {
            in_environment.contains(r.source_id.as_str())
                && in_environment.contains(r.destination_id.as_str())
        })
        .map(|r| format!("{}->{}", r.source_id, r.destination_id))
        .collect();
    let relationships = split_hidden(properties.get(HIDDEN_RELATIONSHIPS_PROPERTY))
        .into_iter()
        .filter(|p| pairs.contains(p))
        .collect();
    (elements, relationships)
}

/// Whether `id`, or what it's in, is among `hidden`.
fn is_hidden(index: &ModelIndex, hidden: &HashSet<String>, id: &str) -> bool {
    let mut at = index.element(id);
    while let Some(entry) = at {
        if hidden.contains(&entry.id) {
            return true;
        }
        at = entry.parent_id.as_deref().and_then(|p| index.element(p));
    }
    false
}

/// `workspace` with an element, or the relationship from `source` to `destination`, hidden
/// from `environment`'s deployment view, leaving the model itself as it is. The same workspace
/// when it's hidden already.
pub fn with_hidden_in_deployment(
    workspace: &Workspace,
    environment: &str,
    element: Option<&str>,
    relationship: Option<(&str, &str)>,
) -> Workspace {
    let choice = ModelViewChoice::deployment(environment);
    let stored = stored_view(workspace, &choice);
    let mut properties: Properties = stored
        .and_then(|v| v.view.properties.clone())
        .unwrap_or_default();
    let mut elements: Vec<String> = split_hidden(properties.get(HIDDEN_ELEMENTS_PROPERTY));
    let mut relationships: Vec<String> =
        split_hidden(properties.get(HIDDEN_RELATIONSHIPS_PROPERTY));
    let mut changed = false;
    if let Some(id) = element
        && !elements.iter().any(|e| e == id)
    {
        elements.push(id.to_owned());
        changed = true;
    }
    if let Some((source, destination)) = relationship {
        let pair = format!("{source}->{destination}");
        if !relationships.contains(&pair) {
            relationships.push(pair);
            changed = true;
        }
    }
    if !changed {
        return workspace.clone();
    }
    if !elements.is_empty() {
        properties.insert(HIDDEN_ELEMENTS_PROPERTY.into(), elements.join(","));
    }
    if !relationships.is_empty() {
        properties.insert(
            HIDDEN_RELATIONSHIPS_PROPERTY.into(),
            relationships.join(","),
        );
    }
    let full = with_implied_relationships(workspace);
    let full_index = index_model(&full);
    let hidden: HashSet<String> = elements.into_iter().collect();
    let hidden_pairs: HashSet<String> = relationships.into_iter().collect();
    let visible: Vec<String> = full_index
        .elements()
        .iter()
        .filter(|e| {
            environment_in(&full_index, &e.id).as_deref() == Some(environment)
                && !is_hidden(&full_index, &hidden, &e.id)
        })
        .map(|e| e.id.clone())
        .collect();
    let places: HashMap<&str, &ElementView> = stored
        .and_then(|v| v.elements.as_ref())
        .into_iter()
        .flatten()
        .map(|e| (e.id.as_str(), e))
        .collect();
    let element_views: Vec<ElementView> = visible
        .iter()
        .map(|id| {
            places.get(id.as_str()).map_or_else(
                || ElementView {
                    id: id.clone(),
                    ..ElementView::default()
                },
                |e| (*e).clone(),
            )
        })
        .collect();
    let visible: HashSet<&str> = visible.iter().map(String::as_str).collect();
    let relationship_views: Vec<RelationshipView> = index_model(workspace)
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .filter(|r| {
            visible.contains(r.source_id.as_str())
                && visible.contains(r.destination_id.as_str())
                && !hidden_pairs.contains(&format!("{}->{}", r.source_id, r.destination_id))
        })
        .map(|r| kept_line(stored, &r.item.id))
        .collect();
    let mut next = workspace.clone();
    let key = new_view_key(workspace, &choice);
    let list = next
        .views
        .get_or_insert_with(Default::default)
        .deployment_views
        .get_or_insert_with(Vec::new);
    let at = list
        .iter()
        .position(|v| v.environment == environment && v.view.software_system_id.is_none());
    match at {
        Some(at) => {
            let view = &mut list[at].view;
            view.elements = Some(element_views);
            view.relationships = Some(relationship_views);
            view.view.properties = Some(properties);
        }
        None => list.push(DeploymentView {
            view: ModelView {
                view: View {
                    key,
                    properties: Some(properties),
                    ..View::default()
                },
                elements: Some(element_views),
                relationships: Some(relationship_views),
                ..ModelView::default()
            },
            environment: environment.to_owned(),
        }),
    }
    next
}

/// `workspace` with everything hidden from `environment`'s deployment view shown again, each
/// element where it was. The same workspace when nothing's hidden.
pub fn with_all_shown_in_deployment(workspace: &Workspace, environment: &str) -> Workspace {
    let choice = ModelViewChoice::deployment(environment);
    let Some(stored) = stored_view(workspace, &choice) else {
        return workspace.clone();
    };
    let Some(properties) = &stored.view.properties else {
        return workspace.clone();
    };
    if !properties.contains_key(HIDDEN_ELEMENTS_PROPERTY)
        && !properties.contains_key(HIDDEN_RELATIONSHIPS_PROPERTY)
    {
        return workspace.clone();
    }
    let mut rest = properties.clone();
    rest.remove(HIDDEN_ELEMENTS_PROPERTY);
    rest.remove(HIDDEN_RELATIONSHIPS_PROPERTY);
    let index = index_model(workspace);
    let in_environment: Vec<String> = index
        .elements()
        .iter()
        .filter(|e| environment_in(&index, &e.id).as_deref() == Some(environment))
        .map(|e| e.id.clone())
        .collect();
    let places: HashMap<&str, &ElementView> = stored
        .elements
        .iter()
        .flatten()
        .map(|e| (e.id.as_str(), e))
        .collect();
    let element_views: Vec<ElementView> = in_environment
        .iter()
        .map(|id| {
            places.get(id.as_str()).map_or_else(
                || ElementView {
                    id: id.clone(),
                    ..ElementView::default()
                },
                |e| (*e).clone(),
            )
        })
        .collect();
    let ids: HashSet<&str> = in_environment.iter().map(String::as_str).collect();
    let relationship_views: Vec<RelationshipView> = index
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .filter(|r| ids.contains(r.source_id.as_str()) && ids.contains(r.destination_id.as_str()))
        .map(|r| kept_line(Some(stored), &r.item.id))
        .collect();
    let mut next = workspace.clone();
    if let Some(view) = next
        .views
        .as_mut()
        .and_then(|v| v.deployment_views.as_mut())
        .and_then(|list| {
            list.iter_mut()
                .find(|v| v.environment == environment && v.view.software_system_id.is_none())
        })
    {
        view.view.elements = Some(element_views);
        view.view.relationships = Some(relationship_views);
        view.view.view.properties = (!rest.is_empty()).then_some(rest);
    }
    next
}

mod layout;
use layout::kept_line;
pub use layout::{
    RouteEdit, as_shown, deployment_groups_of, hidden_elements, hidden_relationships, is_view_key,
    new_view_key, relationship_between, same_deployment_groups, shown_elements, view_elements,
    view_keys, with_implied_relationships, with_view_places, with_view_relationship_routes,
};

#[cfg(test)]
mod tests;
