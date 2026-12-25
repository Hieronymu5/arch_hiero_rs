//! Elements: their C4 kinds, shapes, looks, sizes, and the boundaries round them.

use super::{
    C4Kind, COMPONENT_SIZE, Context, ENVIRONMENT_PROPERTY, ElementStyle, ExtraShape, GRID,
    InstanceCount, LineStyle, MAX_INSTANCE_COUNT, Map, ModelEntry, ModelType, PERSON_SIZE,
    SYSTEM_SIZE, Size, Value, built_in_tags, c4_shape_by_shape, container_type_by_shape, hex_color,
    json, limits, natural_size, nearest_c4_color,
};

/// The tags Structurizr gives everything of a kind, which styles use but aren't worth keeping.
/// "Synchronous" and "Asynchronous" are written by people, in the DSL, so are kept.
pub(super) fn is_built_in(tag: &str) -> bool {
    [
        built_in_tags::ELEMENT,
        built_in_tags::RELATIONSHIP,
        built_in_tags::PERSON,
        built_in_tags::SOFTWARE_SYSTEM,
        built_in_tags::CONTAINER,
        built_in_tags::COMPONENT,
        built_in_tags::DEPLOYMENT_NODE,
        built_in_tags::INFRASTRUCTURE_NODE,
        built_in_tags::SOFTWARE_SYSTEM_INSTANCE,
        built_in_tags::CONTAINER_INSTANCE,
    ]
    .contains(&tag)
}

/// Whether `icon` is an image as a data URI a C4 element can draw.
pub(super) fn is_drawable_icon(icon: &str) -> bool {
    let Some(rest) = icon.strip_prefix("data:image/") else {
        return false;
    };
    let Some((format, data)) = rest.split_once(";base64,") else {
        return false;
    };
    let body = data.trim_end_matches('=');
    ["png", "jpeg", "gif", "webp", "svg+xml"].contains(&format)
        && !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/')
}

pub(super) fn boundary_id(model_id: &str) -> String {
    format!("b-{model_id}")
}

/// A boundary's look from a style: its line and text in the style's text color, or stroke.
pub(super) fn boundary_look(map: &mut Map<String, Value>, style: &ElementStyle) {
    let line = hex_color(style.stroke.as_deref()).or_else(|| hex_color(style.color.as_deref()));
    if let Some(line) = line {
        map.insert("strokeColor".into(), json!(line));
    }
    if let Some(text) = hex_color(style.color.as_deref()) {
        map.insert("fontColor".into(), json!(text));
    }
    border_and_opacity(map, style);
}

pub(super) fn border_and_opacity(map: &mut Map<String, Value>, style: &ElementStyle) {
    match style.border {
        Some(LineStyle::Dashed) => {
            map.insert("borderStyle".into(), json!("dashed"));
        }
        Some(LineStyle::Dotted) => {
            map.insert("borderStyle".into(), json!("dotted"));
        }
        _ => {}
    }
    if let Some(opacity) = style.opacity {
        let opacity = js_round(opacity.clamp(0.0, 100.0));
        if opacity < 100.0 {
            map.insert("opacity".into(), json!(opacity as i64));
        }
    }
}

/// JavaScript's `Math.round`: halves go up.
pub(super) fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

pub(super) fn snap(v: f64) -> f64 {
    js_round(v / GRID) * GRID
}

/// The C4 kind each kind of model element is drawn as; anything else is drawn as a system.
pub(super) fn c4_kind(model_type: ModelType) -> &'static str {
    match model_type {
        ModelType::Person => "person",
        ModelType::Container => "container",
        ModelType::Component => "component",
        ModelType::CustomElement => "element",
        ModelType::InfrastructureNode => "infrastructure-node",
        _ => "system",
    }
}

/// The shape an element of `kind`, and for a container `container_type`, is drawn in without
/// a shape of its own.
pub(super) fn native_shape(kind: &str, container_type: Option<&str>) -> &'static str {
    match kind {
        "person" => "person",
        "component" => "component",
        "container" => match container_type {
            Some("web-application") => "browser",
            Some("static-content") => "folder",
            Some("backend") => "terminal",
            Some("service") => "hexagon",
            Some("queue" | "topic") => "pipe",
            Some("store") => "bucket",
            Some("database") => "cylinder",
            _ => "box",
        },
        _ => "box",
    }
}

pub(super) fn text<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(Value::as_str)
}

pub(super) fn object(value: &Value) -> &Map<String, Value> {
    static EMPTY: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    value.as_object().unwrap_or(&EMPTY)
}

/// The size an element starts at: its own shape's, else its kind's or container type's, as
/// [`natural_size`] gives it.
pub(super) fn size_of(element: &Map<String, Value>) -> Size {
    let parse = |key: &str| element.get(key).cloned();
    let kind = parse("kind")
        .and_then(|k| serde_json::from_value::<C4Kind>(k).ok())
        .unwrap_or(C4Kind::System);
    let kind_size = match kind {
        C4Kind::Person => PERSON_SIZE,
        C4Kind::Component => COMPONENT_SIZE,
        _ => SYSTEM_SIZE,
    };
    natural_size(
        kind,
        parse("containerType").and_then(|t| serde_json::from_value(t).ok()),
        parse("c4Shape").and_then(|s| serde_json::from_value(s).ok()),
        kind_size,
    )
}

/// Whether an element's own shape has a size of its own, which it's then given.
pub(super) fn has_shape_size(element: &Map<String, Value>) -> bool {
    element
        .get("c4Shape")
        .cloned()
        .and_then(|s| serde_json::from_value::<ExtraShape>(s).ok())
        .and_then(ExtraShape::size)
        .is_some()
}

/// A boundary round a model element: a system's, a container's, or a deployment node's, with
/// the node's technology, how many there are, and its style's border and text colors.
pub(super) fn boundary_of(entry: &ModelEntry, context: &mut Context<'_, '_>) -> Map<String, Value> {
    let node = entry.model_type == ModelType::DeploymentNode;
    let mut map = Map::new();
    let mut properties = entry.properties.clone();
    // A top-level node keeps its environment, for the deployment view to be exported again.
    if node
        && entry.parent_id.is_none()
        && let Some(environment) = entry.environment.as_deref().filter(|e| !e.is_empty())
    {
        properties.insert(ENVIRONMENT_PROPERTY.into(), environment.into());
    }
    context.details(
        &mut map,
        &entry.tags,
        entry.model_id.as_deref(),
        entry.url.as_deref(),
        &properties,
        &entry.perspectives,
    );
    map.insert("id".into(), json!(boundary_id(&entry.id)));
    map.insert("kind".into(), json!("boundary"));
    map.insert(
        "label".into(),
        json!(context.fit(&entry.name, limits::NAME)),
    );
    if entry.model_type == ModelType::Container {
        map.insert("boundaryType".into(), json!("container"));
    }
    if node {
        map.insert("boundaryType".into(), json!("deployment-node"));
    }
    context.optional(
        &mut map,
        "description",
        entry.description.as_deref(),
        limits::C4_DESCRIPTION,
    );
    if node {
        context.optional(
            &mut map,
            "technology",
            entry.technology.as_deref(),
            limits::TECHNOLOGY,
        );
        if let Some(instances) = entry
            .instances
            .as_deref()
            .map(str::trim)
            .filter(|i| !i.is_empty())
        {
            match InstanceCount::parse(&instances.replacen("..", "-", 1), MAX_INSTANCE_COUNT) {
                Ok(count) if !count.is_one() => {
                    map.insert("instanceCount".into(), json!(count));
                }
                Ok(_) => {}
                Err(_) if instances == "1" => {}
                Err(_) => context.report.add(
                    "Instance counts ArchHiero can’t show were left out",
                    Some(instances),
                ),
            }
        }
        let style = context.style_of(&entry.tags);
        boundary_look(&mut map, &style);
        context.icon_of(&mut map, style.icon.as_deref());
    }
    map.insert("x".into(), json!(0));
    map.insert("y".into(), json!(0));
    map
}

/// A model element as a C4 element, not yet placed, in its style's shape and colors. An
/// instance in a deployment is drawn as what it's an instance of: its name, description,
/// technology, and look, with its own tags as well, and its own perspectives, then those of
/// what it's an instance of that it hasn't, as Structurizr's deployment views show them.
pub(super) fn c4_element(entry: &ModelEntry, context: &mut Context<'_, '_>) -> Map<String, Value> {
    let instance_of = entry
        .instance_of
        .as_deref()
        .and_then(|id| context.index.element(id))
        .cloned();
    let base = instance_of.as_ref().unwrap_or(entry);
    let tags: Vec<String> = match &instance_of {
        Some(of) => of.tags.iter().chain(&entry.tags).cloned().collect(),
        None => entry.tags.clone(),
    };
    // Its own first, so they win over the same names from what it's an instance of.
    let perspectives: Vec<_> = match &instance_of {
        Some(of) => entry
            .perspectives
            .iter()
            .chain(&of.perspectives)
            .cloned()
            .collect(),
        None => entry.perspectives.clone(),
    };
    let style = context.style_of(&tags);
    let kind = c4_kind(base.model_type);
    let container_type = style
        .shape
        .filter(|_| kind == "container")
        .and_then(container_type_by_shape);
    // A shape of its own, where its kind, or its container type, draws it in another.
    let c4_shape = style
        .shape
        .map(c4_shape_by_shape)
        .filter(|shape| *shape != native_shape(kind, container_type));
    let color = nearest_c4_color(style.background.as_deref());
    let mut map = Map::new();
    context.details(
        &mut map,
        &tags,
        entry.model_id.as_deref(),
        entry.url.as_deref(),
        &entry.properties,
        &perspectives,
    );
    map.insert("id".into(), json!(format!("e-{}", entry.id)));
    map.insert("kind".into(), json!(kind));
    map.insert("label".into(), json!(context.fit(&base.name, limits::NAME)));
    context.optional(
        &mut map,
        "description",
        base.description.as_deref(),
        limits::C4_DESCRIPTION,
    );
    if let Some(color) = color {
        map.insert("color".into(), json!(color));
    }
    if let Some(container_type) = container_type {
        map.insert("containerType".into(), json!(container_type));
    }
    if let Some(shape) = c4_shape {
        map.insert("c4Shape".into(), json!(shape));
    }
    for (key, value) in [
        ("fillColor", &style.background),
        ("strokeColor", &style.stroke),
        ("fontColor", &style.color),
    ] {
        if let Some(color) = hex_color(value.as_deref()) {
            map.insert(key.into(), json!(color));
        }
    }
    border_and_opacity(&mut map, &style);
    context.icon_of(&mut map, style.icon.as_deref());
    let terminology = context
        .configuration()
        .and_then(|c| c.terminology.clone())
        .unwrap_or_default();
    let type_name = match base.model_type {
        ModelType::CustomElement => base.metadata.clone(),
        ModelType::Person => terminology.person,
        ModelType::SoftwareSystem => terminology.software_system,
        _ => None,
    };
    if matches!(kind, "person" | "system" | "element") {
        context.optional(
            &mut map,
            "typeName",
            type_name.as_deref(),
            limits::TYPE_NAME,
        );
    }
    if matches!(kind, "container" | "component" | "infrastructure-node") {
        context.optional(
            &mut map,
            "technology",
            base.technology.as_deref(),
            limits::TECHNOLOGY,
        );
    }
    map.insert("x".into(), json!(0));
    map.insert("y".into(), json!(0));
    map
}

/// A model element as a sequence diagram's participant, not yet placed.
pub(super) fn participant(entry: &ModelEntry, context: &mut Context<'_, '_>) -> Map<String, Value> {
    let style = context.style_of(&entry.tags);
    let color = nearest_c4_color(style.background.as_deref());
    let storage = match style.shape {
        Some(hiero_core::structurizr::workspace::Shape::Cylinder) => Some("database"),
        Some(hiero_core::structurizr::workspace::Shape::Bucket) => Some("storage"),
        _ => None,
    };
    let kind = if entry.model_type == ModelType::Person {
        "actor"
    } else if entry.model_type == ModelType::Component || storage.is_some() {
        "component"
    } else {
        "application"
    };
    let mut map = Map::new();
    map.insert("kind".into(), json!(kind));
    map.insert(
        "label".into(),
        json!(context.fit(&entry.name, limits::NAME)),
    );
    if kind != "actor" {
        context.optional(
            &mut map,
            "description",
            entry.description.as_deref(),
            limits::SEQUENCE_DESCRIPTION,
        );
    }
    if let Some(storage) = storage {
        map.insert("componentType".into(), json!(storage));
    }
    // Sequence diagrams have yellow where C4 diagrams have orange.
    if let Some(color) = color {
        map.insert(
            "color".into(),
            json!(if color == "orange" { "yellow" } else { color }),
        );
    }
    map
}

/// The model elements a deployment view shows, besides people and systems.
pub(super) const fn is_deployed(model_type: ModelType) -> bool {
    matches!(
        model_type,
        ModelType::DeploymentNode
            | ModelType::InfrastructureNode
            | ModelType::SoftwareSystemInstance
            | ModelType::ContainerInstance
    )
}
