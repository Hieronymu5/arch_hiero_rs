//! Placing a view's elements and its animation steps.

use super::{
    AnimationStep, BOUNDARY_FOOTER, BOUNDARY_HEADER, CONTAINER_PADDING, Context, EMPTY_BOUNDARY,
    GRID, HashMap, HashSet, JSON_SCALE, LayoutDirection, LayoutEdge, LayoutNode, LayoutOptions,
    Map, ModelView, NODE_SEPARATION, ORIGIN, RANK_SEPARATION, Rect, Value, ViewIn, has_shape_size,
    json, layered_layout, limits, object, size_of, snap, text, view_name,
};

pub(super) type Offset = (f64, f64);

/// The diagram's element for each model element, the last that stands for it.
pub(super) fn element_ids(model_ids: &[(String, String)]) -> HashMap<&str, &str> {
    model_ids
        .iter()
        .map(|(e, m)| (m.as_str(), e.as_str()))
        .collect()
}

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
