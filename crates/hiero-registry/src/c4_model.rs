//! The C4 Model type: a whole Structurizr workspace kept as a diagram's `workspace` field,
//! whose views are drawn from its model as C4 diagrams, by the C4 type's rules. Following the
//! prototype's `model-views.ts` (`modelView`), `model-snapshot.ts`, `workspace-to-model.ts`,
//! and its C4 model exports.

use std::collections::{BTreeMap, HashMap, HashSet};

use hiero_core::arrow_path::Routing;
use hiero_core::export::drawio::{DrawioPage, FIRST_PAGE_ID, Stamp, combine_pages};
use hiero_core::file::{DIAGRAM_FILE_FORMAT, DIAGRAM_FILE_VERSION, SubDiagram, files_to_zip};
use hiero_core::file_check;
use hiero_core::geometry::{GRID, Rect};
use hiero_core::model::{DiagramId, DiagramTypeId, ElementId, LineWeight};
use hiero_core::scene::Scene;
use hiero_core::stored::{ContentError, StoredContent, StoredDiagram};
use hiero_core::structurizr::dsl::{parse_dsl, write_dsl};
use hiero_core::structurizr::index::{ModelType, index_model};
use hiero_core::structurizr::model::display::display_of;
use hiero_core::structurizr::model::views::RouteEdit;
use hiero_core::structurizr::model::views::{
    ModelViewChoice, ModelViewKind, all_views, as_shown, hidden_relationships, shown_elements,
    stored_view, view_key, view_name, with_implied_relationships,
};
use hiero_core::structurizr::model::{
    MAX_WORKSPACE_LENGTH, STARTER_DSL, WORKSPACE_FIELD, from_stored, to_stored,
};
use hiero_core::structurizr::workspace::{ElementView, ModelView, RelationshipView, Vertex, View};
use hiero_core::structurizr::{Workspace, write_workspace_json};
use serde_json::{Map, Value, json};

use crate::structurizr_import::{JSON_SCALE, ViewKind, model_view_diagram};
use crate::{
    DiagramFile, EditError, EditOp, EditOutcome, KindDescription, PropValue, SubDiagramStart,
    TypeOps, diagram_from_file, ops,
};

/// The workspace a C4 model keeps, or an empty one.
pub fn workspace_of(diagram: &StoredDiagram) -> Workspace {
    from_stored(diagram.fields.get(WORKSPACE_FIELD))
}

/// `diagram` keeping `workspace`, or none when it's empty.
pub fn set_workspace(diagram: &mut StoredDiagram, workspace: &Workspace) {
    if *workspace == Workspace::default() {
        diagram.fields.remove(WORKSPACE_FIELD);
    } else {
        diagram
            .fields
            .insert(WORKSPACE_FIELD.into(), to_stored(workspace));
    }
}

/// The workspace a new C4 model starts with: the starter DSL's, without the name and
/// description Structurizr gives a workspace that has none, so the model's own show.
pub fn starter_workspace() -> Workspace {
    let mut workspace = parse_dsl(STARTER_DSL, None, &BTreeMap::new())
        .map(|r| r.workspace)
        .unwrap_or_default();
    workspace.name = None;
    workspace.description = None;
    workspace
}

/// A view drawn from the model, and the views its elements open.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnModelView {
    pub choice: ModelViewChoice,
    /// The view as a C4 diagram, with the id of its key. Each element that opens a view has
    /// that view's key as its `subDiagramId`.
    pub diagram: StoredDiagram,
    /// The views its elements open, by key, with what each is and its name.
    pub opens: Vec<(String, ModelViewChoice, String)>,
    /// The model element each of the diagram's elements stands for, by the element's id.
    pub model_ids: Vec<(String, String)>,
}

impl DrawnModelView {
    /// The model element the diagram's element `element` stands for.
    pub fn model_id(&self, element: &str) -> Option<&str> {
        self.model_ids
            .iter()
            .find(|(e, _)| e == element)
            .map(|(_, m)| m.as_str())
    }

    /// The diagram's element that stands for model element `model_id`.
    pub fn element_of(&self, model_id: &str) -> Option<&str> {
        self.model_ids
            .iter()
            .find(|(_, m)| m == model_id)
            .map(|(e, _)| e.as_str())
    }
}

const fn import_kind(kind: ModelViewKind) -> ViewKind {
    match kind {
        ModelViewKind::Context => ViewKind::Context,
        ModelViewKind::Container => ViewKind::Container,
        ModelViewKind::Component => ViewKind::Component,
        ModelViewKind::Deployment => ViewKind::Deployment,
    }
}

/// `choice` drawn from the model as a C4 diagram: every element at its level, and every
/// relationship between them, implied ones too. Each element is where the workspace's view of
/// the same kind and scope puts it; those it doesn't place are laid out automatically, below
/// the rest, and all of them are when it has no places, or lays itself out. Each system with
/// containers opens its container view, and each container with components its component
/// view. None when it's of something the model doesn't have.
pub fn model_view(
    workspace: &Workspace,
    choice: &ModelViewChoice,
    now: &str,
) -> Option<DrawnModelView> {
    // Relationships between what's inside systems and containers are shown between them too,
    // whether or not the model's DSL had Structurizr imply them.
    let full = with_implied_relationships(workspace);
    let index = index_model(&full);
    let stored = stored_view(workspace, choice);
    let ids = shown_elements(&index, stored, choice)?;
    let shown: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let hidden = hidden_relationships(stored, choice);
    let relationships: Vec<RelationshipView> = index
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .filter(|r| {
            shown.contains(r.source_id.as_str())
                && shown.contains(r.destination_id.as_str())
                && !hidden.contains(&format!("{}->{}", r.source_id, r.destination_id))
        })
        .map(|r| {
            // Its line on this view, and where its caption sits, as the view keeps them.
            let kept = stored
                .and_then(|v| v.relationships.as_ref())
                .and_then(|list| list.iter().find(|k| k.id == r.item.id));
            RelationshipView {
                id: r.item.id.clone(),
                routing: kept.and_then(|k| k.routing),
                vertices: kept
                    .and_then(|k| k.vertices.clone())
                    .filter(|v| !v.is_empty()),
                position: kept.and_then(|k| k.position),
                ..RelationshipView::default()
            }
        })
        .collect();
    let key = view_key(choice);
    let automatic = stored.and_then(|v| v.automatic_layout.clone());
    let view = ModelView {
        view: View {
            key: key.clone(),
            title: Some(view_name(workspace, choice)),
            ..View::default()
        },
        software_system_id: (choice.kind == ModelViewKind::Container)
            .then(|| choice.scope_id.clone())
            .flatten(),
        automatic_layout: automatic.clone(),
        elements: Some(
            ids.iter()
                .map(|id| ElementView {
                    id: id.clone(),
                    ..ElementView::default()
                })
                .collect(),
        ),
        relationships: Some(relationships),
        ..ModelView::default()
    };
    let container_id = (choice.kind == ModelViewKind::Component)
        .then(|| choice.scope_id.clone())
        .flatten();
    let environment = choice.environment.clone();
    let kind = import_kind(choice.kind);
    let convert = |of: ModelView, from_json: bool| {
        model_view_diagram(
            &full,
            kind,
            of,
            container_id.clone(),
            environment.clone(),
            from_json,
            now,
            &key,
        )
        .ok()
    };
    let (mut diagram, mut model_ids) = convert(view.clone(), false)?;
    let placed: HashMap<String, (f64, f64)> = if automatic.is_some() {
        HashMap::new()
    } else {
        stored
            .and_then(|v| v.elements.as_ref())
            .into_iter()
            .flatten()
            .filter(|e| shown.contains(e.id.as_str()))
            .filter_map(|e| Some((e.id.clone(), (e.x?, e.y?))))
            .collect()
    };
    if !placed.is_empty() {
        // A deployment view's nodes are boundaries round what's on them, with no places of
        // their own: kept in it, as its elements are what draws them.
        let mut elements = with_places(&diagram, &model_ids, &placed);
        elements.extend(
            ids.iter()
                .filter(|id| {
                    index.element(id).map(|e| e.model_type) == Some(ModelType::DeploymentNode)
                })
                .map(|id| ElementView {
                    id: id.clone(),
                    ..ElementView::default()
                }),
        );
        if let Some(converted) = convert(
            ModelView {
                elements: Some(elements),
                ..view
            },
            true,
        ) {
            (diagram, model_ids) = converted;
        }
    }
    // What each system or container drawn as an element, not a boundary, opens: directly, or
    // as an instance of one in a deployment view.
    let model_index = index_model(workspace);
    let mut opens: Vec<(String, ModelViewChoice, String)> = Vec::new();
    for element in &mut diagram.content.elements {
        if element.kind == "boundary" {
            continue;
        }
        let Some(model_id) = model_ids
            .iter()
            .find(|(e, _)| *e == element.id.0)
            .map(|(_, m)| m.clone())
        else {
            continue;
        };
        let Some(mut entry) = model_index.element(&model_id) else {
            continue;
        };
        // An instance, in a deployment view, opens the view of what it's an instance of.
        if let Some(of) = entry.instance_of.as_deref()
            && let Some(target) = model_index.element(of)
        {
            entry = target;
        }
        let model_id = entry.id.clone();
        let opened_kind = match entry.model_type {
            ModelType::SoftwareSystem => ModelViewKind::Container,
            ModelType::Container => ModelViewKind::Component,
            _ => continue,
        };
        let holds = model_index.elements().iter().any(|e| {
            e.parent_id.as_deref() == Some(model_id.as_str())
                && matches!(e.model_type, ModelType::Container | ModelType::Component)
        });
        if !holds {
            continue;
        }
        let opened = ModelViewChoice::of(opened_kind, &model_id);
        let opened_key = view_key(&opened);
        element
            .props
            .insert("subDiagramId".into(), json!(opened_key));
        if !opens.iter().any(|(k, ..)| *k == opened_key) {
            let name = view_name(workspace, &opened);
            opens.push((opened_key, opened, name));
        }
    }
    // As the model's display settings draw it.
    let display = display_of(workspace);
    diagram.set_line_weight(display.line_weight);
    if display.compact {
        diagram.fields.insert("compact".into(), Value::Bool(true));
    }
    diagram.meta.name = view_name(workspace, choice);
    Some(DrawnModelView {
        choice: choice.clone(),
        diagram,
        opens,
        model_ids,
    })
}

/// Where each element of `drawn`, laid out automatically, goes, as the workspace's JSON places
/// them: those `placed` puts somewhere stay there, and the rest keep where the automatic layout
/// put them, moved down below the others so they don't cover them.
fn with_places(
    drawn: &StoredDiagram,
    model_ids: &[(String, String)],
    placed: &HashMap<String, (f64, f64)>,
) -> Vec<ElementView> {
    let rects: HashMap<String, Rect> = ops(DiagramTypeId::C4)
        .layout(drawn)
        .unwrap_or_default()
        .into_iter()
        .map(|(id, rect)| (id.0, rect))
        .collect();
    let model_of = |id: &str| {
        model_ids
            .iter()
            .find(|(e, _)| e == id)
            .map(|(_, m)| m.as_str())
    };
    let leaves: Vec<(&str, Rect)> = drawn
        .content
        .elements
        .iter()
        .filter(|e| e.kind != "boundary")
        .filter_map(|e| Some((model_of(&e.id.0)?, *rects.get(&e.id.0)?)))
        .collect();
    let placed_bottom = leaves
        .iter()
        .filter_map(|(m, r)| placed.get(*m).map(|(_, y)| y * JSON_SCALE + r.height))
        .fold(f64::NEG_INFINITY, f64::max);
    let unplaced_top = leaves
        .iter()
        .filter(|(m, _)| !placed.contains_key(*m))
        .map(|(_, r)| r.y)
        .fold(f64::INFINITY, f64::min);
    let down = if unplaced_top.is_finite() && placed_bottom.is_finite() {
        placed_bottom + GRID * 8.0 - unplaced_top
    } else {
        0.0
    };
    leaves
        .iter()
        .map(|(m, r)| {
            let (x, y) = placed.get(*m).copied().unwrap_or((
                (r.x / JSON_SCALE).round(),
                ((r.y + down) / JSON_SCALE).round(),
            ));
            ElementView {
                id: (*m).to_owned(),
                x: Some(x),
                y: Some(y),
            }
        })
        .collect()
}

/// Where each element of a drawn view now is, in Structurizr's units, by its model id: the
/// leaves, as boundaries are drawn round them.
pub fn places_of(drawn: &DrawnModelView, diagram: &StoredDiagram) -> Vec<(String, f64, f64)> {
    diagram
        .content
        .elements
        .iter()
        .filter(|e| e.kind != "boundary")
        .filter_map(|e| {
            let model = drawn.model_id(&e.id.0)?;
            Some((
                model.to_owned(),
                (e.x / JSON_SCALE).round(),
                (e.y / JSON_SCALE).round(),
            ))
        })
        .collect()
}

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
    use hiero_core::structurizr::model::edits::{
        AddableType, ElementFields, NodePlace, RelationshipFields, element_in, first_deployable,
        relationship_in, with_element_fields, with_moved_deployment, with_new_deployment_node,
        with_new_element, with_new_infrastructure_node, with_new_instance, with_new_relationship,
        with_reconnected_relationship, with_relationship_fields, without_items,
    };
    use hiero_core::structurizr::model::views::{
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
            match hiero_core::structurizr::model::edits::element_name_problem(&ws, &model, &e.label)
            {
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
            && hiero_core::structurizr::model::edits::element_name_problem(&ws, &id, &e.label)
                .is_none()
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

/// A snapshot of the C4 model `model_name`, whose workspace is `workspace`: each of its views
/// as a C4 diagram of its own, drawn as the model draws it, with its context view at the top,
/// named for the day, `today`, it was taken. Each container and component view goes under the
/// view whose element opens it, each deployment view under the context view, and an element
/// that opens a view links to that view's diagram. The diagrams are copies, with ids of their
/// own from `new_id`. None when the model has no views yet.
pub fn model_snapshot(
    workspace: &Workspace,
    model_name: &str,
    now: &str,
    today: &str,
    new_id: &mut dyn FnMut() -> String,
) -> Option<DiagramFile> {
    let drawn: Vec<DrawnModelView> = all_views(workspace)
        .iter()
        .filter_map(|choice| model_view(workspace, choice, now))
        .collect();
    let top = drawn
        .iter()
        .position(|d| d.choice.kind == ModelViewKind::Context)?;
    let ids: HashMap<String, String> = drawn
        .iter()
        .map(|d| (view_key(&d.choice), new_id()))
        .collect();
    // Each view under the first one that opens it, else under the context view.
    let mut parents: HashMap<String, String> = HashMap::new();
    for d in &drawn {
        let key = view_key(&d.choice);
        for e in &d.diagram.content.elements {
            if let Some(opened) = e.props.get("subDiagramId").and_then(Value::as_str)
                && opened != key
                && ids.contains_key(opened)
                && !parents.contains_key(opened)
            {
                parents.insert(opened.to_owned(), key.clone());
            }
        }
    }
    let name_of = |choice: &ModelViewChoice| {
        if choice.kind == ModelViewKind::Context {
            format!("System Context View: {model_name}")
        } else {
            view_name(workspace, choice)
        }
    };
    let diagram_of = |d: &DrawnModelView, name: String| {
        let mut diagram = d.diagram.clone();
        diagram.meta.id = DiagramId(ids[&view_key(&d.choice)].clone());
        diagram.meta.name = fit(&name);
        diagram.meta.created_at = now.to_owned();
        diagram.meta.updated_at = now.to_owned();
        for e in &mut diagram.content.elements {
            if let Some(opened) = e.props.get("subDiagramId").and_then(Value::as_str) {
                match ids.get(opened) {
                    Some(id) => {
                        e.props.insert("subDiagramId".into(), json!(id));
                    }
                    None => {
                        e.props.remove("subDiagramId");
                    }
                }
            }
        }
        diagram
    };
    let top_key = view_key(&drawn[top].choice);
    let mut subs: Vec<SubDiagram> = drawn
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != top)
        .map(|(_, d)| {
            let key = view_key(&d.choice);
            let parent = parents.get(&key).unwrap_or(&top_key);
            SubDiagram {
                parent: DiagramId(ids[parent].clone()),
                diagram: diagram_of(d, name_of(&d.choice)),
            }
        })
        .collect();
    // Each after the one it's under.
    let mut ordered: Vec<SubDiagram> = Vec::new();
    let mut queue = vec![DiagramId(ids[&top_key].clone())];
    while let Some(parent) = queue.pop() {
        let (mine, rest): (Vec<_>, Vec<_>) = subs.into_iter().partition(|s| s.parent == parent);
        subs = rest;
        for sub in mine.into_iter().rev() {
            queue.push(sub.diagram.meta.id.clone());
            ordered.push(sub);
        }
    }
    let mut placed: Vec<SubDiagram> = Vec::new();
    let mut seen: HashSet<DiagramId> = HashSet::from([DiagramId(ids[&top_key].clone())]);
    while !ordered.is_empty() {
        let before = ordered.len();
        ordered.retain(|s| {
            if seen.contains(&s.parent) {
                seen.insert(s.diagram.meta.id.clone());
                placed.push(s.clone());
                false
            } else {
                true
            }
        });
        if ordered.len() == before {
            break;
        }
    }
    Some(DiagramFile {
        diagram: diagram_of(
            &drawn[top],
            format!("{} (snapshot {today})", name_of(&drawn[top].choice)),
        ),
        sub_diagrams: placed,
    })
}

/// `text` shortened to the longest name a diagram has, with an ellipsis when it's longer.
fn fit(text: &str) -> String {
    let max = hiero_core::model::NAME_MAX;
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(max - 1).collect();
    cut.push('…');
    cut
}

/// `workspace` as a C4 model, named after the workspace, else `file_name`, with its id the
/// same each time the workspace is imported, so importing it again updates the model.
pub fn workspace_to_model(
    workspace: &Workspace,
    file_name: &str,
    now: &str,
) -> Result<StoredDiagram, String> {
    let stored = to_stored(workspace);
    if stored.to_string().len() > MAX_WORKSPACE_LENGTH {
        return Err("The workspace is too big: it can be at most 5 MB.".into());
    }
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    let named = workspace
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(stem);
    let name = shorten(named, hiero_core::model::NAME_MAX);
    let description = shorten(
        workspace.description.as_deref().unwrap_or("").trim(),
        hiero_core::model::DESCRIPTION_MAX,
    );
    let mut diagram = json!({
        "id": hiero_core::structurizr::ids::model_id(workspace),
        "name": if name.is_empty() { "C4 Model".to_owned() } else { name },
        "type": "c4-model",
        "workspace": stored,
        "elements": [],
        "createdAt": now,
        "updatedAt": now,
    });
    if !description.is_empty() {
        diagram["description"] = json!(description);
    }
    diagram_from_file(&json!({
        "format": DIAGRAM_FILE_FORMAT,
        "version": DIAGRAM_FILE_VERSION,
        "diagram": diagram,
    }))
    .map_err(|e| e.0)
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(max - 1).collect();
    cut.push('…');
    cut
}

/// The workspace `workspace` is written as, named `name`, as its DSL and JSON show it.
pub fn source_workspace(workspace: &Workspace, name: &str, description: Option<&str>) -> Workspace {
    let mut shown = workspace.clone();
    if shown.name.as_deref().is_none_or(|n| n.trim().is_empty()) {
        shown.name = Some(name.to_owned());
    }
    if shown.description.is_none()
        && let Some(d) = description
    {
        shown.description = Some(d.to_owned());
    }
    shown
}

/// The model written as Structurizr DSL, with what writing it left out.
pub fn model_dsl(workspace: &Workspace) -> (String, Vec<String>) {
    let written = write_dsl(&as_shown(workspace));
    (written.dsl, written.warnings)
}

/// The model as a zip Structurizr opens, named `name`: `workspace.dsl`, headed by what wasn't
/// exported as drawn, and `workspace.json`, which holds where each view's elements are. With
/// what wasn't exported as drawn.
pub fn model_structurizr_export(
    workspace: &Workspace,
    name: &str,
    today: &str,
) -> (Vec<u8>, Vec<String>) {
    let mut shown = as_shown(workspace);
    shown.name = Some(name.to_owned());
    let written = write_dsl(&shown);
    let notes = written.warnings;
    let mut header = vec![
        format!("// Exported from ArchHiero on {today}."),
        "// workspace.json beside it holds where each view’s elements are.".to_owned(),
    ];
    if !notes.is_empty() {
        header.push("//".into());
        header.push("// Not exported as drawn:".into());
        header.extend(
            notes
                .iter()
                .map(|n| format!("// - {}", n.replace('\n', " "))),
        );
    }
    header.push(String::new());
    let dsl = format!("{}\n{}", header.join("\n"), written.dsl);
    let json = write_workspace_json(&shown);
    (
        files_to_zip(&[
            ("workspace.dsl", dsl.as_bytes()),
            ("workspace.json", json.as_bytes()),
        ]),
        notes,
    )
}

/// Every view of the model as pages of one draw.io file, in the order of its tree, starting
/// with its context, each system or container that opens a view linking to that view's page.
pub fn model_drawio(workspace: &Workspace, now: &str) -> Result<String, ContentError> {
    let drawn: Vec<DrawnModelView> = all_views(workspace)
        .iter()
        .filter_map(|c| model_view(workspace, c, now))
        .collect();
    if drawn.is_empty() {
        return Err(ContentError("The model has no views to export yet.".into()));
    }
    let page_of: HashMap<String, String> = drawn
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let key = view_key(&d.choice);
            let page = if i == 0 {
                FIRST_PAGE_ID.to_owned()
            } else {
                format!("view-{key}")
            };
            (key, page)
        })
        .collect();
    let mut pages = Vec::new();
    for d in &drawn {
        let file = ops(DiagramTypeId::C4).to_drawio(&d.diagram, None)?;
        let links: Vec<(ElementId, String)> = d
            .diagram
            .content
            .elements
            .iter()
            .filter_map(|e| {
                let opened = e.props.get("subDiagramId")?.as_str()?;
                Some((e.id.clone(), page_of.get(opened)?.clone()))
            })
            .collect();
        pages.push(DrawioPage {
            id: page_of[&view_key(&d.choice)].clone(),
            file,
            links,
        });
    }
    Ok(combine_pages(&pages))
}

/// The C4 Model type, without its UI.
pub struct C4ModelOps;

pub static C4_MODEL: C4ModelOps = C4ModelOps;

/// The view a C4 model draws first: its context, or nothing for an empty one.
fn first_view(diagram: &StoredDiagram) -> Option<DrawnModelView> {
    let workspace = workspace_of(diagram);
    let choice = all_views(&workspace).into_iter().next()?;
    model_view(&workspace, &choice, &diagram.meta.updated_at)
}

const PROPS_DOC: &str = "A C4 model keeps a whole Structurizr workspace: its model of people, software systems, containers, components, custom elements, and deployment environments, with the relationships between them, and its views, drawn from the model. It has no elements of its own: change it with edit_c4_model, or replace it with replace_c4_model_source, and read it with get_c4_model_source or get_c4_model_view.";

impl TypeOps for C4ModelOps {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId::C4Model
    }

    fn color_fields(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    fn default_colors(&self) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn normalize_colors(&self, _: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn new_content(&self) -> StoredContent {
        StoredContent::default()
    }

    fn validate(&self, content: &StoredContent) -> Result<(), ContentError> {
        if content.elements.is_empty() && content.connections.is_empty() {
            Ok(())
        } else {
            Err(ContentError(
                "A C4 model’s elements are in its model, so it has none of its own.".into(),
            ))
        }
    }

    fn rename_kinds(&self, _: &mut StoredContent) {}

    fn check_file_diagram(&self, diagram: &Map<String, Value>) -> Result<(), String> {
        file_check::check_workspace_diagram(diagram)
    }

    fn arranged(
        &self,
        content: &StoredContent,
        _: &BTreeMap<String, String>,
    ) -> Result<StoredContent, ContentError> {
        Ok(content.clone())
    }

    fn layout(&self, _: &StoredDiagram) -> Result<Vec<(ElementId, Rect)>, ContentError> {
        Ok(Vec::new())
    }

    fn scene(&self, diagram: &StoredDiagram) -> Result<Scene, ContentError> {
        match first_view(diagram) {
            Some(d) => ops(DiagramTypeId::C4).scene(&d.diagram),
            // An empty model draws as an empty C4 diagram.
            None => ops(DiagramTypeId::C4).scene(&crate::new_diagram(
                DiagramTypeId::C4,
                &diagram.meta.name,
                None,
            )),
        }
    }

    fn palette(&self) -> Vec<KindDescription> {
        Vec::new()
    }

    fn props_doc(&self) -> &'static str {
        PROPS_DOC
    }

    fn prop_values(&self) -> BTreeMap<&'static str, Vec<PropValue>> {
        BTreeMap::new()
    }

    fn apply(&self, _: &StoredDiagram, _: &[EditOp]) -> Result<EditOutcome, EditError> {
        Err(EditError {
            index: 0,
            message: "A C4 model has no elements of its own: change its model with edit_c4_model."
                .into(),
        })
    }

    fn sub_diagram_start(&self, _: &hiero_core::stored::StoredElement) -> Option<SubDiagramStart> {
        None
    }

    fn to_drawio(
        &self,
        diagram: &StoredDiagram,
        _: Option<&Stamp>,
    ) -> Result<String, ContentError> {
        model_drawio(&workspace_of(diagram), &diagram.meta.updated_at)
    }

    fn check_fields(&self, diagram: &StoredDiagram) -> Result<(), String> {
        if let Some(key) = diagram.fields.keys().find(|k| *k != WORKSPACE_FIELD) {
            return Err(format!("“{key}” isn’t a field a C4 Model diagram has."));
        }
        let Some(workspace) = diagram.fields.get(WORKSPACE_FIELD) else {
            return Ok(());
        };
        let text = workspace.to_string();
        if text.len() > MAX_WORKSPACE_LENGTH {
            return Err("“workspace” is too big: it can be at most 5 MB.".into());
        }
        hiero_core::structurizr::read_workspace_json(&text)
            .map(|_| ())
            .map_err(|e| format!("“workspace” isn’t a Structurizr workspace: {}", e.0))
    }

    fn to_svg(
        &self,
        diagram: &StoredDiagram,
        stamp: Option<&Stamp>,
    ) -> Result<String, ContentError> {
        match first_view(diagram) {
            Some(d) => ops(DiagramTypeId::C4).to_svg(&d.diagram, stamp),
            None => Err(ContentError("The model has no views to export yet.".into())),
        }
    }

    fn new_fields(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([(WORKSPACE_FIELD.to_owned(), to_stored(&starter_workspace()))])
    }
}

/// The line weight a C4 model's views are drawn with.
pub fn line_weight_of(workspace: &Workspace) -> LineWeight {
    display_of(workspace).line_weight
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiero_core::structurizr::model::edits::relationship_in;
    use hiero_core::structurizr::workspace::Routing as StructurizrRouting;

    const NOW: &str = "2026-12-01T09:00:00.000Z";

    #[test]
    fn draws_the_starter_models_views() {
        let w = starter_workspace();
        let keys: Vec<String> = all_views(&w).iter().map(view_key).collect();
        assert_eq!(keys.len(), 3);
        let context = model_view(&w, &ModelViewChoice::context(), NOW).unwrap();
        let labels: Vec<&str> = context
            .diagram
            .content
            .elements
            .iter()
            .map(|e| e.label.as_str())
            .collect();
        assert_eq!(labels, ["User", "Software System"]);
        // The user's relationship to a component is shown, implied, to its system.
        assert_eq!(context.diagram.content.connections.len(), 1);
        assert_eq!(context.opens.len(), 1);
        let system = context
            .diagram
            .content
            .elements
            .iter()
            .find(|e| e.label == "Software System")
            .unwrap();
        assert_eq!(system.props["subDiagramId"], json!(context.opens[0].0));
        let containers = model_view(&w, &context.opens[0].1, NOW).unwrap();
        assert!(
            containers
                .diagram
                .content
                .elements
                .iter()
                .any(|e| e.kind == "boundary")
        );
    }

    #[test]
    fn keeps_where_elements_were_put_and_places_the_rest_below() {
        let w = starter_workspace();
        let choice = ModelViewChoice::context();
        let drawn = model_view(&w, &choice, NOW).unwrap();
        let mut moved = drawn.diagram.clone();
        moved.content.elements[0].x += 400.0;
        let places = places_of(&drawn, &moved);
        let placed = hiero_core::structurizr::model::views::with_view_places(&w, &choice, &places);
        let again = model_view(&placed, &choice, NOW).unwrap();
        let x = |d: &StoredDiagram| {
            d.content
                .elements
                .iter()
                .find(|e| e.label == "User")
                .unwrap()
                .x
        };
        assert!(
            (x(&again.diagram) - x(&moved)).abs() < 2.0,
            "{} vs {}",
            x(&again.diagram),
            x(&moved)
        );
    }

    #[test]
    fn keeps_a_relationships_line_on_its_view() {
        let w = starter_workspace();
        let choice = ModelViewChoice::context();
        let drawn = model_view(&w, &choice, NOW).unwrap();
        // The user's relationship to the system, curved through a corner.
        let mut after = drawn.diagram.clone();
        let props = &mut after.content.connections[0].props;
        props.insert("routing".into(), json!("curved"));
        props.insert("vertices".into(), json!([{"x": 320, "y": 180}]));
        let curved = apply_view_edit(&w, &drawn, &after).workspace;
        let stored = stored_view(&curved, &choice).unwrap();
        assert!(stored.automatic_layout.is_none());
        let line = &stored.relationships.as_ref().unwrap()[0];
        assert_eq!(line.routing, Some(StructurizrRouting::Curved));
        assert_eq!(
            line.vertices,
            Some(vec![Vertex {
                x: (320.0 / JSON_SCALE).round(),
                y: (180.0 / JSON_SCALE).round()
            }])
        );
        // Drawn again, where it was.
        let again = model_view(&curved, &choice, NOW).unwrap();
        let props = &again.diagram.content.connections[0].props;
        assert_eq!(props["routing"], json!("curved"));
        assert_eq!(props["vertices"], json!([{"x": 320.0, "y": 180.0}]));
        // And straight again, with no corners.
        let mut straight = again.diagram.clone();
        let props = &mut straight.content.connections[0].props;
        props.remove("routing");
        props.remove("vertices");
        let back = apply_view_edit(&curved, &again, &straight).workspace;
        let stored = stored_view(&back, &choice).unwrap();
        let line = &stored.relationships.as_ref().unwrap()[0];
        assert_eq!((line.routing, line.vertices.as_ref()), (None, None));
        let redrawn = model_view(&back, &choice, NOW).unwrap();
        assert!(
            !redrawn.diagram.content.connections[0]
                .props
                .contains_key("routing")
        );
    }

    #[test]
    fn keeps_where_a_relationships_caption_was_moved_on_its_view() {
        let dsl = r#"workspace {
            model {
                a = softwareSystem "A"
                b = softwareSystem "B"
                a -> b "Calls"
            }
            views {
                systemLandscape "Land" {
                    include *
                    autoLayout
                }
                styles {
                    relationship "Relationship" {
                        position 30
                    }
                }
            }
        }"#;
        let w = parse_dsl(dsl, None, &BTreeMap::new()).unwrap().workspace;
        let choice = ModelViewChoice::context();
        let drawn = model_view(&w, &choice, NOW).unwrap();
        let caption =
            |d: &StoredDiagram| d.content.connections[0].props.get("labelPosition").cloned();
        // Its style's position, drawn there.
        assert_eq!(caption(&drawn.diagram), Some(json!(30)));
        // Moved to 75 on the view, which keeps laying itself out, as no corners were added.
        let mut after = drawn.diagram.clone();
        after.content.connections[0]
            .props
            .insert("labelPosition".into(), json!(75));
        let moved = apply_view_edit(&w, &drawn, &after).workspace;
        let stored = stored_view(&moved, &choice).unwrap();
        assert_eq!(
            stored.relationships.as_ref().unwrap()[0].position,
            Some(75.0)
        );
        assert!(stored.automatic_layout.is_some());
        let again = model_view(&moved, &choice, NOW).unwrap();
        assert_eq!(caption(&again.diagram), Some(json!(75)));
        // Put back on the middle, which its style doesn't, so the view says so.
        let mut middle = again.diagram.clone();
        middle.content.connections[0].props.remove("labelPosition");
        let back = apply_view_edit(&moved, &again, &middle).workspace;
        let stored = stored_view(&back, &choice).unwrap();
        assert_eq!(
            stored.relationships.as_ref().unwrap()[0].position,
            Some(50.0)
        );
        assert_eq!(
            caption(&model_view(&back, &choice, NOW).unwrap().diagram),
            None
        );
    }

    #[test]
    fn moves_a_relationship_dragged_onto_another_element_on_its_view() {
        let dsl = r#"workspace {
            model {
                a = softwareSystem "A"
                b = softwareSystem "B"
                c = softwareSystem "C"
                a -> b "Calls" "HTTPS"
            }
            views {
                systemLandscape "Land" {
                    include *
                    autoLayout
                }
            }
        }"#;
        let w = parse_dsl(dsl, None, &BTreeMap::new()).unwrap().workspace;
        let choice = ModelViewChoice::context();
        let drawn = model_view(&w, &choice, NOW).unwrap();
        let id_of = |name: &str| {
            drawn
                .diagram
                .content
                .elements
                .iter()
                .find(|e| e.label == name)
                .unwrap()
                .id
                .clone()
        };
        let shown = drawn.diagram.content.connections[0].id.0.clone();
        let mut after = drawn.diagram.clone();
        after.content.connections[0].target_id = id_of("C");
        let edit = apply_view_edit(&w, &drawn, &after);
        assert!(edit.notices.is_empty(), "{:?}", edit.notices);
        let r = relationship_in(&edit.workspace, shown.trim_start_matches("r-")).unwrap();
        assert_eq!(r.destination_name, "C");
        assert_eq!(r.fields.description.as_deref(), Some("Calls"));
        assert_eq!(r.fields.technology.as_deref(), Some("HTTPS"));
        // Onto its own start, which can't be: the model is left as it was.
        let mut onto_itself = drawn.diagram.clone();
        onto_itself.content.connections[0].target_id = id_of("A");
        let edit = apply_view_edit(&w, &drawn, &onto_itself);
        assert_eq!(
            edit.notices,
            ["An element can’t have a relationship with itself."]
        );
        assert_eq!(edit.workspace, w);
    }

    #[test]
    fn turns_a_views_edits_into_the_models() {
        let w = starter_workspace();
        let choice = ModelViewChoice::context();
        let drawn = model_view(&w, &choice, NOW).unwrap();
        // A person added, the system renamed, and the user deleted.
        let mut after = drawn.diagram.clone();
        let system = after
            .content
            .elements
            .iter()
            .position(|e| e.label == "Software System")
            .unwrap();
        after.content.elements[system].label = "Shop".into();
        after.content.elements.retain(|e| e.label != "User");
        after.content.connections.clear();
        let mut added = after.content.elements[0].clone();
        added.id = ElementId("new".into());
        added.kind = "person".into();
        added.label = "Clerk".into();
        added.props = Map::new();
        after.content.elements.push(added);
        let edit = apply_view_edit(&w, &drawn, &after);
        let index = index_model(&edit.workspace);
        let names: Vec<&str> = index
            .elements()
            .iter()
            .filter(|e| e.parent_id.is_none())
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(names, ["Clerk", "Shop"]);
        assert_eq!(edit.notices, ["Deleted User, with 1 relationship."]);
        assert!(edit.added.is_some());
    }

    #[test]
    fn adds_an_instance_dropped_in_a_deployment_node() {
        use hiero_core::structurizr::model::edits::with_new_environment;
        let (w, _) = with_new_environment(&starter_workspace(), "Live");
        let choice = ModelViewChoice::deployment("Live");
        let drawn = model_view(&w, &choice, NOW).unwrap();
        let node = drawn
            .diagram
            .content
            .elements
            .iter()
            .find(|e| e.kind == "boundary")
            .unwrap()
            .clone();
        let mut after = drawn.diagram.clone();
        let mut instance = node.clone();
        instance.id = ElementId("new".into());
        instance.kind = "container".into();
        instance.label = "Container".into();
        instance.parent_id = Some(node.id.clone());
        instance.props = Map::new();
        after.content.elements.push(instance);
        let edit = apply_view_edit(&w, &drawn, &after);
        assert!(edit.notices.is_empty(), "{:?}", edit.notices);
        let added = edit.added.unwrap();
        let index = index_model(&edit.workspace);
        let entry = index.element(&added).unwrap();
        assert_eq!(entry.model_type, ModelType::ContainerInstance);
        // Of the model's first container, named as it is.
        let of = index
            .element(entry.instance_of.as_deref().unwrap())
            .unwrap();
        assert_eq!(of.name, "Web Application");
    }

    #[test]
    fn snapshots_every_view_as_linked_diagrams() {
        let w = starter_workspace();
        let mut n = 0;
        let snapshot = model_snapshot(&w, "Shop", NOW, "2026-12-01", &mut || {
            n += 1;
            format!("snap-{n}")
        })
        .unwrap();
        assert_eq!(
            snapshot.diagram.meta.name,
            "System Context View: Shop (snapshot 2026-12-01)"
        );
        assert_eq!(snapshot.sub_diagrams.len(), 2);
        let system = snapshot
            .diagram
            .content
            .elements
            .iter()
            .find(|e| e.label == "Software System")
            .unwrap();
        assert_eq!(
            system.props["subDiagramId"],
            json!(snapshot.sub_diagrams[0].diagram.meta.id.0)
        );
        assert_eq!(
            snapshot.sub_diagrams[1].parent,
            snapshot.sub_diagrams[0].diagram.meta.id
        );
    }

    #[test]
    fn the_bakery_sample_is_a_model_with_views() {
        let bakery = hiero_store::seed_diagrams()
            .into_iter()
            .find(|d| d.meta.name == "Bakery & Coffee Shop")
            .unwrap();
        assert_eq!(bakery.meta.diagram_type, DiagramTypeId::C4Model);
        let w = workspace_of(&bakery);
        let views = all_views(&w);
        assert!(views.len() > 2, "{views:?}");
        assert!(views.iter().any(|v| v.kind == ModelViewKind::Deployment));
        for view in &views {
            assert!(model_view(&w, view, NOW).is_some(), "{view:?}");
        }
    }

    #[test]
    fn samples_of_types_with_perspectives_have_some() {
        use hiero_core::model::DiagramTypeId as T;
        let names = |elements: &[hiero_core::stored::StoredElement]| {
            let mut names: Vec<String> = elements
                .iter()
                .filter_map(|e| e.props.get("perspectives")?.as_array().cloned())
                .flatten()
                .filter_map(|p| p.get("name")?.as_str().map(str::to_owned))
                .collect();
            names.sort();
            names.dedup();
            names
        };
        // As the prototype's: these leave perspectives out, though their types have them.
        let without = [
            "Arch Hiero - MCP Capabilities",
            "AWS - Well-Architected Framework",
            "AWS - Operational Excellence",
            "AWS - Security",
            "AWS - Reliability",
            "AWS - Performance Efficiency",
            "AWS - Cost Optimization",
            "AWS - Sustainability",
        ];
        for sample in hiero_store::seed_diagrams() {
            let name = &sample.meta.name;
            if without.contains(&name.as_str()) {
                assert!(names(&sample.content.elements).is_empty(), "{name}");
                continue;
            }
            if name == "Website Example - Active - Active" {
                assert_eq!(
                    names(&sample.content.elements),
                    [
                        "Authentication",
                        "Authorization",
                        "Availability Requirement",
                        "Compliance",
                        "DR Pattern",
                        "Deployment Model",
                        "Encryption",
                        "Lifecycle Status",
                        "RPO",
                        "RTO"
                    ]
                );
            }
            match sample.meta.diagram_type {
                T::C4Model => {
                    let w = workspace_of(&sample);
                    for view in all_views(&w) {
                        let drawn = model_view(&w, &view, NOW).unwrap();
                        assert!(
                            !names(&drawn.diagram.content.elements).is_empty(),
                            "{name}: {view:?}"
                        );
                    }
                }
                T::C4 | T::Conceptual | T::HighLevelConceptual | T::Physical => {
                    assert!(names(&sample.content.elements).len() >= 2, "{name}");
                }
                _ => assert!(names(&sample.content.elements).is_empty(), "{name}"),
            }
        }
    }

    #[test]
    fn the_bakery_samples_views_have_its_perspectives() {
        let bakery = hiero_store::seed_diagrams()
            .into_iter()
            .find(|d| d.meta.name == "Bakery & Coffee Shop")
            .unwrap();
        let w = workspace_of(&bakery);
        let views = all_views(&w);
        // The context, containers, and components, and each deployment, whose instances have
        // what they're instances of.
        let shown: Vec<_> = views
            .iter()
            .filter(|v| v.kind != ModelViewKind::Deployment)
            .take(3)
            .chain(views.iter().filter(|v| v.kind == ModelViewKind::Deployment))
            .collect();
        assert!(shown.len() >= 5);
        for view in shown {
            let drawn = model_view(&w, view, NOW).unwrap();
            let mut names: Vec<String> = drawn
                .diagram
                .content
                .elements
                .iter()
                .filter_map(|e| e.props.get("perspectives")?.as_array().cloned())
                .flatten()
                .filter_map(|p| p.get("name")?.as_str().map(str::to_owned))
                .collect();
            names.sort();
            names.dedup();
            // Every view has the base perspectives; all but the context have the deployment
            // model too.
            let mut expected = vec![
                "Authentication",
                "Authorization",
                "Availability Requirement",
                "Compliance",
                "DR Pattern",
                "Encryption",
                "Lifecycle Status",
                "RPO",
                "RTO",
            ];
            if view.kind != ModelViewKind::Context {
                expected.push("Deployment Model");
                expected.sort_unstable();
            }
            assert_eq!(names, expected, "{view:?}");
        }
    }

    #[test]
    fn the_bakery_samples_deployments_put_the_browser_left_and_the_traffic_manager_between() {
        let bakery = hiero_store::seed_diagrams()
            .into_iter()
            .find(|d| d.meta.name == "Bakery & Coffee Shop")
            .unwrap();
        let w = workspace_of(&bakery);
        for view in all_views(&w)
            .iter()
            .filter(|v| v.kind == ModelViewKind::Deployment)
        {
            let drawn = model_view(&w, view, NOW).unwrap();
            let elements = &drawn.diagram.content.elements;
            let all =
                |label: &str| -> Vec<_> { elements.iter().filter(|e| e.label == label).collect() };
            // Development runs on a laptop, with an emulator rather than a phone.
            if view.environment.as_deref() == Some("Development") {
                continue;
            }
            assert!(
                all("Web Browser")[0].x < all("Customer Phone")[0].x,
                "{view:?}"
            );
            if view.environment.as_deref() == Some("Production") {
                let gtm = all("Global Traffic Manager")[0];
                let proxies = all("Reverse Proxy / LB");
                assert_eq!(proxies.len(), 2);
                assert!(proxies[0].x < gtm.x && gtm.x < proxies[1].x);
                assert!(proxies.iter().all(|p| p.y == gtm.y));
                // Each data center's web front end is level with its load balancer.
                let webs = all("Static Web Front End");
                assert_eq!(webs.len(), 2);
                assert!(webs.iter().zip(&proxies).all(|(w, p)| w.y == p.y));
            }
        }
    }

    #[test]
    fn the_bakery_sample_stages_in_one_data_center() {
        let bakery = hiero_store::seed_diagrams()
            .into_iter()
            .find(|d| d.meta.name == "Bakery & Coffee Shop")
            .unwrap();
        let w = workspace_of(&bakery);
        let views = all_views(&w);
        let deployments: Vec<_> = views
            .iter()
            .filter(|v| v.kind == ModelViewKind::Deployment)
            .collect();
        assert_eq!(deployments.len(), 3, "{views:?}");
        let staging = deployments
            .iter()
            .find(|v| v.environment.as_deref() == Some("Staging"))
            .unwrap();
        let drawn = model_view(&w, staging, NOW).unwrap();
        let elements = &drawn.diagram.content.elements;
        let count = |label: &str| elements.iter().filter(|e| e.label == label).count();
        for zone in [
            "Data Center",
            "Perimeter Zone",
            "Business Zone",
            "Restricted Zone",
        ] {
            assert_eq!(count(zone), 1, "{zone}");
        }
        for label in [
            "User Devices",
            "Customer Phone",
            "Web Browser",
            "Reverse Proxy / LB",
            "Web Server",
            "Application Server",
            "Database Cluster",
            "Payment Cloud",
            "Accounting Cloud",
        ] {
            assert!(count(label) > 0, "{label}");
        }
        assert_eq!(drawn.diagram.content.connections.len(), 8);
        let top: Vec<&str> = elements
            .iter()
            .filter(|e| e.parent_id.is_none())
            .map(|e| e.label.as_str())
            .collect();
        assert_eq!(
            top,
            [
                "User Devices",
                "Data Center",
                "Payment Cloud",
                "Accounting Cloud"
            ]
        );
    }

    #[test]
    fn the_bakery_sample_develops_on_a_laptop_against_sandboxes() {
        let bakery = hiero_store::seed_diagrams()
            .into_iter()
            .find(|d| d.meta.name == "Bakery & Coffee Shop")
            .unwrap();
        let w = workspace_of(&bakery);
        let views = all_views(&w);
        let development = views
            .iter()
            .find(|v| v.environment.as_deref() == Some("Development"))
            .unwrap();
        let drawn = model_view(&w, development, NOW).unwrap();
        assert_eq!(drawn.diagram.meta.name, "Deployment View: Development");
        let elements = &drawn.diagram.content.elements;
        for label in [
            "Developer Laptop",
            "Web Browser",
            "Angular Dev Server",
            "Mobile Emulator",
            "Docker Compose",
            "API Container",
            "Database Container",
            "Payment Sandbox",
            "Accounting Sandbox",
        ] {
            assert!(elements.iter().any(|e| e.label == label), "{label}");
        }
        assert_eq!(drawn.diagram.content.connections.len(), 6);
        // Nothing overlaps at the top, nor in the laptop.
        let apart = |group: &[&hiero_core::stored::StoredElement]| {
            for (i, a) in group.iter().enumerate() {
                for b in &group[i + 1..] {
                    let (aw, ah) = (a.width.unwrap_or(0.0), a.height.unwrap_or(0.0));
                    let (bw, bh) = (b.width.unwrap_or(0.0), b.height.unwrap_or(0.0));
                    assert!(
                        a.x + aw <= b.x || b.x + bw <= a.x || a.y + ah <= b.y || b.y + bh <= a.y,
                        "{} and {} overlap",
                        a.label,
                        b.label
                    );
                }
            }
        };
        let top: Vec<_> = elements.iter().filter(|e| e.parent_id.is_none()).collect();
        assert_eq!(
            top.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
            ["Developer Laptop", "Payment Sandbox", "Accounting Sandbox"]
        );
        apart(&top);
        let laptop = &top[0].id;
        let inside: Vec<_> = elements
            .iter()
            .filter(|e| e.parent_id.as_ref() == Some(laptop))
            .collect();
        apart(&inside);
    }

    #[test]
    fn an_instance_opens_the_view_of_what_its_an_instance_of() {
        let bakery = hiero_store::seed_diagrams()
            .into_iter()
            .find(|d| d.meta.name == "Bakery & Coffee Shop")
            .unwrap();
        let w = workspace_of(&bakery);
        let deployment = all_views(&w)
            .into_iter()
            .find(|v| v.kind == ModelViewKind::Deployment)
            .unwrap();
        let drawn = model_view(&w, &deployment, NOW).unwrap();
        // The Middle Tier API's instances open its component view, as the container does.
        let index = index_model(&w);
        let api = drawn
            .diagram
            .content
            .elements
            .iter()
            .find(|e| {
                drawn
                    .model_id(&e.id.0)
                    .and_then(|id| index.element(id))
                    .and_then(|e| e.instance_of.as_deref())
                    .and_then(|of| index.element(of))
                    .is_some_and(|of| of.name == "Middle Tier API")
            })
            .unwrap();
        let opened = api.props["subDiagramId"].as_str().unwrap();
        let (_, choice, _) = drawn.opens.iter().find(|(k, ..)| k == opened).unwrap();
        assert_eq!(choice.kind, ModelViewKind::Component);
    }

    #[test]
    fn imports_a_workspace_as_a_model_and_exports_it() {
        let w = starter_workspace();
        let model = workspace_to_model(&w, "shop.dsl", NOW).unwrap();
        assert_eq!(model.meta.name, "shop");
        assert_eq!(workspace_of(&model).model, w.model);
        let (zip, report) = model_structurizr_export(&w, "Shop", "2026-12-01");
        assert!(report.is_empty());
        let entries = hiero_core::file::zip_entries(&zip).unwrap();
        assert_eq!(entries.len(), 2);
        let drawio = model_drawio(&w, NOW).unwrap();
        assert_eq!(drawio.matches("<diagram ").count(), 3);
        assert!(C4_MODEL.check_fields(&model).is_ok());
    }
}
