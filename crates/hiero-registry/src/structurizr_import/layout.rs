//! Placing a view's elements, its animation steps, and dynamic views as C4 or sequence diagrams.

use super::{
    AnimationStep, BOUNDARY_FOOTER, BOUNDARY_HEADER, CONTAINER_PADDING, Context, Converted,
    EMPTY_BOUNDARY, GRID, HashMap, HashSet, JSON_SCALE, LayoutDirection, LayoutEdge, LayoutNode,
    LayoutOptions, Map, ModelType, ModelView, NODE_SEPARATION, ORIGIN, Offset, RANK_SEPARATION,
    Rect, RelationshipView, Value, View, ViewIn, ViewKind, element_ids, has_shape_size, is_async,
    json, layered_layout, limits, object, ordered_steps, participant, size_of, snap,
    static_view_to_diagram, text, view_name,
};

/// `elements` placed: where the workspace's JSON put them, scaled, when it put them anywhere
/// and that's wanted, or else by the automatic layout, the way the view's automatic layout
/// says. Boundaries are sized to hold what's in them. With the elements, how far they were moved
/// from where the JSON put them, scaled, when they're there, and else none.
pub(super) fn laid_out(
    view: &ViewIn,
    elements: Vec<Map<String, Value>>,
    connections: &[Value],
    context: &Context<'_, '_>,
) -> (Vec<Map<String, Value>>, Option<Offset>) {
    let positions: HashMap<&str, (f64, f64)> = view
        .model
        .elements
        .iter()
        .flatten()
        .map(|e| (e.id.as_str(), (e.x.unwrap_or(0.0), e.y.unwrap_or(0.0))))
        .collect();
    let id_of = |e: &Map<String, Value>| text(e, "id").unwrap_or_default().to_owned();
    let parent_of = |e: &Map<String, Value>| text(e, "parentId").map(str::to_owned);
    let is_boundary = |e: &Map<String, Value>| text(e, "kind") == Some("boundary");
    // A view with automatic layout is laid out when it's drawn, whatever positions it has.
    let distinct: HashSet<String> = view
        .model
        .elements
        .iter()
        .flatten()
        .map(|e| format!("{},{}", e.x.unwrap_or(0.0), e.y.unwrap_or(0.0)))
        .collect();
    let placed_in_json =
        context.layout_from_json && view.model.automatic_layout.is_none() && distinct.len() > 1;
    let holds_nothing = |id: &str| !elements.iter().any(|e| text(e, "parentId") == Some(id));

    let mut rects: HashMap<String, Rect> = HashMap::new();
    let mut offset = None;
    if placed_in_json {
        // Where the workspace put each, scaled, so a diagram exported from here comes back
        // where it was.
        for element in elements.iter().filter(|e| !is_boundary(e)) {
            let id = id_of(element);
            let model_id = id
                .strip_prefix("e-")
                .or_else(|| id.strip_prefix("b-"))
                .unwrap_or(&id);
            let (x, y) = positions.get(model_id).copied().unwrap_or((0.0, 0.0));
            let size = size_of(element);
            rects.insert(
                id.clone(),
                Rect::new(
                    snap(x * JSON_SCALE),
                    snap(y * JSON_SCALE),
                    size.width,
                    size.height,
                ),
            );
        }
        // Boundaries round what they hold, the innermost first, as an outer one holds them too.
        let depth = |element: &Map<String, Value>| {
            let mut depth = 0;
            let mut at = parent_of(element);
            while let Some(parent) = at {
                depth += 1;
                at = elements
                    .iter()
                    .find(|e| text(e, "id") == Some(parent.as_str()))
                    .and_then(parent_of);
                if depth > elements.len() {
                    break;
                }
            }
            depth
        };
        let mut containers: Vec<&Map<String, Value>> =
            elements.iter().filter(|e| is_boundary(e)).collect();
        containers.sort_by_key(|e| std::cmp::Reverse(depth(e)));
        for container in containers {
            let id = id_of(container);
            let inside: Vec<Rect> = elements
                .iter()
                .filter(|e| parent_of(e).as_deref() == Some(id.as_str()))
                .filter_map(|e| rects.get(&id_of(e)).copied())
                .collect();
            if inside.is_empty() {
                // Under everything placed, as nothing in it says where it goes.
                let bottom = rects.values().map(Rect::bottom).fold(ORIGIN.y, f64::max);
                rects.insert(
                    id,
                    Rect::new(
                        ORIGIN.x,
                        snap(bottom + GRID * 4.0),
                        EMPTY_BOUNDARY.width,
                        EMPTY_BOUNDARY.height,
                    ),
                );
                continue;
            }
            let left = inside.iter().map(|r| r.x).fold(f64::INFINITY, f64::min) - CONTAINER_PADDING;
            let top = inside.iter().map(|r| r.y).fold(f64::INFINITY, f64::min) - BOUNDARY_HEADER;
            let right = inside
                .iter()
                .map(Rect::right)
                .fold(f64::NEG_INFINITY, f64::max)
                + CONTAINER_PADDING;
            let bottom = inside
                .iter()
                .map(Rect::bottom)
                .fold(f64::NEG_INFINITY, f64::max)
                + CONTAINER_PADDING
                + BOUNDARY_FOOTER;
            rects.insert(id, Rect::new(left, top, right - left, bottom - top));
        }
        // Moved only as far as it takes for all of it, boundaries too, to be on the canvas.
        let shift = |least: f64| {
            if least < 0.0 {
                (-least / GRID).ceil() * GRID
            } else {
                0.0
            }
        };
        let dx = shift(rects.values().map(|r| r.x).fold(f64::INFINITY, f64::min));
        let dy = shift(rects.values().map(|r| r.y).fold(f64::INFINITY, f64::min));
        if dx != 0.0 || dy != 0.0 {
            for r in rects.values_mut() {
                r.x += dx;
                r.y += dy;
            }
        }
        offset = Some((dx, dy));
    } else {
        let layout = view.model.automatic_layout.as_ref();
        // People first: where arrows loop, the layout puts first what comes first.
        let ordered = elements
            .iter()
            .filter(|e| text(e, "kind") == Some("person"))
            .chain(
                elements
                    .iter()
                    .filter(|e| text(e, "kind") != Some("person")),
            );
        let nodes: Vec<LayoutNode> = ordered
            .map(|element| {
                let id = id_of(element);
                let parent_id = parent_of(element);
                if is_boundary(element) {
                    if holds_nothing(&id) {
                        // Laid out as a box of its own, as there's nothing in it to size it.
                        LayoutNode {
                            id,
                            width: EMPTY_BOUNDARY.width,
                            height: EMPTY_BOUNDARY.height,
                            parent_id,
                            header: 0.0,
                            padding: 0.0,
                            footer: 0.0,
                        }
                    } else {
                        LayoutNode {
                            id,
                            width: 0.0,
                            height: 0.0,
                            parent_id,
                            header: BOUNDARY_HEADER,
                            padding: CONTAINER_PADDING,
                            footer: BOUNDARY_FOOTER,
                        }
                    }
                } else {
                    let size = size_of(element);
                    LayoutNode {
                        id,
                        width: size.width,
                        height: size.height,
                        parent_id,
                        header: 0.0,
                        padding: 0.0,
                        footer: 0.0,
                    }
                }
            })
            .collect();
        let edges: Vec<LayoutEdge> = connections
            .iter()
            .map(|c| LayoutEdge {
                source_id: text(object(c), "sourceId").unwrap_or_default().to_owned(),
                target_id: text(object(c), "targetId").unwrap_or_default().to_owned(),
            })
            .collect();
        let direction = layout
            .and_then(|l| l.rank_direction)
            .and_then(|d| LayoutDirection::parse(d.as_str()))
            .unwrap_or(LayoutDirection::TopBottom);
        let options = LayoutOptions {
            direction,
            rank_separation: RANK_SEPARATION
                .max(layout.and_then(|l| l.rank_separation).unwrap_or(0.0) * JSON_SCALE),
            node_separation: NODE_SEPARATION
                .max(layout.and_then(|l| l.node_separation).unwrap_or(0.0) * JSON_SCALE),
            origin: ORIGIN,
        };
        rects = layered_layout(&nodes, &edges, options);
    }

    let elements = elements
        .into_iter()
        .map(|mut element| {
            let id = id_of(&element);
            match rects.get(&id) {
                None => {
                    // An empty boundary: placed at the start, at its own size.
                    element.insert("x".into(), json!(ORIGIN.x));
                    element.insert("y".into(), json!(ORIGIN.y));
                }
                Some(rect) => {
                    element.insert("x".into(), json!(rect.x));
                    element.insert("y".into(), json!(rect.y));
                    if is_boundary(&element) || has_shape_size(&element) {
                        element.insert("width".into(), json!(rect.width));
                        element.insert("height".into(), json!(rect.height));
                    }
                }
            }
            element
        })
        .collect();
    (elements, offset)
}

/// A view's animation as diagram tags and scenes: a tag for each step, "Step 1" and so on,
/// holding the elements it adds, and a scene for each, showing it and every step before it.
/// Steps that add nothing on the diagram are left out.
pub(super) fn animation_tags(
    steps: &[AnimationStep],
    model_ids: &[(String, String)],
    elements: &[Map<String, Value>],
) -> (Vec<Value>, Vec<Value>, HashMap<String, Vec<String>>) {
    let element_id_of = element_ids(model_ids);
    let on_diagram: HashSet<&str> = elements
        .iter()
        .filter(|e| text(e, "kind") != Some("boundary"))
        .filter_map(|e| text(e, "id"))
        .collect();
    let mut tags: Vec<Value> = Vec::new();
    let mut tag_ids: Vec<String> = Vec::new();
    let mut scenes: Vec<Value> = Vec::new();
    let mut tagged: HashMap<String, Vec<String>> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut sorted: Vec<&AnimationStep> = steps.iter().collect();
    sorted.sort_by(|a, b| a.order.total_cmp(&b.order));
    for step in sorted {
        let mut added: Vec<String> = Vec::new();
        for id in step.elements.iter().flatten() {
            if let Some(element) = element_id_of.get(id.as_str())
                && on_diagram.contains(element)
                && !seen.contains(*element)
                && !added.iter().any(|a| a == element)
            {
                added.push((*element).to_owned());
            }
        }
        if added.is_empty() {
            continue;
        }
        let number = tags.len() + 1;
        let id = format!("step-{number}");
        let name = format!("Step {number}");
        tags.push(json!({"id": id, "name": name}));
        tag_ids.push(id.clone());
        scenes.push(json!({"id": format!("scene-step-{number}"), "name": name, "tags": tag_ids}));
        for element in added {
            seen.insert(element.clone());
            tagged.insert(element, vec![id.clone()]);
        }
    }
    (tags, scenes, tagged)
}

/// The diagram file's JSON for a view, of `diagram_type`, with `content`: its elements,
/// connections, tags, scenes, and settings.
pub(super) fn diagram_of(
    view: &ModelView,
    diagram_type: &str,
    subtype: Option<&str>,
    content: Map<String, Value>,
    context: &mut Context<'_, '_>,
) -> Map<String, Value> {
    let mut diagram = Map::new();
    diagram.insert(
        "id".into(),
        json!((context.new_id)(&view.view.key, diagram_type)),
    );
    let name = view_name(&view.view);
    diagram.insert("name".into(), json!(context.fit(&name, limits::NAME)));
    diagram.insert("type".into(), json!(diagram_type));
    if let Some(subtype) = subtype {
        diagram.insert("subtype".into(), json!(subtype));
    }
    context.optional(
        &mut diagram,
        "description",
        view.view.description.as_deref(),
        limits::DIAGRAM_DESCRIPTION,
    );
    diagram.extend(content);
    diagram
        .entry("connections")
        .or_insert_with(|| Value::Array(Vec::new()));
    diagram.insert("createdAt".into(), json!(context.now));
    diagram.insert("updatedAt".into(), json!(context.now));
    diagram
}

/// Compares step numbers such as "2" and "10", or "2.1" and "2.10", by their numbers.
pub(super) fn compare_orders(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    let parts = |order: Option<&str>| -> Vec<f64> {
        order
            .unwrap_or_default()
            .split('.')
            .map(|p| {
                let p = p.trim();
                if p.is_empty() {
                    0.0
                } else {
                    p.parse::<f64>().unwrap_or(f64::NAN)
                }
            })
            .collect()
    };
    let (x, y) = (parts(a), parts(b));
    for i in 0..x.len().max(y.len()) {
        let difference = x.get(i).copied().unwrap_or(-1.0) - y.get(i).copied().unwrap_or(-1.0);
        if difference != 0.0 && !difference.is_nan() {
            return difference.total_cmp(&0.0);
        }
    }
    std::cmp::Ordering::Equal
}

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
                    .map(|id| hiero_core::structurizr::workspace::ElementView {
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
