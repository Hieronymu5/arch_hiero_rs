//! What editing a drawn view on the canvas does to the model it's drawn from.

use std::collections::{HashMap, HashSet};

use hiero_core::arrow_path::Routing;
use hiero_core::stored::StoredDiagram;
use hiero_structurizr::Workspace;
use hiero_structurizr::index::{ModelType, index_model};
use hiero_structurizr::model::views::{ModelViewKind, RouteEdit};
use hiero_structurizr::workspace::Vertex;
use serde_json::{Map, Value};

use super::view::DrawnModelView;
use crate::structurizr_import::JSON_SCALE;
use hiero_core::stored::{StoredConnection, StoredContent, StoredElement};
use hiero_structurizr::model::edits::{
    AddableType, ElementFields, NodePlace, RelationshipFields, element_in, element_name_problem,
    first_deployable, relationship_in, with_element_fields, with_moved_deployment,
    with_new_deployment_node, with_new_element, with_new_infrastructure_node, with_new_instance,
    with_new_relationship, with_reconnected_relationship, with_relationship_fields, without_items,
};
use hiero_structurizr::model::views::ModelViewChoice;
use hiero_structurizr::model::views::{
    relationship_between, with_hidden_in_deployment, with_view_places,
    with_view_relationship_routes,
};

/// What editing a view drawn from the model did to the model.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewEdit {
    pub workspace: Workspace,
    /// What to say about it, such as what a deletion took away, or why something couldn't be
    /// added.
    pub notices: Vec<String>,
    /// The model element added last, to select.
    pub added: Option<String>,
}

fn prop<'a>(e: &'a StoredElement, key: &str) -> Option<&'a str> {
    e.props.get(key).and_then(Value::as_str)
}

/// The model's changes for `after`, the view `drawn` as edited on the canvas: what was deleted
/// from it is deleted from the model, or, on a deployment view, a relationship copied onto
/// instances is hidden from it; what was added to it is added to the model, where the view
/// says it goes; names, descriptions, and technologies typed are the model's; an element of a
/// deployment moved onto another node is deployed there; and where each element now is, is
/// kept in the workspace's view.
pub fn apply_view_edit(
    workspace: &Workspace,
    drawn: &DrawnModelView,
    after: &StoredDiagram,
) -> ViewEdit {
    let mut change = Change {
        workspace,
        drawn,
        after,
        ws: workspace.clone(),
        notices: Vec::new(),
        added: None,
        new_ids: HashMap::new(),
    };
    let removed = change.delete_elements();
    change.delete_relationships(&removed);
    change.keep_typed();
    change.add_elements();
    change.keep_relationships();
    let places = change.keep_places();
    change.keep_routes(&places);
    ViewEdit {
        workspace: change.ws,
        notices: change.notices,
        added: change.added,
    }
}

/// An edited view, as its changes are made to the model, a step at a time.
struct Change<'a> {
    /// The model as the view was drawn from it.
    workspace: &'a Workspace,
    drawn: &'a DrawnModelView,
    after: &'a StoredDiagram,
    /// The model as changed so far.
    ws: Workspace,
    notices: Vec<String>,
    added: Option<String>,
    /// The model's ids of the elements added to the view, by theirs there.
    new_ids: HashMap<String, String>,
}

impl<'a> Change<'a> {
    const fn before(&self) -> &'a StoredContent {
        &self.drawn.diagram.content
    }

    const fn choice(&self) -> &'a ModelViewChoice {
        &self.drawn.choice
    }

    fn deployment(&self) -> bool {
        self.choice().kind == ModelViewKind::Deployment
    }

    /// The model's id of what's drawn as `element`.
    fn model_of(&self, element: &str) -> Option<String> {
        self.drawn.model_id(element).map(str::to_owned)
    }

    /// Deletes what was deleted from the view, returning its ids in the model.
    fn delete_elements(&mut self) -> Vec<String> {
        let index = index_model(self.workspace);
        let after_ids: HashSet<&str> = self
            .after
            .content
            .elements
            .iter()
            .map(|e| e.id.0.as_str())
            .collect();
        let removed: Vec<String> = self
            .before()
            .elements
            .iter()
            .filter(|e| !after_ids.contains(e.id.0.as_str()))
            .filter_map(|e| {
                let model = self.model_of(&e.id.0)?;
                let t = index.element(&model)?.model_type;
                // A boundary round the system or container a view is of isn't the view's to delete.
                (e.kind != "boundary" || t == ModelType::DeploymentNode).then_some(model)
            })
            .collect();
        if !removed.is_empty() {
            let deleted = without_items(&self.ws, &removed, &[]);
            self.notices.push(deleted.summary());
            self.ws = deleted.workspace;
        }
        removed
    }

    /// Deletes the relationships deleted from the view, or hides those copied onto instances,
    /// but for those gone with an element at either end.
    fn delete_relationships(&mut self, removed: &[String]) {
        let index = index_model(self.workspace);
        let after_connections: HashSet<&str> = self
            .after
            .content
            .connections
            .iter()
            .map(|c| c.id.0.as_str())
            .collect();
        let mut gone_relationships: Vec<String> = Vec::new();
        for c in self
            .before()
            .connections
            .iter()
            .filter(|c| !after_connections.contains(c.id.0.as_str()))
        {
            let Some(shown) = c.id.0.strip_prefix("r-") else {
                continue;
            };
            let ends = (self.model_of(&c.source_id.0), self.model_of(&c.target_id.0));
            // Gone with an element at either end.
            if ends.0.as_ref().is_some_and(|e| removed.contains(e))
                || ends.1.as_ref().is_some_and(|e| removed.contains(e))
            {
                continue;
            }
            let own = index
                .relationship(shown)
                .filter(|r| r.relationship.linked_relationship_id.is_none());
            match (self.deployment(), own, ends) {
                (false, _, _) | (true, Some(_), _) => {
                    if let Some(original) = relationship_between(self.workspace, shown) {
                        gone_relationships.push(original);
                    }
                }
                // A copy of the model's on instances: hidden from the view.
                (true, None, (Some(s), Some(d))) => {
                    if let Some(environment) = &self.choice().environment {
                        self.ws =
                            with_hidden_in_deployment(&self.ws, environment, None, Some((&s, &d)));
                        self.notices
                            .push("Hid the relationship from this deployment view.".into());
                    }
                }
                _ => {}
            }
        }
        if !gone_relationships.is_empty() {
            let deleted = without_items(&self.ws, &[], &gone_relationships);
            self.notices.push(deleted.summary());
            self.ws = deleted.workspace;
        }
    }

    /// Keeps what was typed, and where deployment elements were moved.
    fn keep_typed(&mut self) {
        let before_ids: HashSet<&str> = self
            .before()
            .elements
            .iter()
            .map(|e| e.id.0.as_str())
            .collect();
        for e in self
            .after
            .content
            .elements
            .iter()
            .filter(|e| before_ids.contains(e.id.0.as_str()))
        {
            let Some(old) = self.before().elements.iter().find(|o| o.id == e.id) else {
                continue;
            };
            let Some(model) = self.model_of(&e.id.0) else {
                continue;
            };
            let Some(current) = element_in(&self.ws, &model) else {
                continue;
            };
            let technology_key = if e.kind == "element" {
                "typeName"
            } else {
                "technology"
            };
            let typed = old.label != e.label
                || old.description != e.description
                || prop(old, technology_key) != prop(e, technology_key);
            if typed {
                let fields = ElementFields {
                    name: e.label.clone(),
                    description: e.description.clone(),
                    technology: prop(e, technology_key).map(str::to_owned),
                    group: current.fields.group.clone(),
                };
                match element_name_problem(&self.ws, &model, &e.label) {
                    Some(problem) if old.label != e.label => self.notices.push(problem),
                    _ => self.ws = with_element_fields(&self.ws, &model, &fields),
                }
            }
            if self.deployment() && old.parent_id != e.parent_id {
                let to = e.parent_id.as_ref().and_then(|p| self.model_of(&p.0));
                let moved = with_moved_deployment(&self.ws, &model, to.as_deref());
                if moved == self.ws {
                    self.notices.push("That can’t be moved there.".into());
                }
                self.ws = moved;
            }
        }
    }

    /// The model with `e`, added to the view, in it, where the view says it goes: in `parent`,
    /// or what the view is of; and its id there.
    fn with_added(&self, e: &StoredElement, parent: Option<&str>) -> Option<(Workspace, String)> {
        match (e.kind.as_str(), self.deployment()) {
            ("person", false) => with_new_element(&self.ws, AddableType::Person, &e.label, None),
            ("system", false) => {
                with_new_element(&self.ws, AddableType::SoftwareSystem, &e.label, None)
            }
            ("element", false) => {
                with_new_element(&self.ws, AddableType::CustomElement, &e.label, None)
            }
            ("container", false) => {
                let system = parent.or_else(|| {
                    (self.choice().kind == ModelViewKind::Container)
                        .then_some(self.choice().scope_id.as_deref())
                        .flatten()
                });
                with_new_element(&self.ws, AddableType::Container, &e.label, system)
            }
            ("component", false) => {
                let container = parent.or_else(|| {
                    (self.choice().kind == ModelViewKind::Component)
                        .then_some(self.choice().scope_id.as_deref())
                        .flatten()
                });
                with_new_element(&self.ws, AddableType::Component, &e.label, container)
            }
            ("boundary", true) => {
                let place = match parent {
                    Some(node) => NodePlace::Node(node.to_owned()),
                    None => NodePlace::Environment(
                        self.choice().environment.clone().unwrap_or_default(),
                    ),
                };
                with_new_deployment_node(&self.ws, &place)
            }
            ("infrastructure-node", true) => {
                parent.and_then(|node| with_new_infrastructure_node(&self.ws, node))
            }
            // An instance, drawn as a container is, of the model's first container or system;
            // what it's of is changed in its properties.
            ("container", true) => parent.and_then(|node| {
                let of = first_deployable(&self.ws)?;
                with_new_instance(&self.ws, node, &of)
            }),
            _ => None,
        }
    }

    /// Adds what was added to the view.
    fn add_elements(&mut self) {
        let before_ids: HashSet<&str> = self
            .before()
            .elements
            .iter()
            .map(|e| e.id.0.as_str())
            .collect();
        for e in self
            .after
            .content
            .elements
            .iter()
            .filter(|e| !before_ids.contains(e.id.0.as_str()))
        {
            let parent = e.parent_id.as_ref().and_then(|p| {
                self.model_of(&p.0)
                    .or_else(|| self.new_ids.get(&p.0).cloned())
            });
            let made = self.with_added(e, parent.as_deref());
            let Some((next, id)) = made else {
                self.notices.push(if self.deployment() {
                    "Only deployment nodes, and infrastructure nodes and instances inside them, can be added to a deployment view."
                        .into()
                } else {
                    format!("{} can’t be added here.", e.label)
                });
                continue;
            };
            self.ws = next;
            // Named and described as drawn; an instance is named as what it's of.
            let instance = self.deployment() && e.kind == "container";
            if !instance
                && let Some(current) = element_in(&self.ws, &id)
                && (current.fields.name != e.label || e.description.is_some())
                && element_name_problem(&self.ws, &id, &e.label).is_none()
            {
                self.ws = with_element_fields(
                    &self.ws,
                    &id,
                    &ElementFields {
                        name: e.label.clone(),
                        description: e.description.clone(),
                        ..current.fields
                    },
                );
            }
            self.new_ids.insert(e.id.0.clone(), id.clone());
            self.added = Some(id);
        }
    }

    /// Adds the relationships drawn, and keeps what was typed on others, and their new ends.
    fn keep_relationships(&mut self) {
        let before_connections: HashMap<&str, &StoredConnection> = self
            .before()
            .connections
            .iter()
            .map(|c| (c.id.0.as_str(), c))
            .collect();
        for c in &self.after.content.connections {
            let text = |c: &StoredConnection, key: &str| {
                c.props.get(key).and_then(Value::as_str).map(str::to_owned)
            };
            match before_connections.get(c.id.0.as_str()) {
                None => {
                    let end =
                        |id: &str| self.model_of(id).or_else(|| self.new_ids.get(id).cloned());
                    let (Some(source), Some(target)) = (end(&c.source_id.0), end(&c.target_id.0))
                    else {
                        continue;
                    };
                    let description = text(c, "description").or_else(|| text(c, "label"));
                    match with_new_relationship(&self.ws, &source, &target, description.as_deref())
                    {
                        Ok((next, _)) => self.ws = next,
                        Err(problem) => self.notices.push(problem),
                    }
                }
                Some(old) => {
                    // Moved onto other elements: the relationship itself is, keeping what it is.
                    if (&old.source_id, &old.target_id) != (&c.source_id, &c.target_id)
                        && let Some(shown) = c.id.0.strip_prefix("r-")
                    {
                        let end =
                            |id: &str| self.model_of(id).or_else(|| self.new_ids.get(id).cloned());
                        if let (Some(source), Some(target)) =
                            (end(&c.source_id.0), end(&c.target_id.0))
                        {
                            match with_reconnected_relationship(&self.ws, shown, &source, &target) {
                                Ok(next) => self.ws = next,
                                Err(problem) => self.notices.push(problem),
                            }
                        }
                    }
                    let changed = text(old, "description") != text(c, "description")
                        || text(old, "technology") != text(c, "technology");
                    let Some(shown) = c.id.0.strip_prefix("r-") else {
                        continue;
                    };
                    if !changed {
                        continue;
                    }
                    let Some(original) = relationship_between(self.workspace, shown) else {
                        continue;
                    };
                    if let Some(current) = relationship_in(&self.ws, &original) {
                        self.ws = with_relationship_fields(
                            &self.ws,
                            &original,
                            &RelationshipFields {
                                description: text(c, "description"),
                                technology: text(c, "technology"),
                                ..current.fields
                            },
                        );
                    }
                }
            }
        }
    }

    /// Keeps where each element now is on the view, returning the places.
    fn keep_places(&mut self) -> Vec<(String, f64, f64)> {
        let places: Vec<(String, f64, f64)> = self
            .after
            .content
            .elements
            .iter()
            .filter(|e| e.kind != "boundary")
            .filter_map(|e| {
                let model = self
                    .model_of(&e.id.0)
                    .or_else(|| self.new_ids.get(&e.id.0).cloned())?;
                index_model(&self.ws).element(&model)?;
                Some((
                    model,
                    (e.x / JSON_SCALE).round(),
                    (e.y / JSON_SCALE).round(),
                ))
            })
            .collect();
        let moved = self.after.content.elements.iter().any(|e| {
            self.before()
                .elements
                .iter()
                .find(|o| o.id == e.id)
                .is_none_or(|o| o.x != e.x || o.y != e.y)
        });
        if moved || !self.new_ids.is_empty() {
            self.ws = with_view_places(&self.ws, self.choice(), &places);
        }
        places
    }

    /// Keeps relationships' lines that changed on the view: their routing, corners, and where
    /// their captions sit.
    fn keep_routes(&mut self, places: &[(String, f64, f64)]) {
        let routes: HashMap<String, RouteEdit> = self
            .after
            .content
            .connections
            .iter()
            .filter_map(|c| {
                let old = self.before().connections.iter().find(|o| o.id == c.id)?;
                let id = c.id.0.strip_prefix("r-")?;
                let line = route_edit(&c.props);
                (line != route_edit(&old.props)).then(|| (id.to_owned(), line))
            })
            .collect();
        if !routes.is_empty() {
            self.ws = with_view_relationship_routes(&self.ws, self.choice(), places, &routes);
        }
    }
}

/// An arrow's line, from its props, as a view keeps it: its corners in Structurizr's units, and
/// where its caption sits.
fn route_edit(props: &Map<String, Value>) -> RouteEdit {
    let routing = props
        .get("routing")
        .and_then(Value::as_str)
        .and_then(Routing::from_key)
        .unwrap_or_default();
    let vertices = props
        .get("vertices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| {
            let at = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            Vertex {
                x: (at("x") / JSON_SCALE).round(),
                y: (at("y") / JSON_SCALE).round(),
            }
        })
        .collect();
    let label_position = props
        .get("labelPosition")
        .and_then(Value::as_u64)
        .and_then(|p| u8::try_from(p).ok());
    RouteEdit {
        routing,
        vertices,
        label_position,
    }
}
