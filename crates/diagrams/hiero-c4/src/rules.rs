//! The C4 type's rules: the shape and type line each element shows, what's offered and how it's
//! laid out, and the diagram a system or container opens into. What files hold is in `fields`,
//! applying and checking an edit in `edits`, and what screen readers hear in `spoken`.

use hiero_core::c4::C4Shape;
use hiero_core::engine::{
    Created, DiagramSettings, DiagramType, El, Engine, Laid, MovableLabel, Placement,
};
use hiero_core::file_check::{DescriptionRule, Field};
use hiero_core::geometry::{GRID, Point, Rect, Size};
use hiero_core::layout::{find_free_position, placement_area};
use hiero_core::model::{DiagramTypeId, ElementId, KindInfo, NoColors};
use serde_json::{Map, Value};

use crate::file_rules;
use crate::model::{
    BoundaryType, C4, C4Arrow, C4Kind, C4Props, ContainerType, DESCRIPTION_MAX, ExtraShape, PALETTE,
};

mod edits;
mod fields;
mod spoken;

use edits::{apply_element, validate_arrow, validate_element};
pub use edits::{normalized_arrow, normalized_details};
use fields::{ARROW_FIELDS, DEPLOYMENT_NODE_FIELDS, file_fields, more_file_fields};
pub use spoken::arrow_title;
use spoken::{extra_details, kind_description};

/// How much smaller the canvas's elements are than Structurizr's, which are 450 by 300.
pub const STRUCTURIZR_SCALE: f64 = 0.55;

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

impl DiagramType for C4 {
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const EXTRA_FIELDS: &'static [Field] = DEPLOYMENT_NODE_FIELDS;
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
        file_fields(kind)
    }

    fn more_file_fields(kind: C4Kind, element: &Map<String, Value>) -> &'static [Field] {
        more_file_fields(kind, element)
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

    hiero_core::arrow_route_methods!(C4Arrow);

    hiero_core::arrow_label_position_methods!(C4Arrow);

    const HAS_PERSPECTIVES: bool = true;

    fn element_perspectives(props: &C4Props) -> &[hiero_core::perspectives::Perspective] {
        &props.details.perspectives
    }

    fn fades_without_perspective(kind: C4Kind) -> bool {
        kind != C4Kind::Boundary
    }

    /// Its caption, when it has a description or technology.
    fn movable_labels(arrow: &C4Arrow) -> Vec<MovableLabel> {
        let shown = [&arrow.description, &arrow.technology]
            .into_iter()
            .any(|t| t.as_deref().is_some_and(|t| !t.trim().is_empty()));
        MovableLabel::caption(shown)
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

    /// A free spot a grid step lower than usual, so a person's head shows above their box.
    fn preferred_position(eng: &Engine<Self>, kind: &'static KindInfo<C4Kind>) -> Option<Point> {
        let rects: Vec<Rect> = eng.layout().iter().map(|e| e.rect).collect();
        let area = placement_area(&rects);
        let lower = Rect {
            y: area.y + GRID,
            ..area
        };
        let size = Self::new_size_of(eng, kind);
        Some(find_free_position(&rects, size, lower))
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
        validate_arrow(arrow)
    }
}

#[cfg(test)]
pub(crate) mod tests;
