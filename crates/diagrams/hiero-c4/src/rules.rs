//! The C4 type's rules: what elements and relationships can hold, the shape and type line each
//! element shows, what screen readers hear about them, and how they're checked.

use hiero_core::arrow_path::ArrowRoute;
use hiero_core::c4::C4Shape;
use hiero_core::engine::{
    Created, DiagramSettings, DiagramType, El, Engine, LabelPart, Laid, MovableLabel, Placement,
    list_labels, validate_label, validate_length,
};
use hiero_core::file_check::{
    DescriptionRule, Field, FieldRule, LABEL_POSITION_FIELD, ROUTING_FIELD, SOURCE_ANCHOR_FIELD,
    TARGET_ANCHOR_FIELD, VERTICES_FIELD,
};
use hiero_core::geometry::Size;
use hiero_core::model::{DiagramTypeId, ElementId, KindInfo, NoColors};

use serde_json::{Map, Value};

use crate::file_rules;

/// How much smaller the canvas's elements are than Structurizr's, which are 450 by 300.
pub const STRUCTURIZR_SCALE: f64 = 0.55;
use crate::model::{
    ARROW_DESCRIPTION_MAX, ARROW_TECHNOLOGY_MAX, BoundaryType, C4, C4Arrow, C4Kind, C4Props, Color,
    ContainerType, DESCRIPTION_MAX, ExtraShape, MAX_INSTANCE_COUNT, ModelDetails, PALETTE,
    Perspective, TECHNOLOGY_MAX, TYPE_NAME_MAX,
};

const COLOR_FIELD: Field = Field {
    key: "color",
    rule: FieldRule::OneOf {
        values: &["green", "orange", "red"],
        default: Some("blue"),
    },
};

const TECHNOLOGY_FIELD: Field = Field {
    key: "technology",
    rule: FieldRule::Text {
        name: "Technology",
        max: TECHNOLOGY_MAX,
    },
};

const TYPE_NAME_FIELD: Field = Field {
    key: "typeName",
    rule: FieldRule::Text {
        name: "Type",
        max: TYPE_NAME_MAX,
    },
};

const CONTAINER_TYPE_FIELD: Field = Field {
    key: "containerType",
    rule: FieldRule::OneOf {
        values: &[
            "web-application",
            "static-content",
            "backend",
            "service",
            "queue",
            "topic",
            "store",
            "database",
        ],
        default: Some("default"),
    },
};

const BOUNDARY_TYPE_FIELD: Field = Field {
    key: "boundaryType",
    rule: FieldRule::OneOf {
        values: &["container", "group", "deployment-node", "enterprise"],
        default: Some("system"),
    },
};

/// A deployment node's boundary also names its technology and how many there are.
const DEPLOYMENT_NODE_FIELDS: &[Field] = &[
    TECHNOLOGY_FIELD,
    Field {
        key: "instanceCount",
        rule: FieldRule::CountOrRange {
            max: MAX_INSTANCE_COUNT,
        },
    },
];

/// Every element has a colour. People and systems can name their own type; containers have a
/// type that sets their shape, and a technology, as components do; boundaries say what
/// they're round.
const PERSON_FIELDS: &[Field] = &[COLOR_FIELD, TYPE_NAME_FIELD];
const CONTAINER_FIELDS: &[Field] = &[COLOR_FIELD, CONTAINER_TYPE_FIELD, TECHNOLOGY_FIELD];
const COMPONENT_FIELDS: &[Field] = &[COLOR_FIELD, TECHNOLOGY_FIELD];
const BOUNDARY_FIELDS: &[Field] = &[COLOR_FIELD, BOUNDARY_TYPE_FIELD];

const ARROW_FIELDS: &[Field] = &[
    Field {
        key: "description",
        rule: FieldRule::Text {
            name: "Description",
            max: ARROW_DESCRIPTION_MAX,
        },
    },
    Field {
        key: "technology",
        rule: FieldRule::Text {
            name: "Technology",
            max: ARROW_TECHNOLOGY_MAX,
        },
    },
    ROUTING_FIELD,
    VERTICES_FIELD,
    SOURCE_ANCHOR_FIELD,
    TARGET_ANCHOR_FIELD,
    LABEL_POSITION_FIELD,
];

/// Text as stored: trimmed, and unset when blank.
fn clean(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Model details as stored: their text trimmed, and blank text, tags, properties, and
/// perspective fields left out.
pub fn normalized_details(details: ModelDetails) -> ModelDetails {
    ModelDetails {
        model_id: clean(details.model_id),
        labels: details
            .labels
            .into_iter()
            .filter_map(|l| clean(Some(l)))
            .collect(),
        url: clean(details.url),
        properties: details
            .properties
            .into_iter()
            .filter_map(|(k, v)| Some((clean(Some(k))?, clean(Some(v))?)))
            .collect(),
        perspectives: details
            .perspectives
            .into_iter()
            .filter_map(|p| {
                Some(Perspective {
                    name: clean(Some(p.name))?,
                    description: clean(p.description),
                    value: clean(p.value),
                    url: clean(p.url),
                    ..p
                })
            })
            .collect(),
    }
}

/// A relationship as stored: its text trimmed and blank text left out.
pub fn normalized_arrow(arrow: C4Arrow) -> C4Arrow {
    C4Arrow {
        description: clean(arrow.description),
        technology: clean(arrow.technology),
        kind: arrow.kind,
        order: clean(arrow.order),
        routing: arrow.routing,
        vertices: arrow.vertices,
        source_anchor: arrow.source_anchor,
        target_anchor: arrow.target_anchor,
        // The middle is left out.
        label_position: arrow
            .label_position
            .map(|p| p.min(100))
            .filter(|p| *p != 50),
        details: normalized_details(arrow.details),
    }
}

/// The shape an element is drawn as: its own, when it has one and isn't a boundary, else its
/// kind's or its container type's.
pub fn shape_of(element: &El<C4>) -> C4Shape {
    if element.kind != C4Kind::Boundary
        && let Some(shape) = element.props.c4_shape
    {
        return match shape {
            ExtraShape::Box => C4Shape::Box,
            ExtraShape::Square => C4Shape::Square,
            ExtraShape::Person => C4Shape::Person,
            ExtraShape::Browser => C4Shape::Browser,
            ExtraShape::Folder => C4Shape::Folder,
            ExtraShape::Terminal => C4Shape::Terminal,
            ExtraShape::Bucket => C4Shape::Bucket,
            ExtraShape::Cylinder => C4Shape::Cylinder,
            ExtraShape::Pipe => C4Shape::Pipe,
            ExtraShape::Hexagon => C4Shape::Hexagon,
            ExtraShape::Component => C4Shape::Component,
            ExtraShape::Ellipse => C4Shape::Ellipse,
            ExtraShape::Circle => C4Shape::Circle,
            ExtraShape::Diamond => C4Shape::Diamond,
            ExtraShape::Robot => C4Shape::Robot,
            ExtraShape::Window => C4Shape::Window,
            ExtraShape::Shell => C4Shape::Shell,
            ExtraShape::MobilePortrait => C4Shape::MobilePortrait,
            ExtraShape::MobileLandscape => C4Shape::MobileLandscape,
        };
    }
    match element.kind {
        C4Kind::Person => C4Shape::Person,
        C4Kind::System | C4Kind::Element | C4Kind::InfrastructureNode => C4Shape::Box,
        C4Kind::Container => ContainerType::shape(element.props.container_type),
        C4Kind::Component => C4Shape::Component,
        C4Kind::Boundary => C4Shape::Boundary,
    }
}

/// The type line an element shows, such as "[Container: Java and Spring Boot]", "[Person]",
/// a person's or system's own type, such as "[Customer]", or a boundary's "[Container]".
pub fn type_line(element: &El<C4>) -> String {
    let props = &element.props;
    if let Some(own) = props
        .type_name
        .as_deref()
        .filter(|_| element.kind.has_custom_type())
    {
        return format!("[{own}]");
    }
    let deployment_node = is_deployment_node(element);
    let name = match element.kind {
        C4Kind::Person => "Person",
        C4Kind::System => "Software System",
        C4Kind::Container => "Container",
        C4Kind::Component => "Component",
        C4Kind::Element => "Element",
        C4Kind::InfrastructureNode => "Infrastructure Node",
        C4Kind::Boundary => BoundaryType::type_name(props.boundary_type),
    };
    // A group's shows no type.
    if name.is_empty() {
        return String::new();
    }
    let line = match props
        .technology
        .as_deref()
        .filter(|_| element.kind.has_technology() || deployment_node)
    {
        Some(technology) => format!("[{name}: {technology}]"),
        None => format!("[{name}]"),
    };
    // How many there are, such as "×3" or "×2-6", as Structurizr shows a deployment node's.
    match props
        .instance_count
        .filter(|c| deployment_node && !c.is_one())
    {
        Some(count) => format!("{line} ×{count}"),
        None => line,
    }
}

/// The number a dynamic diagram's next step takes: one after the highest whole number its
/// steps start with, such as 3 after "1", "2" and "2.1".
pub fn next_step(connections: &[hiero_core::engine::Conn<C4>]) -> u32 {
    connections
        .iter()
        .filter_map(|c| {
            let order = c.props.order.as_deref()?;
            let digits: String = order.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().ok()
        })
        .max()
        .unwrap_or(0)
        + 1
}

/// Whether `element` is a deployment node: a boundary round what's deployed on it.
pub fn is_deployment_node(element: &El<C4>) -> bool {
    element.kind == C4Kind::Boundary
        && element.props.boundary_type == Some(BoundaryType::DeploymentNode)
}

/// Such as "Container (Database, MySQL, red)" or "Boundary (Container)": what sets it apart.
fn kind_description(element: &Laid<C4>) -> String {
    let props = &element.el.props;
    let kind = element.el.kind;
    let details: Vec<String> = [
        (kind == C4Kind::Container && props.container_type.is_some())
            .then(|| ContainerType::label(props.container_type).to_owned()),
        (kind == C4Kind::Boundary).then(|| BoundaryType::label(props.boundary_type).to_owned()),
        props.type_name.clone().filter(|_| kind.has_custom_type()),
        props.technology.clone().filter(|_| kind.has_technology()),
        props.color.map(|c| Color::label(Some(c)).to_lowercase()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let label = element.info.label;
    if details.is_empty() {
        label.to_owned()
    } else {
        format!("{label} ({})", details.join(", "))
    }
}

/// Such as " described as Makes API requests to, using JSON/HTTPS".
fn saying(arrow: &C4Arrow) -> String {
    let mut out = String::new();
    if let Some(d) = &arrow.description {
        out.push_str(&format!(" described as {d}"));
    }
    if let Some(t) = &arrow.technology {
        out.push_str(&format!(", using {t}"));
    }
    out
}

/// Such as "To Database [MySQL protocol]: Reads from and writes to", for the list of an
/// element's relationships.
pub fn arrow_title(arrow: &C4Arrow, outgoing: bool, other: &str) -> String {
    let mut out = format!("{} {other}", if outgoing { "To" } else { "From" });
    if let Some(t) = &arrow.technology {
        out.push_str(&format!(" [{t}]"));
    }
    if let Some(d) = &arrow.description {
        out.push_str(&format!(": {d}"));
    }
    out
}

/// The element's relationships, and what a boundary is round, for screen readers.
fn extra_details(eng: &Engine<C4>, element: &Laid<C4>) -> Vec<String> {
    let label = |id: &ElementId| eng.label_of(id).unwrap_or_default().to_owned();
    let mut details: Vec<String> = eng
        .connections()
        .iter()
        .filter_map(|c| {
            if c.source_id == *element.id() {
                Some(format!(
                    "relationship to {}{}",
                    label(&c.target_id),
                    saying(&c.props)
                ))
            } else if c.target_id == *element.id() {
                Some(format!(
                    "relationship from {}{}",
                    label(&c.source_id),
                    saying(&c.props)
                ))
            } else {
                None
            }
        })
        .collect();
    if element.el.kind == C4Kind::Boundary {
        let held: Vec<String> = eng
            .elements()
            .iter()
            .filter(|e| e.parent_id.as_ref() == Some(element.id()))
            .map(|e| e.label.clone())
            .collect();
        if !held.is_empty() {
            details.push(format!("around {}", list_labels(&held)));
        }
    }
    details
}

/// The element's properties with only those its kind has, and its text trimmed.
fn kept(kind: C4Kind, props: C4Props) -> C4Props {
    let boundary_type = props.boundary_type.filter(|_| kind == C4Kind::Boundary);
    let deployment_node = boundary_type == Some(BoundaryType::DeploymentNode);
    C4Props {
        color: props.color,
        container_type: props.container_type.filter(|_| kind == C4Kind::Container),
        boundary_type,
        technology: clean(props.technology).filter(|_| kind.has_technology() || deployment_node),
        type_name: clean(props.type_name).filter(|_| kind.has_custom_type()),
        instance_count: props
            .instance_count
            .filter(|c| deployment_node && !c.is_one()),
        c4_shape: props.c4_shape.filter(|_| kind != C4Kind::Boundary),
        fill_color: clean(props.fill_color),
        stroke_color: clean(props.stroke_color),
        font_color: clean(props.font_color),
        border_style: props.border_style,
        opacity: props.opacity.filter(|o| *o < 100),
        icon: clean(props.icon),
        details: normalized_details(props.details),
    }
}

/// Applies an edited element, keeping only the properties its kind has, and saying when its
/// colour or type changed.
fn apply_element(
    eng: &mut Engine<C4>,
    id: &ElementId,
    mut with: El<C4>,
    parent_id: Option<ElementId>,
) {
    let Some(selected) = eng.laid(id).cloned() else {
        return;
    };
    let kind = selected.el.kind;
    with.props = kept(kind, with.props);
    let before = &selected.el.props;
    let set_to = if with.props.container_type != before.container_type {
        Some(ContainerType::label(with.props.container_type).to_lowercase())
    } else if with.props.boundary_type != before.boundary_type {
        Some(format!(
            "a {} boundary",
            BoundaryType::label(with.props.boundary_type).to_lowercase()
        ))
    } else if with.props.color != before.color {
        Some(Color::label(with.props.color).to_lowercase())
    } else {
        None
    };
    if let Some(what) = set_to {
        eng.announcement = format!("{} set to {what}.", with.label);
    }
    eng.apply_changes(id, with, parent_id);
}

/// What a diagram added for `element` starts as, where its kind says: for a system, a
/// container diagram with a boundary round the system; for a container, a component diagram
/// with a container boundary round the container. Each boundary is named after the element.
/// Other elements' diagrams start empty, with no sub type of their own.
pub fn sub_diagram(element: &El<C4>) -> Option<(&'static str, El<C4>)> {
    let (subtype, boundary_type) = match element.kind {
        C4Kind::System => ("container", None),
        C4Kind::Container => ("component", Some(BoundaryType::Container)),
        _ => return None,
    };
    let boundary = El::<C4> {
        id: ElementId::new_v4(),
        kind: C4Kind::Boundary,
        label: element.label.clone(),
        description: None,
        parent_id: None,
        sub_diagram_id: None,
        tags: Vec::new(),
        props: C4Props {
            boundary_type,
            ..C4Props::default()
        },
        width: None,
        height: None,
        x: SUB_DIAGRAM_BOUNDARY_AT,
        y: SUB_DIAGRAM_BOUNDARY_AT,
    };
    Some((subtype, boundary))
}

/// Where the boundary a sub diagram starts with sits: a grid square and more from the corner.
const SUB_DIAGRAM_BOUNDARY_AT: f64 = 40.0;

fn validate_element(element: &El<C4>) -> Result<(), String> {
    validate_label(&element.label)?;
    validate_length(
        "Description",
        element.description.as_deref().unwrap_or_default(),
        DESCRIPTION_MAX,
    )?;
    validate_length(
        "Technology",
        element.props.technology.as_deref().unwrap_or_default(),
        TECHNOLOGY_MAX,
    )?;
    validate_length(
        "Type",
        element.props.type_name.as_deref().unwrap_or_default(),
        TYPE_NAME_MAX,
    )
}

impl DiagramType for C4 {
    const ID: DiagramTypeId = DiagramTypeId::C4;
    type Kind = C4Kind;
    type Props = C4Props;
    type Arrow = C4Arrow;
    type Colors = NoColors;

    const ARROW_FIELDS: &'static [Field] = ARROW_FIELDS;
    const DESCRIPTION: DescriptionRule = DescriptionRule {
        max: DESCRIPTION_MAX,
        max_lines: None,
    };

    fn file_fields(kind: C4Kind) -> &'static [Field] {
        match kind {
            C4Kind::Person | C4Kind::System | C4Kind::Element => PERSON_FIELDS,
            C4Kind::Container => CONTAINER_FIELDS,
            C4Kind::Component | C4Kind::InfrastructureNode => COMPONENT_FIELDS,
            C4Kind::Boundary => BOUNDARY_FIELDS,
        }
    }

    fn more_file_fields(kind: C4Kind, element: &Map<String, Value>) -> &'static [Field] {
        let deployment_node = kind == C4Kind::Boundary
            && element.get("boundaryType").and_then(Value::as_str) == Some("deployment-node");
        if deployment_node {
            DEPLOYMENT_NODE_FIELDS
        } else {
            &[]
        }
    }

    const ELEMENT_CHECKED_KEYS: &'static [&'static str] = file_rules::ELEMENT_KEYS;
    const ARROW_CHECKED_KEYS: &'static [&'static str] = file_rules::ARROW_KEYS;

    fn check_file_element(
        kind: C4Kind,
        element: &Map<String, Value>,
        at: &str,
    ) -> Result<(), String> {
        file_rules::check_element(kind == C4Kind::Boundary, element, at)
    }

    fn check_file_arrow(
        arrow: &Map<String, Value>,
        subtype: Option<&str>,
        at: &str,
    ) -> Result<(), String> {
        file_rules::check_arrow(arrow, subtype, at)
    }

    fn check_file_diagram(diagram: &Map<String, Value>, elements: &[Value]) -> Result<(), String> {
        file_rules::check_diagram(diagram, elements)
    }

    /// A deployment diagram offers deployment nodes and infrastructure nodes, the systems and
    /// containers deployed on them, elements of kinds of their own, and groups, but not people,
    /// components, or system and container boundaries, which Structurizr's deployment views
    /// can't show. The others offer everything but deployment nodes and infrastructure nodes.
    fn palette_hidden(entry: &KindInfo<C4Kind>, settings: &DiagramSettings) -> bool {
        if !settings.is_subtype("deployment") {
            return entry.palette_hidden;
        }
        let boundary = BoundaryType::of_entry(entry);
        let offered = match entry.kind {
            C4Kind::System | C4Kind::Container | C4Kind::Element | C4Kind::InfrastructureNode => {
                true
            }
            C4Kind::Boundary => matches!(
                boundary,
                Some(BoundaryType::DeploymentNode | BoundaryType::Group)
            ),
            C4Kind::Person | C4Kind::Component => false,
        };
        !offered
    }

    /// On a deployment diagram, the group is the first boundary offered, so it heads them.
    fn palette_heading(
        entry: &KindInfo<C4Kind>,
        settings: &DiagramSettings,
    ) -> Option<&'static str> {
        if settings.is_subtype("deployment")
            && entry.kind == C4Kind::Boundary
            && BoundaryType::of_entry(entry) == Some(BoundaryType::Group)
        {
            return Some("Boundaries");
        }
        entry.palette_heading
    }

    const AUTO_ARRANGE: bool = true;

    /// People go first, so what uses a system sits above it.
    fn laid_out_first(element: &El<Self>) -> bool {
        element.kind == C4Kind::Person
    }

    /// The automatic layout of the diagram's Structurizr view, its gaps scaled from
    /// Structurizr's pixels to the canvas's.
    fn own_layout(
        settings: &DiagramSettings,
    ) -> Option<(
        hiero_core::auto_layout::LayoutDirection,
        Option<f64>,
        Option<f64>,
    )> {
        let layout = settings
            .fields
            .get("structurizrView")?
            .get("automaticLayout")?;
        let direction = hiero_core::auto_layout::LayoutDirection::parse(
            layout
                .get("rankDirection")
                .and_then(Value::as_str)
                .unwrap_or("TopBottom"),
        )?;
        let gap = |key: &str| {
            layout
                .get(key)
                .and_then(Value::as_f64)
                .map(|g| g * STRUCTURIZR_SCALE)
        };
        Some((direction, gap("rankSeparation"), gap("nodeSeparation")))
    }

    /// A dynamic diagram's steps can go the same way more than once, told apart by their
    /// order.
    fn repeated_arrows(subtype: Option<&str>) -> bool {
        subtype == Some("dynamic")
    }

    fn arrow_route(arrow: &C4Arrow) -> Option<ArrowRoute> {
        Some(ArrowRoute {
            routing: arrow.routing,
            vertices: arrow.vertices.clone(),
            source_anchor: arrow.source_anchor,
            target_anchor: arrow.target_anchor,
        })
    }

    fn with_arrow_route(arrow: &C4Arrow, route: ArrowRoute) -> C4Arrow {
        C4Arrow {
            routing: route.routing,
            vertices: route.vertices,
            source_anchor: route.source_anchor,
            target_anchor: route.target_anchor,
            ..arrow.clone()
        }
    }

    /// Its caption, when it has a description or technology.
    fn movable_labels(arrow: &C4Arrow) -> Vec<MovableLabel> {
        let shown = [&arrow.description, &arrow.technology]
            .into_iter()
            .any(|t| t.as_deref().is_some_and(|t| !t.trim().is_empty()));
        if shown {
            vec![MovableLabel {
                part: LabelPart::Label,
                name: "Label position",
                noun: "label",
                default: Some(50),
            }]
        } else {
            Vec::new()
        }
    }

    fn label_position(arrow: &C4Arrow, part: LabelPart) -> Option<u8> {
        (part == LabelPart::Label).then_some(arrow.label_position)?
    }

    fn with_label_position(arrow: &C4Arrow, part: LabelPart, position: Option<u8>) -> C4Arrow {
        match part {
            LabelPart::Label => C4Arrow {
                label_position: position,
                ..arrow.clone()
            },
            LabelPart::Transformation => arrow.clone(),
        }
    }

    fn normalized_arrow(arrow: C4Arrow) -> C4Arrow {
        normalized_arrow(arrow)
    }

    /// On a dynamic diagram, a new relationship is the next step, numbered after the last.
    fn new_arrow(eng: &Engine<Self>, _source: &ElementId, _target: &ElementId) -> C4Arrow {
        C4Arrow {
            order: eng
                .settings()
                .is_subtype("dynamic")
                .then(|| next_step(eng.connections()).to_string()),
            ..C4Arrow::default()
        }
    }

    fn palette() -> &'static [KindInfo<C4Kind>] {
        &PALETTE
    }

    /// A container from one of the palette's container types starts as that type, named
    /// after it, such as a Database.
    fn created(
        eng: &mut Engine<Self>,
        kind: &'static KindInfo<C4Kind>,
        placement: Placement,
    ) -> Created<Self> {
        let mut created = eng.base_created(kind, placement);
        if let Some(first) = created.added.first_mut() {
            first.props.container_type = ContainerType::of_entry(kind);
            first.props.boundary_type = BoundaryType::of_entry(kind);
        }
        created
    }

    /// A container's size comes from its type, such as a queue's lower cylinder, and a person's
    /// or robot's shape keeps its box as tall as its kind's.
    fn natural_size(
        element: &El<Self>,
        info: &'static KindInfo<C4Kind>,
        _measure: &dyn hiero_core::text::MeasureText,
    ) -> Size {
        crate::model::natural_size(
            element.kind,
            element.props.container_type,
            element.props.c4_shape,
            info.size(),
        )
    }

    fn kind_description(_eng: &Engine<Self>, element: &Laid<Self>) -> String {
        kind_description(element)
    }

    fn extra_details(eng: &Engine<Self>, element: &Laid<Self>) -> Vec<String> {
        extra_details(eng, element)
    }

    fn apply_element(
        eng: &mut Engine<Self>,
        id: &ElementId,
        with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        apply_element(eng, id, with, parent_id);
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_element(element)
    }

    fn validate_arrow(arrow: &C4Arrow) -> Result<(), String> {
        validate_length(
            "Description",
            arrow.description.as_deref().unwrap_or_default(),
            ARROW_DESCRIPTION_MAX,
        )?;
        validate_length(
            "Technology",
            arrow.technology.as_deref().unwrap_or_default(),
            ARROW_TECHNOLOGY_MAX,
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{QUEUE_SIZE, SERVICE_SIZE};
    use hiero_core::geometry::Point;
    use hiero_core::text::EstimateText;

    static ESTIMATE: EstimateText = EstimateText;

    pub(crate) fn engine() -> Engine<C4> {
        let mut n = 0;
        Engine::new(Vec::new(), Vec::new(), NoColors {})
            .with_measure(&ESTIMATE)
            .with_ids(move || {
                n += 1;
                format!("id{n}")
            })
    }

    fn id(s: &str) -> ElementId {
        s.into()
    }

    #[test]
    fn elements_move_in_half_grid_steps_and_keep_whole_grid_sizes() {
        use hiero_core::engine::{Corner, Dir};
        use hiero_core::geometry::Rect;
        let mut e = engine();
        e.add_at_free_position(C4Kind::System);
        let at = id("id1");
        e.replace(&at, |el| hiero_core::model::Element {
            x: 80.0,
            y: 80.0,
            ..el
        });
        e.arrow_key(&at, Dir::Right, false);
        e.arrow_key(&at, Dir::Down, false);
        let rect = |e: &Engine<_>| e.laid(&at).unwrap().rect;
        assert_eq!(rect(&e), Rect::new(90.0, 90.0, 240.0, 160.0));
        // Resized from either corner, it keeps whole grid sizes.
        e.resize_key(&at, Corner::BottomRight, Dir::Right, false);
        assert_eq!(rect(&e), Rect::new(90.0, 90.0, 240.0 + 20.0, 160.0));
        e.resize_key(&at, Corner::TopLeft, Dir::Left, false);
        assert_eq!(rect(&e), Rect::new(70.0, 90.0, 240.0 + 40.0, 160.0));
    }

    /// Applies `change` to element `of`, as its properties panel does.
    fn change(e: &mut Engine<C4>, of: &str, change: impl FnOnce(&mut El<C4>)) {
        let mut with = e.element(&id(of)).unwrap().clone();
        change(&mut with);
        e.select(&id(of));
        C4::apply_element(
            e,
            &id(of),
            with,
            e.element(&id(of)).unwrap().parent_id.clone(),
        );
    }

    #[test]
    fn a_systems_or_containers_diagram_starts_with_a_boundary_round_it() {
        let mut e = engine();
        e.add_at_free_position(C4Kind::System);
        e.add_entry_at_free_position(PALETTE.iter().find(|k| k.label == "Service").unwrap());
        e.add_at_free_position(C4Kind::Person);
        change(&mut e, "id1", |w| w.label = "Internet Banking".into());
        change(&mut e, "id2", |w| w.label = "Orders API".into());
        let el = |of: &str| e.element(&id(of)).unwrap().clone();
        let (subtype, boundary) = sub_diagram(&el("id1")).unwrap();
        assert_eq!(subtype, "container");
        assert_eq!(boundary.kind, C4Kind::Boundary);
        assert_eq!(boundary.label, "Internet Banking");
        assert_eq!(type_line(&boundary), "[Software System]");
        let (subtype, boundary) = sub_diagram(&el("id2")).unwrap();
        assert_eq!(subtype, "component");
        assert_eq!(boundary.label, "Orders API");
        assert_eq!(type_line(&boundary), "[Container]");
        assert!(sub_diagram(&el("id3")).is_none());
    }

    #[test]
    fn rehoming_moves_an_element_into_the_node_its_dropped_on() {
        use hiero_core::engine::Placement;
        let mut e = engine();
        e.add_at_free_position(C4Kind::Boundary);
        e.add_at_free_position(C4Kind::Boundary);
        e.add_at_free_position(C4Kind::Container);
        let place = |x: f64, y: f64, parent: Option<&str>| Placement {
            position: Point::new(x, y),
            parent_id: parent.map(id),
        };
        e.commit_move(&id("id1"), place(0.0, 0.0, None));
        e.commit_move(&id("id2"), place(800.0, 0.0, None));
        e.commit_move(&id("id3"), place(40.0, 60.0, Some("id1")));
        e.set_rehoming(true);
        let moved = |e: &Engine<C4>, x: f64, y: f64| {
            let laid = e.laid(&id("id3")).unwrap();
            e.move_placement(laid, Point::new(x, y)).parent_id
        };
        let own = e.laid(&id("id1")).unwrap().rect;
        let other = e.laid(&id("id2")).unwrap().rect;
        let size = e.laid(&id("id3")).unwrap().rect.size();
        // Its centre on the other node: it goes into it.
        let over = other.center();
        assert_eq!(
            moved(&e, over.x - size.width / 2.0, over.y - size.height / 2.0),
            Some(id("id2"))
        );
        // Partly out of its own, onto nothing: it stays in its own, which grows to hold it.
        assert_eq!(
            moved(&e, own.right() - size.width / 2.0, own.y + 60.0),
            Some(id("id1"))
        );
        // Clear of its own, onto nothing: it's in none.
        assert_eq!(moved(&e, own.right() + 20.0, own.y), None);
    }

    #[test]
    fn boundaries_take_no_arrows() {
        let mut e = engine();
        e.add_at_free_position(C4Kind::Person);
        e.add_at_free_position(C4Kind::System);
        e.add_at_free_position(C4Kind::Boundary);
        assert!(e.can_connect(&id("id1"), &id("id2")));
        assert!(e.can_connect(&id("id2"), &id("id1")));
        assert!(!e.can_connect(&id("id1"), &id("id3")));
        assert!(!e.can_connect(&id("id3"), &id("id1")));
    }

    #[test]
    fn the_palette_offers_container_then_each_kind_of_container() {
        let labels: Vec<&str> = PALETTE.iter().map(KindInfo::entry_label).collect();
        assert_eq!(
            labels,
            [
                "Person",
                "System",
                "Container",
                "Component",
                "Element",
                "System",
                "Container",
                "Group",
                "Website",
                "Static Content",
                "Backend",
                "Service",
                "Queue",
                "Topic",
                "Store",
                "Database",
                "Deployment Node",
                "Infrastructure Node"
            ]
        );
        // Only a deployment diagram offers the last two, after the rest, so theirs keep their
        // shortcuts.
        let hidden: Vec<&str> = PALETTE
            .iter()
            .filter(|k| k.palette_hidden)
            .map(KindInfo::entry_label)
            .collect();
        assert_eq!(hidden, ["Deployment Node", "Infrastructure Node"]);
        // The boundaries, the kinds of container, and the deployment's each come under a
        // heading of their own.
        let headings: Vec<(&str, &str)> = PALETTE
            .iter()
            .filter_map(|k| Some((k.palette_heading?, k.entry_label())))
            .collect();
        assert_eq!(
            headings,
            [
                ("Boundaries", "System"),
                ("Containers", "Website"),
                ("Deployment", "Deployment Node")
            ]
        );
        // The kinds themselves are seven, a boundary still called one.
        let kinds: Vec<(C4Kind, &str)> = C4::kinds().iter().map(|k| (k.kind, k.label)).collect();
        assert_eq!(
            kinds,
            [
                (C4Kind::Person, "Person"),
                (C4Kind::System, "System"),
                (C4Kind::Container, "Container"),
                (C4Kind::Component, "Component"),
                (C4Kind::Element, "Element"),
                (C4Kind::Boundary, "Boundary"),
                (C4Kind::InfrastructureNode, "Infrastructure Node")
            ]
        );
        // Each boundary entry adds a boundary of its type, named after it.
        let mut b = engine();
        let boundary = |label: &str| {
            PALETTE
                .iter()
                .find(|k| k.kind == C4Kind::Boundary && k.entry_label() == label)
                .unwrap()
        };
        b.add_entry_at_free_position(boundary("System"));
        b.add_entry_at_free_position(boundary("Container"));
        let made = |of: &str| b.element(&id(of)).unwrap().clone();
        assert_eq!(
            (made("id1").label.as_str(), made("id1").props.boundary_type),
            ("System", None)
        );
        assert_eq!(
            (made("id2").label.as_str(), made("id2").props.boundary_type),
            ("Container", Some(BoundaryType::Container))
        );
        assert_eq!(type_line(&made("id2")), "[Container]");
        let laid = b.laid(&id("id2")).unwrap().clone();
        assert_eq!(C4::kind_description(&b, &laid), "Boundary (Container)");
        // Each container entry adds a container of its type, named after it; the generic one,
        // a plain box. Its type can be changed afterwards.
        let mut e = engine();
        let entry = |label: &str| {
            PALETTE
                .iter()
                .find(|k| k.kind == C4Kind::Container && k.entry_label() == label)
                .unwrap()
        };
        e.add_entry_at_free_position(entry("Database"));
        e.palette_drop_entry(entry("Queue"), Point::new(800.0, 600.0));
        e.add_entry_at_free_position(entry("Container"));
        let el = |e: &Engine<C4>, of: &str| e.element(&id(of)).unwrap().clone();
        assert_eq!(
            el(&e, "id1").props.container_type,
            Some(ContainerType::Database)
        );
        assert_eq!(el(&e, "id1").label, "Database");
        assert_eq!(el(&e, "id1").kind, C4Kind::Container);
        assert_eq!(
            el(&e, "id2").props.container_type,
            Some(ContainerType::Queue)
        );
        assert_eq!(e.laid(&id("id2")).unwrap().rect.size(), QUEUE_SIZE);
        assert_eq!(el(&e, "id3").props.container_type, None);
        assert_eq!(el(&e, "id3").label, "Container");
        let laid = e.laid(&id("id1")).unwrap().clone();
        assert_eq!(C4::kind_description(&e, &laid), "Container (Database)");
        change(&mut e, "id1", |w| {
            w.props.container_type = Some(ContainerType::Store);
        });
        assert_eq!(
            el(&e, "id1").props.container_type,
            Some(ContainerType::Store)
        );
    }

    #[test]
    fn whatever_is_drawn_as_a_person_or_robot_is_a_persons_size_on_the_grid() {
        use crate::model::{CONTAINER_SIZE, PERSON_SIZE, SYSTEM_SIZE};
        let mut e = engine();
        e.add_at_free_position(C4Kind::Person);
        e.add_at_free_position(C4Kind::System);
        e.add_at_free_position(C4Kind::Container);
        let size = |e: &Engine<C4>, of: &str| e.laid(&id(of)).unwrap().rect.size();
        // A person's box is as large as a system's or a container's: its circle stands on top.
        assert_eq!(size(&e, "id1"), PERSON_SIZE);
        assert_eq!(PERSON_SIZE, SYSTEM_SIZE);
        assert_eq!(PERSON_SIZE, CONTAINER_SIZE);
        change(&mut e, "id2", |w| {
            w.props.c4_shape = Some(ExtraShape::Person);
        });
        assert_eq!(size(&e, "id2"), PERSON_SIZE);
        // Even a service, whose hexagon is narrower, is a person's size drawn as a robot.
        change(&mut e, "id3", |w| {
            w.props.container_type = Some(ContainerType::Service);
            w.props.c4_shape = Some(ExtraShape::Robot);
        });
        assert_eq!(size(&e, "id3"), PERSON_SIZE);
        change(&mut e, "id1", |w| {
            w.props.c4_shape = Some(ExtraShape::Robot);
        });
        assert_eq!(size(&e, "id1"), PERSON_SIZE);
    }

    #[test]
    fn a_containers_type_sets_its_shape_size_and_reading() {
        let mut e = engine();
        e.add_at_free_position(C4Kind::Container);
        let el = |e: &Engine<C4>| e.element(&id("id1")).unwrap().clone();
        assert_eq!(shape_of(&el(&e)), C4Shape::Box);
        assert_eq!(type_line(&el(&e)), "[Container]");
        change(&mut e, "id1", |w| {
            w.props.container_type = Some(ContainerType::Queue);
            w.props.technology = Some(" Kafka ".into());
            w.props.type_name = Some("Bus".into());
        });
        assert_eq!(e.announcement, "Container set to queue.");
        assert_eq!(shape_of(&el(&e)), C4Shape::Pipe);
        assert_eq!(type_line(&el(&e)), "[Container: Kafka]");
        // A container can't rename its type.
        assert_eq!(el(&e).props.type_name, None);
        assert_eq!(e.laid(&id("id1")).unwrap().rect.size(), QUEUE_SIZE);
        change(&mut e, "id1", |w| {
            w.props.container_type = Some(ContainerType::Service);
        });
        assert_eq!(e.laid(&id("id1")).unwrap().rect.size(), SERVICE_SIZE);
        change(&mut e, "id1", |w| w.props.color = Some(Color::Red));
        let laid = e.laid(&id("id1")).unwrap().clone();
        assert_eq!(
            C4::kind_description(&e, &laid),
            "Container (Service, Kafka, red)"
        );
    }

    #[test]
    fn boundaries_are_round_a_system_or_a_container_and_nest() {
        let mut e = engine();
        e.palette_drop(C4Kind::Boundary, Point::new(600.0, 400.0));
        e.palette_drop(C4Kind::Boundary, Point::new(500.0, 350.0));
        assert_eq!(e.element(&id("id2")).unwrap().parent_id, Some(id("id1")));
        change(&mut e, "id2", |w| {
            w.props.boundary_type = Some(BoundaryType::Container);
        });
        assert_eq!(e.announcement, "System set to a container boundary.");
        assert_eq!(
            type_line(e.element(&id("id1")).unwrap()),
            "[Software System]"
        );
        assert_eq!(type_line(e.element(&id("id2")).unwrap()), "[Container]");
        e.palette_drop(C4Kind::Component, Point::new(400.0, 300.0));
        assert_eq!(e.element(&id("id3")).unwrap().parent_id, Some(id("id2")));
        let outer = e.laid(&id("id1")).unwrap().clone();
        assert!(e.accessible_label(&outer).contains("around System"));
        // The outer boundary can't be put inside the one it holds: it stays where it is.
        e.select(&id("id1"));
        assert!(e.parent_options().is_empty());
        let with = e.element(&id("id1")).unwrap().clone();
        C4::apply_element(&mut e, &id("id1"), with, Some(id("id2")));
        assert_eq!(e.element(&id("id1")).unwrap().parent_id, None);
        assert_eq!(e.element(&id("id2")).unwrap().parent_id, Some(id("id1")));
    }

    #[test]
    fn people_and_systems_can_name_their_own_type() {
        let mut e = engine();
        e.add_at_free_position(C4Kind::Person);
        e.add_at_free_position(C4Kind::System);
        let type_of = |e: &Engine<C4>, of: &str| type_line(e.element(&id(of)).unwrap());
        assert_eq!(type_of(&e, "id1"), "[Person]");
        assert_eq!(type_of(&e, "id2"), "[Software System]");
        change(&mut e, "id1", |w| {
            w.props.type_name = Some(" Customer ".into());
        });
        change(&mut e, "id2", |w| {
            w.props.type_name = Some("External System".into());
            w.props.technology = Some("Java".into());
        });
        assert_eq!(type_of(&e, "id1"), "[Customer]");
        assert_eq!(type_of(&e, "id2"), "[External System]");
        // A system has no technology.
        assert_eq!(e.element(&id("id2")).unwrap().props.technology, None);
        change(&mut e, "id1", |w| w.props.type_name = Some("  ".into()));
        assert_eq!(type_of(&e, "id1"), "[Person]");
        let mut long = e.element(&id("id2")).unwrap().clone();
        long.props.type_name = Some("x".repeat(41));
        assert_eq!(
            C4::validate_element(&long).unwrap_err(),
            "Type must be 40 characters or fewer."
        );
    }

    #[test]
    fn relationships_are_trimmed_and_described() {
        let arrow = normalized_arrow(C4Arrow {
            description: Some(" Uses ".into()),
            technology: Some(" ".into()),
            ..C4Arrow::default()
        });
        assert_eq!(arrow.description.as_deref(), Some("Uses"));
        assert_eq!(arrow.technology, None);
        assert_eq!(
            arrow_title(
                &C4Arrow {
                    description: Some("Reads from".into()),
                    technology: Some("SQL".into()),
                    ..C4Arrow::default()
                },
                true,
                "Database"
            ),
            "To Database [SQL]: Reads from"
        );
        let long = C4Arrow {
            description: Some("x".repeat(151)),
            ..C4Arrow::default()
        };
        assert!(C4::validate_arrow(&long).is_err());
    }

    #[test]
    fn arrows_are_called_relationships() {
        let mut e = engine();
        e.add_at_free_position(C4Kind::Person);
        e.add_at_free_position(C4Kind::System);
        change(&mut e, "id1", |w| w.label = "Customer".into());
        change(&mut e, "id2", |w| w.label = "Banking".into());
        e.add_connection(&id("id1"), &id("id2")).unwrap();
        assert_eq!(
            e.announcement,
            "Relationship from Customer to Banking added."
        );
    }
}
