//! A C4 model's views as they are now, copied to C4 diagrams of their own.

use std::collections::{HashMap, HashSet};

use hiero_core::file::SubDiagram;
use hiero_core::model::{DiagramId, NAME_MAX};
use hiero_structurizr::Workspace;
use hiero_structurizr::model::views::{
    ModelViewChoice, ModelViewKind, all_views, view_key, view_name,
};
use serde_json::{Value, json};

use super::shorten;
use super::view::{DrawnModelView, model_view};
use crate::DiagramFile;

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
        diagram.meta.name = shorten(&name, NAME_MAX);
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
