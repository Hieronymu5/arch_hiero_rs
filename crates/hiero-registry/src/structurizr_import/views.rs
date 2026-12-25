//! Static views as diagrams: their elements, groups, relationships, and routes.

use super::{
    ColorScheme, Context, Converted, DIAGRAM_FILE_FORMAT, DIAGRAM_FILE_VERSION, DiagramFileError,
    GROUP_SEPARATOR_PROPERTY, HashMap, HashSet, ImportReport, InteractionStyle, JSON_SCALE, Map,
    ModelEntry, ModelType, ModelView, RelationshipView, StoredDiagram, Value, ViewIn, ViewKind,
    Workspace, animation_tags, arrow_routing, boundary_id, boundary_look, boundary_of,
    built_in_tags, c4_element, compare_orders, diagram_from_file, diagram_of, element_style,
    index_model, is_deployed, js_round, json, label_position, laid_out, limits, ops,
    relationship_style, text,
};

/// A static or deployment view as a C4 diagram, or, given `steps`, a dynamic view as a
/// dynamic one. A container or component view has a boundary round the system or container in
/// scope, and round other systems' containers or other containers' components when the view
/// shows their boundaries. A deployment view's deployment nodes are boundaries round what's
/// deployed on them. Elements in a group are in a boundary round the group, inside any
/// boundary they're in.
pub(super) fn static_view_to_diagram(
    view: &ViewIn,
    kind: ViewKind,
    context: &mut Context<'_, '_>,
    steps: Option<&[RelationshipView]>,
) -> Converted {
    let deployment = kind == ViewKind::Deployment;
    let scope_id = if kind == ViewKind::Component {
        view.container_id.clone()
    } else {
        view.model.software_system_id.clone()
    };
    let entries: Vec<ModelEntry> = view
        .model
        .elements
        .iter()
        .flatten()
        .filter_map(|placed| context.index.element(&placed.id))
        .filter(|e| e.model_type.is_static() || (deployment && is_deployed(e.model_type)))
        .cloned()
        .collect();

    let mut boundary_ids: Vec<String> = Vec::new();
    let mut add_boundary = |id: &str| {
        if !boundary_ids.iter().any(|b| b == id) {
            boundary_ids.push(id.to_owned());
        }
    };
    if deployment {
        for e in entries
            .iter()
            .filter(|e| e.model_type == ModelType::DeploymentNode)
        {
            add_boundary(&e.id);
        }
    } else if matches!(kind, ViewKind::Container | ViewKind::Component)
        && let Some(scope) = &scope_id
    {
        add_boundary(scope);
        let child_type = if kind == ViewKind::Container {
            ModelType::Container
        } else {
            ModelType::Component
        };
        for entry in &entries {
            if entry.model_type == child_type
                && let Some(parent) = &entry.parent_id
                && (parent == scope || view.shows_other_boundaries)
            {
                add_boundary(parent);
            }
        }
    }

    let mut elements: Vec<Map<String, Value>> = Vec::new();
    let mut model_ids: Vec<(String, String)> = Vec::new();
    let parent_of = |entry: &ModelEntry| {
        entry
            .parent_id
            .as_ref()
            .filter(|p| boundary_ids.contains(p))
            .map(|p| boundary_id(p))
    };
    for id in &boundary_ids {
        let Some(entry) = context.index.element(id).cloned() else {
            continue;
        };
        let mut boundary = boundary_of(&entry, context);
        if deployment && let Some(parent) = parent_of(&entry) {
            boundary.insert("parentId".into(), json!(parent));
        }
        elements.push(boundary);
        model_ids.push((boundary_id(id), id.clone()));
    }
    for entry in &entries {
        // An element shown as a boundary isn't shown again.
        if boundary_ids.contains(&entry.id) {
            continue;
        }
        let mut element = c4_element(entry, context);
        if let Some(parent) = parent_of(entry) {
            element.insert("parentId".into(), json!(parent));
        }
        let id = text(&element, "id").unwrap_or_default().to_owned();
        elements.push(element);
        model_ids.push((id, entry.id.clone()));
    }
    let grouped = if deployment {
        elements
    } else {
        with_groups(elements, &model_ids, context)
    };
    if entries.iter().any(|e| e.has_health_checks) {
        context
            .report
            .add("Health checks aren’t imported", Some(view.key()));
    }

    // A dynamic view's steps, else the view's relationships.
    let mut connections = match steps {
        Some(steps) => dynamic_connections(steps, &grouped, &model_ids, context, view.key()),
        None => c4_connections(view, &grouped, &model_ids, context),
    };
    let (placed, offset) = laid_out(view, grouped, &connections, context);
    placed_vertices(&mut connections, offset);
    let (tags, scenes, tagged) = animation_tags(
        view.model.animations.as_deref().unwrap_or_default(),
        &model_ids,
        &placed,
    );
    let with_tags: Vec<Value> = placed
        .into_iter()
        .map(|mut element| {
            if let Some(t) = text(&element, "id").and_then(|id| tagged.get(id)) {
                element.insert("tags".into(), json!(t));
            }
            Value::Object(element)
        })
        .collect();
    let scope_element = scope_id.as_ref().and_then(|scope| {
        model_ids
            .iter()
            .find(|(_, m)| m == scope)
            .map(|(e, _)| e.clone())
    });
    let mut content = Map::new();
    content.insert("elements".into(), Value::Array(with_tags));
    content.insert("connections".into(), Value::Array(connections));
    if !tags.is_empty() {
        content.insert("tags".into(), json!(tags));
        content.insert("scenes".into(), json!(scenes));
    }
    if let Some(settings) = view_settings(view, deployment, scope_element) {
        content.insert("structurizrView".into(), Value::Object(settings));
    }
    let subtype = if steps.is_some() {
        Some("dynamic")
    } else {
        kind.subtype()
    };
    Converted {
        diagram: diagram_of(&view.model, "c4", subtype, content, context),
        model_ids,
    }
}

/// A static or deployment view of `workspace`, of `kind`, as a C4 diagram with the id `id`,
/// arranged by the C4 type's rules, and which model element each of its elements stands for,
/// by the element's id. With `from_json`, each element is where the view places it, as
/// Structurizr's units. A component view is of `container_id`, and a deployment view of
/// `environment`. For the C4 Model type, whose views are drawn from its model.
#[allow(clippy::too_many_arguments)]
pub fn model_view_diagram(
    workspace: &Workspace,
    kind: ViewKind,
    view: ModelView,
    container_id: Option<String>,
    environment: Option<String>,
    from_json: bool,
    now: &str,
    id: &str,
) -> Result<(StoredDiagram, Vec<(String, String)>), String> {
    let owned = id.to_owned();
    let mut context = Context {
        workspace,
        index: index_model(workspace),
        report: ImportReport::default(),
        layout_from_json: from_json,
        now: now.to_owned(),
        new_id: Box::new(move |_: &str, _: &str| owned.clone()),
    };
    let view = ViewIn {
        model: view,
        container_id,
        environment,
        shows_other_boundaries: false,
    };
    let converted = static_view_to_diagram(&view, kind, &mut context, None);
    let name = converted.name().to_owned();
    let file = json!({
        "format": DIAGRAM_FILE_FORMAT,
        "version": DIAGRAM_FILE_VERSION,
        "diagram": Value::Object(converted.diagram),
    });
    let mut stored = diagram_from_file(&file)
        .map_err(|DiagramFileError(e)| format!("“{name}” couldn’t be made into a diagram: {e}"))?;
    if let Ok(arranged) = ops(stored.meta.diagram_type).arranged(&stored.content, &stored.colors) {
        stored.content = arranged;
    }
    Ok((stored, converted.model_ids))
}

/// How `view` is exported again, kept on its diagram: its key, a deployment view's
/// environment, the element it's of, by its id on the diagram, and how it lays itself out.
pub(super) fn view_settings(
    view: &ViewIn,
    deployment: bool,
    scope_element: Option<String>,
) -> Option<Map<String, Value>> {
    let mut settings = Map::new();
    let key = view.key();
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && key.chars().count() <= limits::VIEW_KEY
    {
        settings.insert("key".into(), json!(key));
    }
    if deployment {
        let environment: String = view
            .environment
            .as_deref()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(limits::NAME)
            .collect();
        if !environment.is_empty() {
            settings.insert("environment".into(), json!(environment));
        }
    }
    if let Some(scope) = scope_element {
        settings.insert("scopeId".into(), json!(scope));
    }
    if let Some(auto) = &view.model.automatic_layout {
        let gap = |value: Option<f64>| {
            value
                .filter(|v| v.is_finite())
                .map(|v| js_round(v.clamp(0.0, limits::MAX_SEPARATION)) as i64)
        };
        let mut layout = Map::new();
        layout.insert(
            "rankDirection".into(),
            json!(auto.rank_direction.map_or("TopBottom", |d| d.as_str())),
        );
        if let Some(gap) = gap(auto.rank_separation) {
            layout.insert("rankSeparation".into(), json!(gap));
        }
        if let Some(gap) = gap(auto.node_separation) {
            layout.insert("nodeSeparation".into(), json!(gap));
        }
        settings.insert("automaticLayout".into(), Value::Object(layout));
    }
    (!settings.is_empty()).then_some(settings)
}

/// `elements` with a boundary round each group of them, and round each group in a group, when
/// the model's group separator nests them, such as "Voyago/Digital". A group's boundary is in
/// the boundary its elements are in, and an element in a group is in the group's.
pub(super) fn with_groups(
    elements: Vec<Map<String, Value>>,
    model_ids: &[(String, String)],
    context: &mut Context<'_, '_>,
) -> Vec<Map<String, Value>> {
    let separator = context
        .workspace
        .model
        .as_ref()
        .and_then(|m| m.properties.as_ref())
        .and_then(|p| p.get(GROUP_SEPARATOR_PROPERTY))
        .cloned();
    let mut groups: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut result = Vec::with_capacity(elements.len());
    for mut element in elements {
        let model_id = model_ids
            .iter()
            .find(|(e, _)| Some(e.as_str()) == text(&element, "id"))
            .map(|(_, m)| m.clone());
        let group = if text(&element, "kind") == Some("boundary") {
            None
        } else {
            model_id
                .and_then(|m| context.index.element(&m))
                .and_then(|e| e.group.as_deref())
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .map(str::to_owned)
        };
        let Some(group) = group else {
            result.push(element);
            continue;
        };
        let names: Vec<String> = match separator.as_deref().filter(|s| !s.is_empty()) {
            Some(separator) => group
                .split(separator)
                .map(str::trim)
                .map(str::to_owned)
                .collect(),
            None => vec![group.clone()],
        }
        .into_iter()
        .filter(|n| !n.is_empty())
        .collect();
        let mut parent_id = text(&element, "parentId").map(str::to_owned);
        for depth in 0..names.len() {
            let path = names[..=depth].join(separator.as_deref().unwrap_or_default());
            let key = format!("{}\u{0}{path}", parent_id.as_deref().unwrap_or_default());
            if !groups.iter().any(|(k, _)| *k == key) {
                let style = element_style(
                    context.configuration(),
                    &["Group".to_owned(), format!("Group:{path}")],
                    ColorScheme::Light,
                );
                let mut boundary = Map::new();
                boundary.insert("id".into(), json!(format!("g-{}", groups.len() + 1)));
                boundary.insert("kind".into(), json!("boundary"));
                boundary.insert("boundaryType".into(), json!("group"));
                boundary.insert(
                    "label".into(),
                    json!(context.fit(&names[depth], limits::NAME)),
                );
                if let Some(parent) = &parent_id {
                    boundary.insert("parentId".into(), json!(parent));
                }
                boundary_look(&mut boundary, &style);
                boundary.insert("x".into(), json!(0));
                boundary.insert("y".into(), json!(0));
                groups.push((key.clone(), boundary));
            }
            parent_id = groups
                .iter()
                .find(|(k, _)| *k == key)
                .and_then(|(_, g)| text(g, "id"))
                .map(str::to_owned);
        }
        match parent_id {
            Some(parent) => {
                element.insert("parentId".into(), json!(parent));
            }
            None => {
                element.remove("parentId");
            }
        }
        result.push(element);
    }
    // Groups before what they hold, as boundaries are drawn behind.
    groups.into_iter().map(|(_, g)| g).chain(result).collect()
}

/// Whether a relationship is asynchronous, by its interaction style or its tags.
pub(super) fn is_async(entry: &hiero_core::structurizr::index::RelationshipEntry) -> bool {
    entry.relationship.interaction_style == Some(InteractionStyle::Asynchronous)
        || entry.tags.iter().any(|t| t == built_in_tags::ASYNCHRONOUS)
}

/// A relationship's model details, its asynchronous tags left out when it's asynchronous,
/// which its kind says instead.
pub(super) fn relationship_details(
    entry: &hiero_core::structurizr::index::RelationshipEntry,
    context: &mut Context<'_, '_>,
) -> Map<String, Value> {
    let item = &entry.relationship.item;
    let mut map = Map::new();
    let tags: Vec<String> = if is_async(entry) {
        entry
            .tags
            .iter()
            .filter(|t| *t != built_in_tags::ASYNCHRONOUS && *t != built_in_tags::SYNCHRONOUS)
            .cloned()
            .collect()
    } else {
        entry.tags.clone()
    };
    context.details(
        &mut map,
        &tags,
        entry.model_id.as_deref(),
        item.url.as_deref(),
        &item.properties.clone().unwrap_or_default(),
        item.perspectives.as_deref().unwrap_or_default(),
    );
    map
}

/// A relationship's line on a view: its routing and where its caption sits, each the view's own,
/// else its style's, and the corners it passes through, still in Structurizr's units, which
/// `laid_out` places.
pub(super) fn route_of(
    map: &mut Map<String, Value>,
    shown: &RelationshipView,
    entry: &hiero_core::structurizr::index::RelationshipEntry,
    context: &Context<'_, '_>,
) {
    let style = relationship_style(
        context
            .workspace
            .views
            .as_ref()
            .and_then(|v| v.configuration.as_ref()),
        &entry.tags,
        ColorScheme::Light,
    );
    let routing = arrow_routing(shown.routing.or(style.routing));
    if !routing.is_straight() {
        map.insert("routing".into(), json!(routing.key()));
    }
    // Where its caption sits along the line: the view's own, else its style's.
    if let Some(position) = label_position(shown.position.or(style.position)) {
        map.insert("labelPosition".into(), json!(position));
    }
    if let Some(vertices) = shown.vertices.as_ref().filter(|v| !v.is_empty()) {
        let points: Vec<Value> = vertices
            .iter()
            .map(|v| json!({"x": v.x, "y": v.y}))
            .collect();
        map.insert("vertices".into(), Value::Array(points));
    }
}

/// `connections`' corners, in Structurizr's units, placed as `laid_out` placed the elements:
/// scaled and moved by `offset` when the elements are where the JSON put them, and else left
/// out, as they'd be nowhere near the elements laid out.
pub(super) fn placed_vertices(connections: &mut [Value], placed: Option<Offset>) {
    for connection in connections {
        let Value::Object(map) = connection else {
            continue;
        };
        let Some(Value::Array(vertices)) = map.remove("vertices") else {
            continue;
        };
        let Some((dx, dy)) = placed else {
            continue;
        };
        let scaled: Vec<Value> = vertices
            .iter()
            .map(|v| {
                let at = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                json!({
                    "x": js_round(at("x") * JSON_SCALE) + dx,
                    "y": js_round(at("y") * JSON_SCALE) + dy,
                })
            })
            .collect();
        map.insert("vertices".into(), Value::Array(scaled));
    }
}

/// The diagram's element for each model element, the last that stands for it.
pub(super) fn element_ids(model_ids: &[(String, String)]) -> HashMap<&str, &str> {
    model_ids
        .iter()
        .map(|(e, m)| (m.as_str(), e.as_str()))
        .collect()
}

pub(super) fn kinds_of(elements: &[Map<String, Value>]) -> HashMap<String, String> {
    elements
        .iter()
        .filter_map(|e| Some((text(e, "id")?.to_owned(), text(e, "kind")?.to_owned())))
        .collect()
}

/// The view's relationships as C4 relationships between the diagram's elements. One to or
/// from a boundary, one from an element to itself, and a second one the same way between two
/// elements are left out, as C4 diagrams can't draw them.
pub(super) fn c4_connections(
    view: &ViewIn,
    elements: &[Map<String, Value>],
    model_ids: &[(String, String)],
    context: &mut Context<'_, '_>,
) -> Vec<Value> {
    let element_id_of = element_ids(model_ids);
    let kind_of = kinds_of(elements);
    let mut connections = Vec::new();
    let mut joined: HashSet<(String, String)> = HashSet::new();
    for shown in view.model.relationships.iter().flatten() {
        let Some(entry) = context.index.relationship(&shown.id).cloned() else {
            continue;
        };
        let relationship = &entry.relationship;
        let (Some(source), Some(target)) = (
            element_id_of.get(relationship.source_id.as_str()),
            element_id_of.get(relationship.destination_id.as_str()),
        ) else {
            continue;
        };
        if kind_of.get(*source).map(String::as_str) == Some("boundary")
            || kind_of.get(*target).map(String::as_str) == Some("boundary")
        {
            context.report.add(
                "Relationships to or from a boundary were left out",
                Some(view.key()),
            );
            continue;
        }
        if source == target {
            context.report.add(
                "Relationships from an element to itself were left out",
                Some(view.key()),
            );
            continue;
        }
        if !joined.insert(((*source).to_owned(), (*target).to_owned())) {
            context.report.add(
                "Where two elements had more than one relationship the same way, only the first was kept",
                Some(view.key()),
            );
            continue;
        }
        // Asynchronous is kept as the relationship's own, not as a tag, which export adds
        // back. Structurizr tags every relationship Synchronous at first, so that tag goes
        // with it.
        let mut map = relationship_details(&entry, context);
        if is_async(&entry) {
            map.insert("kind".into(), json!("async"));
        }
        map.insert("id".into(), json!(format!("r-{}", relationship.item.id)));
        map.insert("sourceId".into(), json!(source));
        map.insert("targetId".into(), json!(target));
        context.optional(
            &mut map,
            "description",
            shown
                .description
                .as_deref()
                .or(relationship.description.as_deref()),
            limits::RELATIONSHIP_DESCRIPTION,
        );
        context.optional(
            &mut map,
            "technology",
            relationship.technology.as_deref(),
            limits::TECHNOLOGY,
        );
        route_of(&mut map, shown, &entry, context);
        connections.push(Value::Object(map));
    }
    connections
}

/// A dynamic view's steps in order, with their entries, those whose relationships aren't in
/// the model left out.
pub(super) fn ordered_steps<'a>(
    steps: &'a [RelationshipView],
    context: &Context<'_, '_>,
) -> Vec<(
    &'a RelationshipView,
    hiero_core::structurizr::index::RelationshipEntry,
)> {
    let mut found: Vec<(usize, &RelationshipView, _)> = steps
        .iter()
        .enumerate()
        .filter_map(|(i, step)| Some((i, step, context.index.relationship(&step.id)?.clone())))
        .collect();
    found.sort_by(|a, b| {
        compare_orders(a.1.order.as_deref(), b.1.order.as_deref()).then(a.0.cmp(&b.0))
    });
    found.into_iter().map(|(_, s, e)| (s, e)).collect()
}

/// A dynamic view's steps as a dynamic C4 diagram's relationships, in order, one each, with the
/// step's own description, else its relationship's. An answer runs from the relationship's
/// destination back to its source. Steps to or from a boundary, or from an element to itself,
/// are left out, as C4 diagrams can't draw them.
pub(super) fn dynamic_connections(
    steps: &[RelationshipView],
    elements: &[Map<String, Value>],
    model_ids: &[(String, String)],
    context: &mut Context<'_, '_>,
    key: &str,
) -> Vec<Value> {
    let element_id_of = element_ids(model_ids);
    let kind_of = kinds_of(elements);
    let mut connections = Vec::new();
    for (n, (step, entry)) in ordered_steps(steps, context).into_iter().enumerate() {
        let relationship = &entry.relationship;
        let response = step.response == Some(true);
        let (from, to) = if response {
            (&relationship.destination_id, &relationship.source_id)
        } else {
            (&relationship.source_id, &relationship.destination_id)
        };
        let (Some(source), Some(target)) = (
            element_id_of.get(from.as_str()),
            element_id_of.get(to.as_str()),
        ) else {
            continue;
        };
        if kind_of.get(*source).map(String::as_str) == Some("boundary")
            || kind_of.get(*target).map(String::as_str) == Some("boundary")
        {
            context.report.add(
                "Relationships to or from a boundary were left out",
                Some(key),
            );
            continue;
        }
        if source == target {
            context.report.add(
                "Relationships from an element to itself were left out",
                Some(key),
            );
            continue;
        }
        let mut map = relationship_details(&entry, context);
        if response {
            map.insert("kind".into(), json!("return"));
        } else if is_async(&entry) {
            map.insert("kind".into(), json!("async"));
        }
        map.insert(
            "id".into(),
            json!(format!("r-{}-{}", relationship.item.id, n + 1)),
        );
        map.insert("sourceId".into(), json!(source));
        map.insert("targetId".into(), json!(target));
        context.optional(
            &mut map,
            "description",
            step.description
                .as_deref()
                .or(relationship.description.as_deref()),
            limits::RELATIONSHIP_DESCRIPTION,
        );
        context.optional(
            &mut map,
            "technology",
            relationship.technology.as_deref(),
            limits::TECHNOLOGY,
        );
        let order = step.order.as_deref().map(str::trim).filter(|o| {
            !o.is_empty()
                && o.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                && o.chars().count() <= limits::STEP_ORDER
        });
        map.insert(
            "order".into(),
            json!(order.map_or_else(|| (n + 1).to_string(), str::to_owned)),
        );
        route_of(&mut map, step, &entry, context);
        connections.push(Value::Object(map));
    }
    connections
}

/// How far elements placed where the JSON put them were moved, across and down.
pub(super) type Offset = (f64, f64);
