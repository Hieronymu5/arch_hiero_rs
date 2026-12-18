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
use crate::arrow_path::Routing;
use crate::structurizr::Workspace;
use crate::structurizr::index::{ModelIndex, ModelType, index_model};
use crate::structurizr::style::{relationship_style, structurizr_routing};
use crate::structurizr::workspace::{
    ColorScheme, ComponentView, ContainerView, DeploymentView, ElementView, LandscapeView,
    ModelView, Properties, Relationship, RelationshipView, Routing as StructurizrRouting, Vertex,
    View,
};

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
    fn node_of(
        index: &ModelIndex,
        node: &crate::structurizr::workspace::DeploymentNode,
    ) -> ModelTreeNode {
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
fn children_of<'a>(
    index: &'a ModelIndex,
    id: &str,
) -> Vec<&'a crate::structurizr::index::ModelEntry> {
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

/// The elements a view of `choice` shows: everything at its level, joined to anything or not.
/// The whole model's context: every person, system, and custom element. A system's container
/// view: its containers, and every person, other system, and custom element. A container's
/// component view: its components, its system's other containers, and every person, other
/// system, and custom element. An environment's deployment view: everything deployed in it.
/// None when what it's of isn't in the model.
pub fn view_elements(index: &ModelIndex, choice: &ModelViewChoice) -> Option<Vec<String>> {
    let mut ids: Vec<String> = Vec::new();
    let outside = |ids: &mut Vec<String>, except: Option<&str>| {
        for entry in index.elements() {
            if OVERVIEW_TYPES.contains(&entry.model_type) && Some(entry.id.as_str()) != except {
                ids.push(entry.id.clone());
            }
        }
    };
    match choice.kind {
        ModelViewKind::Context => {
            outside(&mut ids, None);
            Some(ids)
        }
        ModelViewKind::Deployment => {
            for entry in index.elements() {
                if environment_in(index, &entry.id).as_deref() == choice.environment.as_deref() {
                    ids.push(entry.id.clone());
                }
            }
            (!ids.is_empty()).then_some(ids)
        }
        kind => {
            let scope = index.element(choice.scope_id.as_deref()?)?;
            let wanted = if kind == ModelViewKind::Component {
                ModelType::Container
            } else {
                ModelType::SoftwareSystem
            };
            if scope.model_type != wanted {
                return None;
            }
            ids.extend(children_of(index, &scope.id).iter().map(|c| c.id.clone()));
            if kind == ModelViewKind::Component
                && let Some(system) = &scope.parent_id
            {
                ids.extend(
                    children_of(index, system)
                        .iter()
                        .filter(|s| s.id != scope.id)
                        .map(|s| s.id.clone()),
                );
            }
            let except = if kind == ModelViewKind::Component {
                scope.parent_id.as_deref()
            } else {
                Some(scope.id.as_str())
            };
            outside(&mut ids, except);
            Some(ids)
        }
    }
}

/// The relationships hidden from `choice`'s view, as "source->destination": only a deployment
/// view hides any.
pub fn hidden_relationships(
    stored: Option<&ModelView>,
    choice: &ModelViewChoice,
) -> HashSet<String> {
    if choice.kind != ModelViewKind::Deployment {
        return HashSet::new();
    }
    split_hidden(
        stored
            .and_then(|v| v.view.properties.as_ref())
            .and_then(|p| p.get(HIDDEN_RELATIONSHIPS_PROPERTY)),
    )
    .into_iter()
    .collect()
}

/// The elements hidden from `choice`'s view, by id: only a deployment view hides any.
pub fn hidden_elements(stored: Option<&ModelView>, choice: &ModelViewChoice) -> HashSet<String> {
    if choice.kind != ModelViewKind::Deployment {
        return HashSet::new();
    }
    split_hidden(
        stored
            .and_then(|v| v.view.properties.as_ref())
            .and_then(|p| p.get(HIDDEN_ELEMENTS_PROPERTY)),
    )
    .into_iter()
    .collect()
}

/// The elements `choice`'s view shows, those hidden from it left out, with what's in them.
pub fn shown_elements(
    index: &ModelIndex,
    stored: Option<&ModelView>,
    choice: &ModelViewChoice,
) -> Option<Vec<String>> {
    let hidden = hidden_elements(stored, choice);
    let ids = view_elements(index, choice)?;
    Some(
        ids.into_iter()
            .filter(|id| !is_hidden(index, &hidden, id))
            .collect(),
    )
}

/// `workspace` with `places`, where each element of `choice`'s view is in Structurizr's units,
/// by its model id, kept in the workspace's own view of the same kind and scope, with the
/// model's relationships between them. The view stops laying itself out, as it's been
/// arranged by hand. A view is added when there's none, keyed after what it's of. The same
/// workspace when nothing moved.
pub fn with_view_places(
    workspace: &Workspace,
    choice: &ModelViewChoice,
    places: &[(String, f64, f64)],
) -> Workspace {
    let element_views: Vec<ElementView> = places
        .iter()
        .map(|(id, x, y)| ElementView {
            id: id.clone(),
            x: Some(*x),
            y: Some(*y),
        })
        .collect();
    let stored = stored_view(workspace, choice);
    let same = stored.is_some_and(|s| {
        s.automatic_layout.is_none()
            && s.elements.as_ref().is_some_and(|e| {
                e.len() == element_views.len()
                    && element_views.iter().all(|p| e.iter().any(|q| q == p))
            })
    });
    if same {
        return workspace.clone();
    }
    let hidden = hidden_relationships(stored, choice);
    let ids: HashSet<&str> = places.iter().map(|(id, ..)| id.as_str()).collect();
    let shown = |r: &Relationship| {
        ids.contains(r.source_id.as_str())
            && ids.contains(r.destination_id.as_str())
            && !hidden.contains(&format!("{}->{}", r.source_id, r.destination_id))
    };
    let own = index_model(workspace);
    let mut relationship_views: Vec<RelationshipView> = own
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .filter(|r| shown(r))
        .map(|r| kept_line(stored, &r.item.id))
        .collect();
    // Implied relationships, which the view keeps only for their lines, while they're shown.
    let full = index_model(&with_implied_relationships(workspace));
    relationship_views.extend(
        stored
            .and_then(|v| v.relationships.as_ref())
            .into_iter()
            .flatten()
            .filter(|kept| {
                own.relationship(&kept.id).is_none()
                    && has_line(kept)
                    && full
                        .relationship(&kept.id)
                        .is_some_and(|r| shown(&r.relationship))
            })
            .cloned(),
    );
    let key = new_view_key(workspace, choice);
    let mut next = workspace.clone();
    let views = next.views.get_or_insert_with(Default::default);
    let placed = |view: &mut ModelView| {
        view.automatic_layout = None;
        view.elements = Some(element_views.clone());
        view.relationships = Some(relationship_views.clone());
    };
    let fresh = || ModelView {
        view: View {
            key: key.clone(),
            ..View::default()
        },
        elements: Some(element_views.clone()),
        relationships: Some(relationship_views.clone()),
        ..ModelView::default()
    };
    match choice.kind {
        ModelViewKind::Context => {
            let list = views.system_landscape_views.get_or_insert_with(Vec::new);
            match list.first_mut() {
                Some(v) => placed(&mut v.view),
                None => list.push(LandscapeView {
                    view: fresh(),
                    ..LandscapeView::default()
                }),
            }
        }
        ModelViewKind::Container => {
            let list = views.container_views.get_or_insert_with(Vec::new);
            match list
                .iter_mut()
                .find(|v| v.view.software_system_id == choice.scope_id)
            {
                Some(v) => placed(&mut v.view),
                None => list.push(ContainerView {
                    view: ModelView {
                        software_system_id: choice.scope_id.clone(),
                        ..fresh()
                    },
                    ..ContainerView::default()
                }),
            }
        }
        ModelViewKind::Component => {
            let list = views.component_views.get_or_insert_with(Vec::new);
            match list
                .iter_mut()
                .find(|v| Some(&v.container_id) == choice.scope_id.as_ref())
            {
                Some(v) => placed(&mut v.view),
                None => list.push(ComponentView {
                    view: fresh(),
                    container_id: choice.scope_id.clone().unwrap_or_default(),
                    ..ComponentView::default()
                }),
            }
        }
        ModelViewKind::Deployment => {
            let environment = choice.environment.clone().unwrap_or_default();
            let list = views.deployment_views.get_or_insert_with(Vec::new);
            match list
                .iter_mut()
                .find(|v| v.environment == environment && v.view.software_system_id.is_none())
            {
                Some(v) => placed(&mut v.view),
                None => list.push(DeploymentView {
                    view: fresh(),
                    environment,
                }),
            }
        }
    }
    next
}

/// The relationship `id` as `stored` keeps it, with its line, or else as it is.
fn kept_line(stored: Option<&ModelView>, id: &str) -> RelationshipView {
    stored
        .and_then(|v| v.relationships.as_ref())
        .and_then(|list| list.iter().find(|r| r.id == id))
        .cloned()
        .unwrap_or_else(|| RelationshipView {
            id: id.to_owned(),
            ..RelationshipView::default()
        })
}

/// Whether a relationship on a view is drawn its own way there: routed, through corners, or
/// with its text moved along it.
fn has_line(view: &RelationshipView) -> bool {
    view.routing.is_some()
        || view.vertices.as_ref().is_some_and(|v| !v.is_empty())
        || view.position.is_some()
}

/// A relationship's line edited on a view: its routing, its corners, in Structurizr's units,
/// and how far along it its text has been moved, unset on the middle.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteEdit {
    pub routing: Routing,
    pub vertices: Vec<Vertex>,
    pub label_position: Option<u8>,
}

/// `workspace` with the lines of relationships edited on `choice`'s view, `routes` by
/// relationship id, kept on it: each routing and text position, left out when it's the
/// relationship style's own, and corners. As corners are only where they are beside the elements, a view with any places
/// its elements, at `places` (as `with_view_places` takes them), and stops laying itself out. The same workspace when nothing changed.
pub fn with_view_relationship_routes(
    workspace: &Workspace,
    choice: &ModelViewChoice,
    places: &[(String, f64, f64)],
    routes: &HashMap<String, RouteEdit>,
) -> Workspace {
    let stored = stored_view(workspace, choice);
    let full = with_implied_relationships(workspace);
    let full_index = index_model(&full);
    let own = index_model(workspace);
    let hidden = hidden_relationships(stored, choice);
    let ids: HashSet<&str> = places.iter().map(|(id, ..)| id.as_str()).collect();
    let configuration = workspace
        .views
        .as_ref()
        .and_then(|v| v.configuration.as_ref());
    let mut any_vertices = false;
    let mut relationships: Vec<RelationshipView> = Vec::new();
    for entry in full_index.relationships() {
        let r = &entry.relationship;
        if !ids.contains(r.source_id.as_str())
            || !ids.contains(r.destination_id.as_str())
            || hidden.contains(&format!("{}->{}", r.source_id, r.destination_id))
        {
            continue;
        }
        let mut line = kept_line(stored, &r.item.id);
        if let Some(edit) = routes.get(&r.item.id) {
            let style = relationship_style(configuration, &entry.tags, ColorScheme::Light);
            let wanted = structurizr_routing(edit.routing).unwrap_or(StructurizrRouting::Direct);
            line.routing =
                (wanted != style.routing.unwrap_or(StructurizrRouting::Direct)).then_some(wanted);
            line.vertices = (!edit.vertices.is_empty()).then(|| edit.vertices.clone());
            // Where its text sits, left out when that's where its style puts it, which is the
            // middle unless the style says.
            let wanted = f64::from(edit.label_position.unwrap_or(50).min(100));
            line.position =
                ((wanted - style.position.unwrap_or(50.0)).abs() > f64::EPSILON).then_some(wanted);
        }
        any_vertices |= line.vertices.as_ref().is_some_and(|v| !v.is_empty());
        // An implied relationship is kept only for its line.
        if own.relationship(&r.item.id).is_none() && !has_line(&line) {
            continue;
        }
        relationships.push(line);
    }
    let laid_out = stored.is_some_and(|v| v.automatic_layout.is_some());
    if stored.and_then(|v| v.relationships.as_ref()) == Some(&relationships)
        && !(any_vertices && laid_out)
    {
        return workspace.clone();
    }
    let mut next = if any_vertices || stored.is_none() {
        with_view_places(workspace, choice, places)
    } else {
        workspace.clone()
    };
    if let Some(view) = stored_view_mut(&mut next, choice) {
        view.relationships = Some(relationships);
    }
    next
}

/// The view of `choice` that `workspace` keeps, to change.
fn stored_view_mut<'a>(
    workspace: &'a mut Workspace,
    choice: &ModelViewChoice,
) -> Option<&'a mut ModelView> {
    let views = workspace.views.as_mut()?;
    match choice.kind {
        ModelViewKind::Context => views
            .system_landscape_views
            .as_mut()?
            .first_mut()
            .map(|v| &mut v.view),
        ModelViewKind::Container => views
            .container_views
            .as_mut()?
            .iter_mut()
            .find(|v| v.view.software_system_id == choice.scope_id)
            .map(|v| &mut v.view),
        ModelViewKind::Component => views
            .component_views
            .as_mut()?
            .iter_mut()
            .find(|v| Some(&v.container_id) == choice.scope_id.as_ref())
            .map(|v| &mut v.view),
        ModelViewKind::Deployment => views
            .deployment_views
            .as_mut()?
            .iter_mut()
            .find(|v| {
                Some(&v.environment) == choice.environment.as_ref()
                    && v.view.software_system_id.is_none()
            })
            .map(|v| &mut v.view),
    }
}

/// Every view key the workspace has.
pub fn view_keys(workspace: &Workspace) -> HashSet<String> {
    let value = to_stored(workspace);
    let mut keys = HashSet::new();
    if let Some(views) = value.get("views").and_then(Value::as_object) {
        for list in views.values().filter_map(Value::as_array) {
            for view in list {
                if let Some(key) = view.get("key").and_then(Value::as_str) {
                    keys.insert(key.to_owned());
                }
            }
        }
    }
    keys
}

/// What a Structurizr view's key can be made of.
pub fn is_view_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A key for a new view of `choice`, after what it's of, such as "Containers-Voyago", that no
/// other view of the workspace has.
pub fn new_view_key(workspace: &Workspace, choice: &ModelViewChoice) -> String {
    let clean = |text: &str| {
        let mut out = String::new();
        let mut dash = false;
        for c in text.chars() {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                if dash {
                    out.push('-');
                }
                dash = false;
                out.push(c);
            } else {
                dash = true;
            }
        }
        if dash {
            out.push('-');
        }
        out
    };
    let index = index_model(workspace);
    let scope_name = choice
        .scope_id
        .as_deref()
        .and_then(|s| index.element(s))
        .map(|e| clean(&e.name).trim_matches('-').to_owned())
        .unwrap_or_default();
    let base = match choice.kind {
        ModelViewKind::Context => "SystemLandscape".to_owned(),
        ModelViewKind::Deployment => {
            let environment = clean(choice.environment.as_deref().unwrap_or(""));
            format!(
                "Deployment-{}",
                if environment.is_empty() {
                    "Default"
                } else {
                    &environment
                }
            )
        }
        kind => {
            let name = if scope_name.is_empty() {
                choice.scope_id.clone().unwrap_or_default()
            } else {
                scope_name
            };
            format!(
                "{}-{name}",
                if kind == ModelViewKind::Container {
                    "Containers"
                } else {
                    "Components"
                }
            )
        }
    };
    let taken = view_keys(workspace);
    let mut key = if is_view_key(&base) {
        base.clone()
    } else {
        kind_word(choice.kind).to_owned()
    };
    let mut n = 2;
    while taken.contains(&key) {
        key = format!("{base}-{n}");
        n += 1;
    }
    key
}

/// `workspace` as ArchHiero shows it, to write as DSL that Structurizr shows the same: with
/// the relationships its relationships imply and their copies on deployed instances, as
/// Structurizr reads the DSL with implied relationships off, and each deployment view holding
/// every relationship between its elements that isn't hidden from it.
pub fn as_shown(workspace: &Workspace) -> Workspace {
    let mut full = with_implied_relationships(workspace);
    let relationships: Vec<(String, String, String)> = index_model(&full)
        .relationships()
        .iter()
        .map(|r| {
            let r = &r.relationship;
            (
                r.item.id.clone(),
                r.source_id.clone(),
                r.destination_id.clone(),
            )
        })
        .collect();
    if let Some(list) = full
        .views
        .as_mut()
        .and_then(|v| v.deployment_views.as_mut())
    {
        for view in list {
            let ids: HashSet<String> = view
                .view
                .elements
                .iter()
                .flatten()
                .map(|e| e.id.clone())
                .collect();
            let hidden: HashSet<String> = split_hidden(
                view.view
                    .view
                    .properties
                    .as_ref()
                    .and_then(|p| p.get(HIDDEN_RELATIONSHIPS_PROPERTY)),
            )
            .into_iter()
            .collect();
            let kept: HashMap<String, RelationshipView> = view
                .view
                .relationships
                .iter()
                .flatten()
                .map(|r| (r.id.clone(), r.clone()))
                .collect();
            view.view.relationships = Some(
                relationships
                    .iter()
                    .filter(|(_, s, d)| {
                        ids.contains(s) && ids.contains(d) && !hidden.contains(&format!("{s}->{d}"))
                    })
                    .map(|(id, ..)| {
                        kept.get(id).cloned().unwrap_or_else(|| RelationshipView {
                            id: id.clone(),
                            ..RelationshipView::default()
                        })
                    })
                    .collect(),
            );
        }
    }
    full
}

/// An element, then the container and system it's in.
fn lineage(index: &ModelIndex, id: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut at = index.element(id);
    while let Some(entry) = at {
        ids.push(entry.id.clone());
        at = entry.parent_id.as_deref().and_then(|p| index.element(p));
    }
    ids
}

/// The deployment groups of `id` and the nodes it's on.
pub fn deployment_groups_of(index: &ModelIndex, id: &str) -> BTreeSet<String> {
    let mut groups = BTreeSet::new();
    let mut at = index.element(id);
    while let Some(entry) = at {
        groups.extend(entry.deployment_groups.iter().cloned());
        at = entry.parent_id.as_deref().and_then(|p| index.element(p));
    }
    groups
}

/// Whether two instances share a deployment group, or neither is in any.
pub fn same_deployment_groups(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    (a.is_empty() && b.is_empty()) || a.iter().any(|g| b.contains(g))
}

/// `workspace` with the relationships its relationships imply, as Structurizr's default
/// strategy adds them: one from each of a relationship's source and the system and container
/// it's in, to each of its destination and the system and container that's in, unless one is
/// inside the other or there's one between them already, and copies of each on the instances
/// deployed of its ends in the same environment and deployment group. Each says which it was
/// implied by. A model whose DSL already implied them gains none, so it's the same either way.
pub fn with_implied_relationships(workspace: &Workspace) -> Workspace {
    let index = index_model(workspace);
    let relationships: Vec<&crate::structurizr::workspace::Relationship> = index
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .collect();
    let is_static = |id: &str| index.element(id).is_some_and(|e| e.model_type.is_static());
    let mut pairs: HashSet<(String, String)> = relationships
        .iter()
        .map(|r| (r.source_id.clone(), r.destination_id.clone()))
        .collect();
    let taken: HashSet<String> = index
        .elements()
        .iter()
        .map(|e| e.id.clone())
        .chain(relationships.iter().map(|r| r.item.id.clone()))
        .collect();
    let mut next = 0;
    let mut new_id = || loop {
        next += 1;
        let id = format!("implied-{next}");
        if !taken.contains(&id) {
            return id;
        }
    };
    let mut added: Vec<Value> = Vec::new();
    let mut implied_static: Vec<Value> = Vec::new();
    let made = |id: String,
                source: &str,
                destination: &str,
                r: &crate::structurizr::workspace::Relationship,
                tagged: bool| {
        let mut m = Map::new();
        m.insert("id".into(), json!(id));
        m.insert("sourceId".into(), json!(source));
        m.insert("destinationId".into(), json!(destination));
        if let Some(d) = r.description.as_deref().filter(|d| !d.is_empty()) {
            m.insert("description".into(), json!(d));
        }
        if let Some(t) = r.technology.as_deref().filter(|t| !t.is_empty()) {
            m.insert("technology".into(), json!(t));
        }
        if let Some(style) = &r.interaction_style {
            m.insert(
                "interactionStyle".into(),
                serde_json::to_value(style).unwrap_or_default(),
            );
        }
        if tagged {
            m.insert("tags".into(), json!("Relationship"));
        }
        m.insert("linkedRelationshipId".into(), json!(r.item.id));
        Value::Object(m)
    };
    for r in &relationships {
        if !is_static(&r.source_id) || !is_static(&r.destination_id) {
            continue;
        }
        let sources = lineage(&index, &r.source_id);
        let destinations = lineage(&index, &r.destination_id);
        for source in &sources {
            for destination in &destinations {
                if destinations.contains(source) || sources.contains(destination) {
                    continue;
                }
                if !pairs.insert((source.clone(), destination.clone())) {
                    continue;
                }
                let implied = made(new_id(), source, destination, r, true);
                added.push(implied.clone());
                implied_static.push(implied);
            }
        }
    }
    // Copies of static relationships, given and implied, on the instances deployed of their
    // ends, in the same environment and deployment group, unless there's one already.
    struct Deployed {
        id: String,
        of: String,
        environment: Option<String>,
        groups: BTreeSet<String>,
    }
    let instances: Vec<Deployed> = index
        .elements()
        .iter()
        .filter(|e| {
            matches!(
                e.model_type,
                ModelType::ContainerInstance | ModelType::SoftwareSystemInstance
            )
        })
        .map(|e| Deployed {
            id: e.id.clone(),
            of: e.instance_of.clone().unwrap_or_default(),
            environment: environment_in(&index, &e.id),
            groups: deployment_groups_of(&index, &e.id),
        })
        .collect();
    if !instances.is_empty() {
        let mut described: HashSet<(String, String, String)> = relationships
            .iter()
            .map(|r| {
                (
                    r.source_id.clone(),
                    r.destination_id.clone(),
                    r.description.clone().unwrap_or_default(),
                )
            })
            .collect();
        let implied_typed: Vec<crate::structurizr::workspace::Relationship> = implied_static
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect();
        let statics = relationships
            .iter()
            .copied()
            .chain(implied_typed.iter())
            .filter(|r| is_static(&r.source_id) && is_static(&r.destination_id));
        for r in statics {
            for source in instances.iter().filter(|i| i.of == r.source_id) {
                for destination in &instances {
                    if destination.of != r.destination_id
                        || source.id == destination.id
                        || source.environment != destination.environment
                        || !same_deployment_groups(&source.groups, &destination.groups)
                    {
                        continue;
                    }
                    let key = (
                        source.id.clone(),
                        destination.id.clone(),
                        r.description.clone().unwrap_or_default(),
                    );
                    if !described.insert(key) {
                        continue;
                    }
                    added.push(made(new_id(), &source.id, &destination.id, r, false));
                }
            }
        }
    }
    if added.is_empty() {
        return workspace.clone();
    }
    let mut value = to_stored(workspace);
    each_element_mut(&mut value, &mut |element| {
        let id = element
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let mine: Vec<Value> = added
            .iter()
            .filter(|r| r.get("sourceId").and_then(Value::as_str) == Some(id.as_str()))
            .cloned()
            .collect();
        if !mine.is_empty() {
            super::walk::list_mut(element, "relationships").extend(mine);
        }
    });
    from_stored(Some(&value))
}

/// The relationship of `workspace` an arrow drawn between model elements `source` and
/// `destination` stands for, if there's one: an implied one's, the relationship it was
/// implied by.
pub fn relationship_between(workspace: &Workspace, relationship_id: &str) -> Option<String> {
    let index = index_model(workspace);
    if index.relationship(relationship_id).is_some() {
        return Some(relationship_id.to_owned());
    }
    let full = with_implied_relationships(workspace);
    let full_index = index_model(&full);
    let mut at = full_index.relationship(relationship_id)?;
    // Back along what it was implied by, to one the model has.
    for _ in 0..8 {
        let linked = at.relationship.linked_relationship_id.as_deref()?;
        if index.relationship(linked).is_some() {
            return Some(linked.to_owned());
        }
        at = full_index.relationship(linked)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(json: Value) -> Workspace {
        serde_json::from_value(json).unwrap()
    }

    fn shop() -> Workspace {
        workspace(json!({
            "name": "Shop",
            "model": {
                "people": [{"id": "1", "name": "User", "relationships": [
                    {"id": "10", "sourceId": "1", "destinationId": "4", "description": "Uses"}]}],
                "softwareSystems": [
                    {"id": "2", "name": "Shop", "containers": [
                        {"id": "3", "name": "Web", "technology": "Angular", "components": [
                            {"id": "4", "name": "UI"}]},
                        {"id": "5", "name": "Database"}]},
                    {"id": "6", "name": "Mail"}],
                "deploymentNodes": [{"id": "7", "name": "Cloud", "environment": "Live",
                    "containerInstances": [{"id": "8", "containerId": "3", "instanceId": 1}]}],
            },
        }))
    }

    #[test]
    fn offers_the_views_of_whats_chosen_in_order() {
        let w = shop();
        let keys = |views: Vec<ModelViewChoice>| views.iter().map(view_key).collect::<Vec<_>>();
        assert_eq!(keys(views_for(&w, None)), ["context"]);
        assert_eq!(
            keys(views_for(&w, Some("4"))),
            ["context", "container-2", "component-3"]
        );
        assert_eq!(keys(views_for(&w, Some("6"))), ["context"]);
        assert_eq!(
            keys(all_views(&w)),
            ["context", "container-2", "component-3", "deployment-Live"]
        );
        assert_eq!(
            view_name(&w, &ModelViewChoice::of(ModelViewKind::Component, "3")),
            "Component View: Shop - Web"
        );
        assert_eq!(
            choice_of_key("component-3"),
            Some(ModelViewChoice::of(ModelViewKind::Component, "3"))
        );
        assert_eq!(
            choice_of_key("deployment-Live"),
            Some(ModelViewChoice::deployment("Live"))
        );
        assert!(views_for(&Workspace::default(), None).is_empty());
    }

    #[test]
    fn trees_hold_the_model_and_its_deployment() {
        let w = shop();
        let tree = model_tree(&w);
        let names: Vec<&str> = tree.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["User", "Shop", "Mail"]);
        assert_eq!(tree[1].children[0].children[0].name, "UI");
        let deployment = deployment_tree(&w);
        assert_eq!(deployment[0].id, "environment:Live");
        assert_eq!(deployment[0].children[0].children[0].name, "Web");
        assert_eq!(
            deployment[0].children[0].children[0].technology.as_deref(),
            Some("Angular")
        );
    }

    #[test]
    fn implies_relationships_up_to_systems_and_onto_instances() {
        let w = shop();
        let full = with_implied_relationships(&w);
        let index = index_model(&full);
        let pairs: Vec<(String, String)> = index
            .relationships()
            .iter()
            .map(|r| {
                (
                    r.relationship.source_id.clone(),
                    r.relationship.destination_id.clone(),
                )
            })
            .collect();
        assert_eq!(
            pairs,
            [
                ("1".into(), "4".into()),
                ("1".into(), "3".into()),
                ("1".into(), "2".into())
            ]
        );
        let implied = &index.relationships()[1].relationship;
        assert_eq!(implied.linked_relationship_id.as_deref(), Some("10"));
        assert_eq!(implied.description.as_deref(), Some("Uses"));
        assert_eq!(
            relationship_between(&w, &implied.item.id).as_deref(),
            Some("10")
        );
        // Implying again adds nothing.
        assert_eq!(with_implied_relationships(&full), full);
    }

    #[test]
    fn keeps_places_in_the_workspaces_own_view() {
        let w = shop();
        let choice = ModelViewChoice::of(ModelViewKind::Container, "2");
        let placed = with_view_places(
            &w,
            &choice,
            &[("3".into(), 10.0, 20.0), ("1".into(), 0.0, 0.0)],
        );
        let view = stored_view(&placed, &choice).unwrap();
        assert_eq!(view.view.key, "Containers-Shop");
        assert_eq!(view.elements.as_ref().unwrap()[0].x, Some(10.0));
        // The user's relationship to the web container, implied, isn't the model's own.
        assert_eq!(view.relationships.as_ref().unwrap().len(), 0);
        assert_eq!(
            with_view_places(
                &placed,
                &choice,
                &[("3".into(), 10.0, 20.0), ("1".into(), 0.0, 0.0)]
            ),
            placed
        );
        assert_eq!(new_view_key(&placed, &choice), "Containers-Shop-2");
    }

    #[test]
    fn hides_elements_from_deployment_and_shows_them_again() {
        let w = shop();
        let hidden = with_hidden_in_deployment(&w, "Live", Some("8"), None);
        assert_eq!(hidden_in_deployment(&hidden, "Live").0, ["8"]);
        let index = index_model(&hidden);
        let choice = ModelViewChoice::deployment("Live");
        assert_eq!(
            shown_elements(&index, stored_view(&hidden, &choice), &choice).unwrap(),
            ["7"]
        );
        let shown = with_all_shown_in_deployment(&hidden, "Live");
        assert!(hidden_in_deployment(&shown, "Live").0.is_empty());
    }
}
