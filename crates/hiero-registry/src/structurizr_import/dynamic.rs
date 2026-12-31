//! Generated landscape views and dynamic views as C4 or sequence diagrams.

use super::{
    Context, Converted, Map, ModelType, ModelView, RelationshipView, Value, View, ViewIn, ViewKind,
    diagram_of, is_async, json, limits, ordered_steps, participant, static_view_to_diagram,
};

/// A system landscape view of the whole model, for a workspace without one: every person,
/// system, and custom element, and the relationships between them.
pub(super) fn generated_landscape(context: &mut Context<'_, '_>) -> Converted {
    let ids: Vec<String> = context
        .index
        .elements()
        .iter()
        .filter(|e| {
            matches!(
                e.model_type,
                ModelType::Person | ModelType::SoftwareSystem | ModelType::CustomElement
            )
        })
        .map(|e| e.id.clone())
        .collect();
    let relationships: Vec<String> = context
        .index
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .filter(|r| ids.contains(&r.source_id) && ids.contains(&r.destination_id))
        .map(|r| r.item.id.clone())
        .collect();
    let name = context
        .workspace
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("Workspace")
        .to_owned();
    let view = ViewIn {
        model: ModelView {
            view: View {
                key: "Landscape".into(),
                title: Some(format!("{name}: the system landscape")),
                ..View::default()
            },
            elements: Some(
                ids.into_iter()
                    .map(|id| hiero_structurizr::workspace::ElementView {
                        id,
                        x: None,
                        y: None,
                    })
                    .collect(),
            ),
            relationships: Some(
                relationships
                    .into_iter()
                    .map(|id| RelationshipView {
                        id,
                        ..RelationshipView::default()
                    })
                    .collect(),
            ),
            ..ModelView::default()
        },
        ..ViewIn::default()
    };
    let from_json = std::mem::replace(&mut context.layout_from_json, false);
    let converted = static_view_to_diagram(&view, ViewKind::Landscape, context, None);
    context.layout_from_json = from_json;
    converted
}

/// A dynamic view as a dynamic C4 diagram, of the containers of the system it's about, the
/// components of the container it's about, or, about neither, the people and systems in it.
pub(super) fn dynamic_view_to_c4(
    view: &ViewIn,
    element_id: Option<&str>,
    context: &mut Context<'_, '_>,
) -> Converted {
    let scope = element_id
        .and_then(|id| context.index.element(id))
        .map(|e| e.model_type);
    let kind = match scope {
        Some(ModelType::Container) => ViewKind::Component,
        Some(ModelType::SoftwareSystem) => ViewKind::Container,
        _ => ViewKind::Landscape,
    };
    let mut as_static = view.clone();
    match kind {
        ViewKind::Component => as_static.container_id = element_id.map(str::to_owned),
        ViewKind::Container => as_static.model.software_system_id = element_id.map(str::to_owned),
        _ => {}
    }
    let steps = view.model.relationships.clone().unwrap_or_default();
    static_view_to_diagram(&as_static, kind, context, Some(&steps))
}

/// A dynamic view as a sequence diagram: its participants in a row, in the order they first
/// take part, and its steps, in order, as messages. A step against its relationship's way is
/// an answer, and an asynchronous relationship's an asynchronous message. Steps in parallel
/// follow one another.
pub(super) fn dynamic_view_to_sequence(view: &ViewIn, context: &mut Context<'_, '_>) -> Converted {
    let steps = view.model.relationships.clone().unwrap_or_default();
    let ordered = ordered_steps(&steps, context);
    let orders: Vec<Option<&str>> = ordered.iter().map(|(s, _)| s.order.as_deref()).collect();
    if orders
        .iter()
        .enumerate()
        .any(|(i, o)| o.is_some() && orders[..i].contains(o))
    {
        context.report.add(
            "Parallel steps in dynamic views are shown one after another",
            Some(view.key()),
        );
    }
    let mut participants: Vec<Value> = Vec::new();
    let mut model_ids: Vec<(String, String)> = Vec::new();
    let mut messages: Vec<Value> = Vec::new();
    for (i, (step, entry)) in ordered.iter().enumerate() {
        let relationship = &entry.relationship;
        let response = step.response == Some(true);
        let (from, to) = if response {
            (&relationship.destination_id, &relationship.source_id)
        } else {
            (&relationship.source_id, &relationship.destination_id)
        };
        let mut participant_id = |model_id: &str, context: &mut Context<'_, '_>| -> String {
            let id = format!("p-{model_id}");
            if !model_ids.iter().any(|(e, _)| *e == id)
                && let Some(entry) = context.index.element(model_id).cloned()
            {
                let mut p = participant(&entry, context);
                p.insert("id".into(), json!(id));
                p.insert("x".into(), json!(participants.len() as f64 * 1000.0));
                p.insert("y".into(), json!(0));
                participants.push(Value::Object(p));
                model_ids.push((id.clone(), model_id.to_owned()));
            }
            id
        };
        let source = participant_id(from, context);
        let target = participant_id(to, context);
        let mut message = Map::new();
        message.insert("id".into(), json!(format!("m-{}", i + 1)));
        message.insert("sourceId".into(), json!(source));
        message.insert("targetId".into(), json!(target));
        if response {
            message.insert("kind".into(), json!("return"));
        } else if is_async(entry) {
            message.insert("kind".into(), json!("async"));
        }
        context.optional(
            &mut message,
            "label",
            step.description
                .as_deref()
                .or(relationship.description.as_deref()),
            limits::MESSAGE_LABEL,
        );
        messages.push(Value::Object(message));
    }
    let mut content = Map::new();
    content.insert("elements".into(), Value::Array(participants));
    content.insert("connections".into(), Value::Array(messages));
    Converted {
        diagram: diagram_of(&view.model, "sequence", None, content, context),
        model_ids,
    }
}
