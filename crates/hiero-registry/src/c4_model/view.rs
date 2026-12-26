//! A C4 model's views, each drawn from the model as a C4 diagram.

use std::collections::{HashMap, HashSet};

use hiero_core::geometry::{GRID, Rect};
use hiero_core::model::DiagramTypeId;
use hiero_core::stored::StoredDiagram;
use hiero_structurizr::Workspace;
use hiero_structurizr::index::{ModelType, index_model};
use hiero_structurizr::model::display::display_of;
use hiero_structurizr::model::views::{
    ModelViewChoice, ModelViewKind, hidden_relationships, shown_elements, stored_view, view_key,
    view_name, with_implied_relationships,
};
use hiero_structurizr::workspace::{ElementView, ModelView, RelationshipView, View};
use serde_json::{Value, json};

use crate::ops;
use crate::structurizr_import::{JSON_SCALE, ViewKind, model_view_diagram};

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
