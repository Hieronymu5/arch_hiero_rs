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

fn prop<'a>(e: &'a hiero_core::stored::StoredElement, key: &str) -> Option<&'a str> {
    e.props.get(key).and_then(Value::as_str)
}

/// The model's changes for `after`, the view `drawn` as edited on the canvas: what was deleted
/// from it is deleted from the model, or, on a deployment view, a relationship copied onto
/// instances is hidden from it; what was added to it is added to the model, where the view
/// says it goes; names, descriptions, and technologies typed are the model's; an element of a
/// deployment moved onto another node is deployed there; and where each element now is, is
/// kept in the workspace's view.
#[allow(clippy::too_many_lines)]
pub fn apply_view_edit(
    workspace: &Workspace,
    drawn: &DrawnModelView,
    after: &StoredDiagram,
) -> ViewEdit {
    use hiero_structurizr::model::edits::{
        AddableType, ElementFields, NodePlace, RelationshipFields, element_in, first_deployable,
        relationship_in, with_element_fields, with_moved_deployment, with_new_deployment_node,
        with_new_element, with_new_infrastructure_node, with_new_instance, with_new_relationship,
        with_reconnected_relationship, with_relationship_fields, without_items,
    };
    use hiero_structurizr::model::views::{
        relationship_between, with_hidden_in_deployment, with_view_places,
        with_view_relationship_routes,
    };
    let choice = &drawn.choice;
    let deployment = choice.kind == ModelViewKind::Deployment;
    let before = &drawn.diagram.content;
    let index = index_model(workspace);
    let mut ws = workspace.clone();
    let mut notices: Vec<String> = Vec::new();
    let mut added: Option<String> = None;
    let model_of = |element: &str| drawn.model_id(element).map(str::to_owned);
    let after_ids: HashSet<&str> = after
        .content
        .elements
        .iter()
        .map(|e| e.id.0.as_str())
        .collect();
    let before_ids: HashSet<&str> = before.elements.iter().map(|e| e.id.0.as_str()).collect();

    // What was deleted from the view.
    let removed: Vec<String> = before
        .elements
        .iter()
        .filter(|e| !after_ids.contains(e.id.0.as_str()))
        .filter_map(|e| {
            let model = model_of(&e.id.0)?;
            let t = index.element(&model)?.model_type;
            // A boundary round the system or container a view is of isn't the view's to delete.
            (e.kind != "boundary" || t == ModelType::DeploymentNode).then_some(model)
        })
        .collect();
    if !removed.is_empty() {
        let deleted = without_items(&ws, &removed, &[]);
        notices.push(deleted.summary());
        ws = deleted.workspace;
    }
    let after_connections: HashSet<&str> = after
        .content
        .connections
        .iter()
        .map(|c| c.id.0.as_str())
        .collect();
    let mut gone_relationships: Vec<String> = Vec::new();
    for c in before
        .connections
        .iter()
        .filter(|c| !after_connections.contains(c.id.0.as_str()))
    {
        let Some(shown) = c.id.0.strip_prefix("r-") else {
            continue;
        };
        let ends = (model_of(&c.source_id.0), model_of(&c.target_id.0));
        // Gone with an element at either end.
        if ends.0.as_ref().is_some_and(|e| removed.contains(e))
            || ends.1.as_ref().is_some_and(|e| removed.contains(e))
        {
            continue;
        }
        let own = index
            .relationship(shown)
            .filter(|r| r.relationship.linked_relationship_id.is_none());
        match (deployment, own, ends) {
            (false, _, _) | (true, Some(_), _) => {
                if let Some(original) = relationship_between(workspace, shown) {
                    gone_relationships.push(original);
                }
            }
            // A copy of the model's on instances: hidden from the view.
            (true, None, (Some(s), Some(d))) => {
                if let Some(environment) = &choice.environment {
                    ws = with_hidden_in_deployment(&ws, environment, None, Some((&s, &d)));
                    notices.push("Hid the relationship from this deployment view.".into());
                }
            }
            _ => {}
        }
    }
    if !gone_relationships.is_empty() {
        let deleted = without_items(&ws, &[], &gone_relationships);
        notices.push(deleted.summary());
        ws = deleted.workspace;
    }

    // What was typed, and where deployment elements were moved.
    for e in after
        .content
        .elements
        .iter()
        .filter(|e| before_ids.contains(e.id.0.as_str()))
    {
        let Some(old) = before.elements.iter().find(|o| o.id == e.id) else {
            continue;
        };
        let Some(model) = model_of(&e.id.0) else {
            continue;
        };
        let Some(current) = element_in(&ws, &model) else {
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
            match hiero_structurizr::model::edits::element_name_problem(&ws, &model, &e.label) {
                Some(problem) if old.label != e.label => notices.push(problem),
                _ => ws = with_element_fields(&ws, &model, &fields),
            }
        }
        if deployment && old.parent_id != e.parent_id {
            let to = e.parent_id.as_ref().and_then(|p| model_of(&p.0));
            let moved = with_moved_deployment(&ws, &model, to.as_deref());
            if moved == ws {
                notices.push("That can’t be moved there.".into());
            }
            ws = moved;
        }
    }

    // What was added to the view.
    let scope = choice.scope_id.clone();
    let mut new_ids: HashMap<String, String> = HashMap::new();
    for e in after
        .content
        .elements
        .iter()
        .filter(|e| !before_ids.contains(e.id.0.as_str()))
    {
        let parent = e
            .parent_id
            .as_ref()
            .and_then(|p| model_of(&p.0).or_else(|| new_ids.get(&p.0).cloned()));
        let made = match (e.kind.as_str(), deployment) {
            ("person", false) => with_new_element(&ws, AddableType::Person, &e.label, None),
            ("system", false) => with_new_element(&ws, AddableType::SoftwareSystem, &e.label, None),
            ("element", false) => with_new_element(&ws, AddableType::CustomElement, &e.label, None),
            ("container", false) => {
                let system = parent.clone().or_else(|| {
                    (choice.kind == ModelViewKind::Container)
                        .then(|| scope.clone())
                        .flatten()
                });
                with_new_element(&ws, AddableType::Container, &e.label, system.as_deref())
            }
            ("component", false) => {
                let container = parent.clone().or_else(|| {
                    (choice.kind == ModelViewKind::Component)
                        .then(|| scope.clone())
                        .flatten()
                });
                with_new_element(&ws, AddableType::Component, &e.label, container.as_deref())
            }
            ("boundary", true) => {
                let place = match &parent {
                    Some(node) => NodePlace::Node(node.clone()),
                    None => NodePlace::Environment(choice.environment.clone().unwrap_or_default()),
                };
                with_new_deployment_node(&ws, &place)
            }
            ("infrastructure-node", true) => parent
                .as_deref()
                .and_then(|node| with_new_infrastructure_node(&ws, node)),
            // An instance, drawn as a container is, of the model's first container or system;
            // what it's of is changed in its properties.
            ("container", true) => parent.as_deref().and_then(|node| {
                let of = first_deployable(&ws)?;
                with_new_instance(&ws, node, &of)
            }),
            _ => None,
        };
        let Some((next, id)) = made else {
            notices.push(if deployment {
                "Only deployment nodes, and infrastructure nodes and instances inside them, can be added to a deployment view."
                    .into()
            } else {
                format!("{} can’t be added here.", e.label)
            });
            continue;
        };
        ws = next;
        // Named and described as drawn; an instance is named as what it's of.
        let instance = deployment && e.kind == "container";
        if !instance
            && let Some(current) = element_in(&ws, &id)
            && (current.fields.name != e.label || e.description.is_some())
            && hiero_structurizr::model::edits::element_name_problem(&ws, &id, &e.label).is_none()
        {
            ws = with_element_fields(
                &ws,
                &id,
                &ElementFields {
                    name: e.label.clone(),
                    description: e.description.clone(),
                    ..current.fields
                },
            );
        }
        new_ids.insert(e.id.0.clone(), id.clone());
        added = Some(id);
    }

    // Relationships drawn, and those whose text was typed.
    let before_connections: HashMap<&str, &hiero_core::stored::StoredConnection> = before
        .connections
        .iter()
        .map(|c| (c.id.0.as_str(), c))
        .collect();
    for c in &after.content.connections {
        let text = |c: &hiero_core::stored::StoredConnection, key: &str| {
            c.props.get(key).and_then(Value::as_str).map(str::to_owned)
        };
        match before_connections.get(c.id.0.as_str()) {
            None => {
                let end = |id: &str| model_of(id).or_else(|| new_ids.get(id).cloned());
                let (Some(source), Some(target)) = (end(&c.source_id.0), end(&c.target_id.0))
                else {
                    continue;
                };
                let description = text(c, "description").or_else(|| text(c, "label"));
                match with_new_relationship(&ws, &source, &target, description.as_deref()) {
                    Ok((next, _)) => ws = next,
                    Err(problem) => notices.push(problem),
                }
            }
            Some(old) => {
                // Moved onto other elements: the relationship itself is, keeping what it is.
                if (&old.source_id, &old.target_id) != (&c.source_id, &c.target_id)
                    && let Some(shown) = c.id.0.strip_prefix("r-")
                {
                    let end = |id: &str| model_of(id).or_else(|| new_ids.get(id).cloned());
                    if let (Some(source), Some(target)) = (end(&c.source_id.0), end(&c.target_id.0))
                    {
                        match with_reconnected_relationship(&ws, shown, &source, &target) {
                            Ok(next) => ws = next,
                            Err(problem) => notices.push(problem),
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
                let Some(original) = relationship_between(workspace, shown) else {
                    continue;
                };
                if let Some(current) = relationship_in(&ws, &original) {
                    ws = with_relationship_fields(
                        &ws,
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

    // Where each element now is.
    let places: Vec<(String, f64, f64)> = after
        .content
        .elements
        .iter()
        .filter(|e| e.kind != "boundary")
        .filter_map(|e| {
            let model = model_of(&e.id.0).or_else(|| new_ids.get(&e.id.0).cloned())?;
            index_model(&ws).element(&model)?;
            Some((
                model,
                (e.x / JSON_SCALE).round(),
                (e.y / JSON_SCALE).round(),
            ))
        })
        .collect();
    let moved = after.content.elements.iter().any(|e| {
        before
            .elements
            .iter()
            .find(|o| o.id == e.id)
            .is_none_or(|o| o.x != e.x || o.y != e.y)
    });
    if moved || !new_ids.is_empty() {
        ws = with_view_places(&ws, choice, &places);
    }
    // Relationships' lines changed: their routing, corners, and caption position, kept on this view.
    let routes: HashMap<String, RouteEdit> = after
        .content
        .connections
        .iter()
        .filter_map(|c| {
            let old = before.connections.iter().find(|o| o.id == c.id)?;
            let id = c.id.0.strip_prefix("r-")?;
            let line = route_edit(&c.props);
            (line != route_edit(&old.props)).then(|| (id.to_owned(), line))
        })
        .collect();
    if !routes.is_empty() {
        ws = with_view_relationship_routes(&ws, choice, &places, &routes);
    }
    ViewEdit {
        workspace: ws,
        notices,
        added,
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
