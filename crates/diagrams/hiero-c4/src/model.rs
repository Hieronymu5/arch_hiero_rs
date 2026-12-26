//! The C4 diagram type, its kinds of element, and the properties elements and arrows have.
//!
//! One type covers the C4 model's diagrams: which of them a diagram is, its sub type, only
//! names it. They offer seven kinds of element: a person, a system, a container (whose type,
//! such as a website or a database, sets its shape), a component, an element of a kind of its
//! own, such as a policy, a boundary (round a system, a container, a group, or a deployment
//! node), and, on a deployment diagram, an infrastructure node, such as a load balancer. A
//! boundary round an enterprise only comes from Structurizr workspaces.
//!
//! Elements and relationships can also carry what a Structurizr model has about them (see
//! [`ModelDetails`]), and an element its own look: a shape, colours, a border, opacity, and an
//! icon.

use std::collections::BTreeMap;

use hiero_core::arrow_path::{ConnectionAnchor, Routing};
use hiero_core::c4::{BOUNDARY_FOOTER, C4Shape};
use hiero_core::count::InstanceCount;
use hiero_core::geometry::{Point, Size};
use hiero_core::model::{ContainerLook, KindInfo, Resizable};
use hiero_core::palette::{BLUE, FillColors, GREEN, ORANGE, RED};
use serde::{Deserialize, Serialize};

/// The C4 diagram type.
pub struct C4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum C4Kind {
    /// A user, actor, role, or persona.
    Person,
    /// A software system.
    System,
    /// An application or data store inside a system: its type sets its shape.
    Container,
    /// A part of a container.
    Component,
    /// A line round what a system, a container, a group, or a deployment node holds.
    Boundary,
    /// An element of a kind of its own, such as a policy: Structurizr's custom element.
    Element,
    /// Infrastructure on a deployment diagram, such as a load balancer or a firewall.
    InfrastructureNode,
}

impl C4Kind {
    /// Whether its type can be named, in place of the usual "Person" or "Software System",
    /// such as a "Customer" or an "External System".
    pub const fn has_custom_type(self) -> bool {
        matches!(self, Self::Person | Self::System | Self::Element)
    }

    /// Whether it names the technology it's built with.
    pub const fn has_technology(self) -> bool {
        matches!(
            self,
            Self::Container | Self::Component | Self::InfrastructureNode
        )
    }
}

/// What a container is, which sets its shape. Unset means a plain box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContainerType {
    /// A web application or other UI: a browser window.
    WebApplication,
    /// Files served as they are: a folder.
    StaticContent,
    /// A server-side application: a box with a prompt.
    Backend,
    /// A microservice, or another service that owns one capability: a hexagon.
    Service,
    /// A message queue, which one consumer takes each message from: a cylinder on its side.
    Queue,
    /// A topic, which every subscriber gets each message from: a cylinder on its side.
    Topic,
    /// A store of files, such as an S3 bucket: a bucket.
    Store,
    /// A database: a cylinder.
    Database,
}

impl ContainerType {
    /// Every choice, the plain box first, in the order offered.
    pub const CHOICES: [Option<Self>; 9] = [
        None,
        Some(Self::WebApplication),
        Some(Self::StaticContent),
        Some(Self::Backend),
        Some(Self::Service),
        Some(Self::Queue),
        Some(Self::Topic),
        Some(Self::Store),
        Some(Self::Database),
    ];

    pub const fn label(container_type: Option<Self>) -> &'static str {
        match container_type {
            None => "Default",
            Some(Self::WebApplication) => "Website",
            Some(Self::StaticContent) => "Static Content",
            Some(Self::Backend) => "Backend",
            Some(Self::Service) => "Service",
            Some(Self::Queue) => "Queue",
            Some(Self::Topic) => "Topic",
            Some(Self::Store) => "Store",
            Some(Self::Database) => "Database",
        }
    }

    pub const fn shape(container_type: Option<Self>) -> C4Shape {
        match container_type {
            None => C4Shape::Box,
            Some(Self::WebApplication) => C4Shape::Browser,
            Some(Self::StaticContent) => C4Shape::Folder,
            Some(Self::Backend) => C4Shape::Terminal,
            Some(Self::Service) => C4Shape::Hexagon,
            Some(Self::Queue | Self::Topic) => C4Shape::Pipe,
            Some(Self::Store) => C4Shape::Bucket,
            Some(Self::Database) => C4Shape::Cylinder,
        }
    }

    /// The type a container added from the palette entry `entry` starts as: the one the entry
    /// is named after, or none for the generic Container.
    pub fn of_entry(entry: &KindInfo<C4Kind>) -> Option<Self> {
        if entry.kind != C4Kind::Container {
            return None;
        }
        Self::CHOICES
            .into_iter()
            .flatten()
            .find(|t| Self::label(Some(*t)) == entry.label)
    }

    /// The size a container of this type takes until it's resized.
    pub const fn size(container_type: Option<Self>) -> Size {
        match container_type {
            Some(Self::Service) => SERVICE_SIZE,
            Some(Self::Queue | Self::Topic) => QUEUE_SIZE,
            _ => CONTAINER_SIZE,
        }
    }
}

/// What a boundary is round. Unset means a software system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BoundaryType {
    Container,
    /// A group of elements, which shows no type.
    Group,
    /// A deployment node, such as a server or a cloud region, with a technology and a count.
    DeploymentNode,
    /// An enterprise: only from Structurizr workspaces, so it isn't offered.
    Enterprise,
}

impl BoundaryType {
    /// Every choice offered, a system first. An enterprise only comes from Structurizr.
    pub const CHOICES: [Option<Self>; 4] = [
        None,
        Some(Self::Container),
        Some(Self::Group),
        Some(Self::DeploymentNode),
    ];

    pub const fn label(boundary_type: Option<Self>) -> &'static str {
        match boundary_type {
            None => "System",
            Some(Self::Container) => "Container",
            Some(Self::Group) => "Group",
            Some(Self::DeploymentNode) => "Deployment node",
            Some(Self::Enterprise) => "Enterprise",
        }
    }

    /// The type a boundary added from the palette entry `entry` starts as: the one the entry
    /// is named after.
    pub fn of_entry(entry: &KindInfo<C4Kind>) -> Option<Self> {
        if entry.kind != C4Kind::Boundary {
            return None;
        }
        Self::CHOICES
            .into_iter()
            .find(|t| Self::label(*t).eq_ignore_ascii_case(entry.entry_label()))
            .flatten()
    }

    /// The C4 type shown in square brackets in its corner.
    pub const fn type_name(boundary_type: Option<Self>) -> &'static str {
        match boundary_type {
            None => "Software System",
            Some(Self::Container) => "Container",
            Some(Self::Group) => "",
            Some(Self::DeploymentNode) => "Deployment Node",
            Some(Self::Enterprise) => "Enterprise",
        }
    }
}

/// A shape an element can have of its own, whatever its kind's or container type's, as
/// Structurizr's 19: a box with round corners or square ones (`Square`, Structurizr's Box), a
/// person, a browser, a folder, a terminal, a bucket, a cylinder, a pipe, a hexagon, a
/// component, an ellipse, a circle, a diamond, a robot, a window, a shell, and a mobile device,
/// upright or on its side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExtraShape {
    Box,
    Square,
    Person,
    Browser,
    Folder,
    Terminal,
    Bucket,
    Cylinder,
    Pipe,
    Hexagon,
    Component,
    Ellipse,
    Circle,
    Diamond,
    Robot,
    Window,
    Shell,
    MobilePortrait,
    MobileLandscape,
}

impl ExtraShape {
    /// Every shape, with its label, in the order offered.
    pub const ALL: [(Self, &'static str); 19] = [
        (Self::Box, "Rounded box"),
        (Self::Square, "Box"),
        (Self::Person, "Person"),
        (Self::Browser, "Web browser"),
        (Self::Folder, "Folder"),
        (Self::Terminal, "Terminal"),
        (Self::Bucket, "Bucket"),
        (Self::Cylinder, "Cylinder"),
        (Self::Pipe, "Pipe"),
        (Self::Hexagon, "Hexagon"),
        (Self::Component, "Component"),
        (Self::Ellipse, "Ellipse"),
        (Self::Circle, "Circle"),
        (Self::Diamond, "Diamond"),
        (Self::Robot, "Robot"),
        (Self::Window, "Window"),
        (Self::Shell, "Shell"),
        (Self::MobilePortrait, "Mobile device"),
        (Self::MobileLandscape, "Mobile device on its side"),
    ];

    /// The size an element in this shape starts at, when it needs other proportions than its
    /// kind's, such as a phone's, which is tall.
    pub const fn size(self) -> Option<Size> {
        match self {
            Self::Circle => Some(Size::new(180.0, 180.0)),
            Self::MobilePortrait => Some(Size::new(160.0, 260.0)),
            Self::MobileLandscape => Some(Size::new(280.0, 160.0)),
            _ => None,
        }
    }
}

/// The size an element starts at, until it's resized: its own shape's, when that has a size of
/// its own, else a person's for anything drawn as a person or a robot, else its container type's
/// for a container, else `kind_size`, its kind's.
pub fn natural_size(
    kind: C4Kind,
    container_type: Option<ContainerType>,
    shape: Option<ExtraShape>,
    kind_size: Size,
) -> Size {
    let shape = shape.filter(|_| kind != C4Kind::Boundary);
    if let Some(size) = shape.and_then(ExtraShape::size) {
        return size;
    }
    // A person's or robot's box is a person's, whatever it is, its circle standing on its top.
    if matches!(shape, Some(ExtraShape::Person | ExtraShape::Robot)) {
        return PERSON_SIZE;
    }
    if kind == C4Kind::Container {
        ContainerType::size(container_type)
    } else {
        kind_size
    }
}

/// How an element's border is drawn, other than solid, which unset means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BorderStyle {
    Dashed,
    Dotted,
}

/// A view of an element or relationship from one angle, such as "Security", as Structurizr
/// has: a description, a value such as "High", and a URL. Its name is unique among its
/// element's or relationship's. The same as a workspace's, so a C4 Model's forms share the C4
/// type's.
pub use hiero_core::perspectives::Perspective;

/// What an element or relationship can carry from a Structurizr model besides what's drawn:
/// which model item it is, and that item's tags, link, properties, and perspectives. Each is
/// left out when there's none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDetails {
    /// The model element or relationship it is, the same on every diagram it's on: a DSL
    /// identifier or canonical name, such as "voyago.booking".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    /// Structurizr's tags, such as "Database", each once, without commas. Unlike the
    /// diagram's tags, they classify and style what they're on, and don't hide it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// A link to more about it: http or https.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Name and value pairs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub perspectives: Vec<Perspective>,
}

/// What a relationship is, other than a call, which unset means: asynchronous, as Structurizr's
/// interaction style, drawn dotted; or on a dynamic diagram, the answer to an earlier step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RelationshipKind {
    Async,
    Return,
}

/// An element's colour other than blue, which unset means. The C4 model's usual choice is blue
/// for the software system in scope and what's in it, orange for the organisation's other
/// systems, and red for systems outside it; green is free for anything else to set apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Color {
    Green,
    Orange,
    Red,
}

impl Color {
    /// Every choice, blue first, in the order offered.
    pub const CHOICES: [Option<Self>; 4] =
        [None, Some(Self::Green), Some(Self::Orange), Some(Self::Red)];

    pub const fn label(color: Option<Self>) -> &'static str {
        match color {
            None => "Blue",
            Some(Self::Green) => "Green",
            Some(Self::Orange) => "Orange",
            Some(Self::Red) => "Red",
        }
    }

    /// The fill and border an element of `color` is drawn in.
    pub const fn colors(color: Option<Self>) -> FillColors {
        match color {
            None => BLUE,
            Some(Self::Green) => GREEN,
            Some(Self::Orange) => ORANGE,
            Some(Self::Red) => RED,
        }
    }
}

/// What a C4 element can have beyond the common fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct C4Props {
    /// Unset means blue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// A container's type, which sets its shape: unset is a plain box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_type: Option<ContainerType>,
    /// What a boundary is round: unset is a software system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boundary_type: Option<BoundaryType>,
    /// What a container or component is built with, such as "Java and Spring Boot".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<String>,
    /// A person's or system's type, shown in square brackets in place of the usual "Person"
    /// or "Software System".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
    /// How many of a deployment node there are, such as 3 or "2-6". Unset means one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_count: Option<InstanceCount>,
    /// Its shape, for the shapes no kind or container type has, such as a robot. Unset means
    /// its kind's, or its container type's. A boundary has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c4_shape: Option<ExtraShape>,
    /// Its own fill, border, and text colours, as `#rrggbb`, in place of its colour's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_color: Option<String>,
    /// Unset means solid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_style: Option<BorderStyle>,
    /// How opaque it is, from 0 to 99 percent. Unset means 100: not see-through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u8>,
    /// An icon, as a Base64 image data URI, drawn at the top of its text, or in a boundary's
    /// top-left corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(flatten)]
    pub details: ModelDetails,
}

/// A relationship: what one element does with another, and how.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct C4Arrow {
    /// Such as "Makes API requests to", shown on the middle of the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Such as "JSON/HTTPS", shown in square brackets under the description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<String>,
    /// Unset means a call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<RelationshipKind>,
    /// Where a dynamic diagram's step comes in its sequence, such as "1" or "2.1": shown before
    /// its description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    /// How the arrow's line is shaped. Unset means straight.
    #[serde(default, skip_serializing_if = "Routing::is_straight")]
    pub routing: Routing,
    /// The corners the line passes through, set by hand, in canvas pixels, from its start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vertices: Vec<Point>,
    /// Where its start was moved to on its element's border. Unset means where it's routed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_anchor: Option<ConnectionAnchor>,
    /// Where its end was moved to on its element's border. Unset means where it's routed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_anchor: Option<ConnectionAnchor>,
    /// How far along the line its caption has been moved, from 0 at its start to 100 at its
    /// end. Unset means the middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_position: Option<u8>,
    #[serde(flatten)]
    pub details: ModelDetails,
}

/// The longest element description, technology, and relationship description and technology.
pub const DESCRIPTION_MAX: usize = 500;
pub const TECHNOLOGY_MAX: usize = 60;
/// The longest type in place of a person's or system's usual one.
pub const TYPE_NAME_MAX: usize = 40;
pub const ARROW_DESCRIPTION_MAX: usize = 150;
pub const ARROW_TECHNOLOGY_MAX: usize = 60;

/// A person's box, as large as the other elements', on the grid: their text, under the circle
/// centred on its top edge, which stands half above it and holds their figure.
pub const PERSON_SIZE: Size = Size::new(240.0, 160.0);
pub const SYSTEM_SIZE: Size = Size::new(240.0, 160.0);
pub const CONTAINER_SIZE: Size = Size::new(240.0, 160.0);
pub const COMPONENT_SIZE: Size = Size::new(240.0, 160.0);
/// A service's hexagon is narrower than the other containers' boxes.
pub const SERVICE_SIZE: Size = Size::new(200.0, 160.0);
/// A queue's or topic's cylinder lies on its side, so it's lower than the other containers.
pub const QUEUE_SIZE: Size = Size::new(240.0, 120.0);
pub const BOUNDARY_SIZE: Size = Size::new(600.0, 400.0);

/// The drawing order of elements not in a boundary: boundaries at the back.
const BOUNDARIES: i32 = 0;
const ELEMENTS: i32 = 1;

use C4Kind as K;

/// Everything but a boundary takes arrows.
const TARGETS: &[C4Kind] = &[
    K::Person,
    K::System,
    K::Container,
    K::Component,
    K::Element,
    K::InfrastructureNode,
];

const fn element(kind: C4Kind, label: &'static str, size: Size) -> KindInfo<C4Kind> {
    KindInfo {
        has_description: true,
        connects_to: TARGETS,
        layer: ELEMENTS,
        resizable: Resizable::Both,
        size: Some(size),
        ..KindInfo::new(kind, label)
    }
}

/// The elements offered in a C4 diagram's palette.
/// A boundary entry, named in the palette after its boundary type, such as "System", which a
/// new boundary from it starts as (see `BoundaryType::of_entry`).
const fn boundary(boundary_type: Option<BoundaryType>) -> KindInfo<C4Kind> {
    KindInfo {
        has_description: true,
        // Anything, other boundaries too, such as a container's inside its system's.
        can_contain: &[
            K::Person,
            K::System,
            K::Container,
            K::Component,
            K::Element,
            K::InfrastructureNode,
            K::Boundary,
        ],
        container_look: ContainerLook::Region,
        header: Some(20.0),
        footer: Some(BOUNDARY_FOOTER),
        layer: BOUNDARIES,
        size: Some(BOUNDARY_SIZE),
        palette_label: Some(BoundaryType::label(boundary_type)),
        ..KindInfo::new(K::Boundary, "Boundary")
    }
}

/// A container entry: the generic box, then one for each container type, which a new container
/// from it starts as (see `ContainerType::of_entry`). Its type can be changed afterwards.
const fn container(container_type: Option<ContainerType>) -> KindInfo<C4Kind> {
    element(
        K::Container,
        if container_type.is_none() {
            "Container"
        } else {
            ContainerType::label(container_type)
        },
        ContainerType::size(container_type),
    )
}

/// The elements offered in a C4 diagram's palette: Person, System, Container, Component, and
/// Element, then the boundaries and the kinds of container, each under a heading, and last
/// those only a deployment diagram offers, hidden here.
pub static PALETTE: [KindInfo<C4Kind>; 18] = [
    element(K::Person, "Person", PERSON_SIZE),
    element(K::System, "System", SYSTEM_SIZE),
    container(None),
    element(K::Component, "Component", COMPONENT_SIZE),
    // An element of a kind of its own, such as a policy: Structurizr's custom element.
    element(K::Element, "Element", SYSTEM_SIZE),
    // A boundary round a system, then one round a container, and a group, under a heading of
    // their own.
    KindInfo {
        palette_heading: Some("Boundaries"),
        ..boundary(None)
    },
    boundary(Some(BoundaryType::Container)),
    boundary(Some(BoundaryType::Group)),
    // The kinds of container, under a heading of their own.
    KindInfo {
        palette_heading: Some("Containers"),
        ..container(Some(ContainerType::WebApplication))
    },
    container(Some(ContainerType::StaticContent)),
    container(Some(ContainerType::Backend)),
    container(Some(ContainerType::Service)),
    container(Some(ContainerType::Queue)),
    container(Some(ContainerType::Topic)),
    container(Some(ContainerType::Store)),
    container(Some(ContainerType::Database)),
    // Only on deployment diagrams, after the rest, so theirs keep their shortcuts.
    KindInfo {
        palette_heading: Some("Deployment"),
        palette_label: Some("Deployment Node"),
        palette_hidden: true,
        ..boundary(Some(BoundaryType::DeploymentNode))
    },
    KindInfo {
        palette_hidden: true,
        ..element(K::InfrastructureNode, "Infrastructure Node", SYSTEM_SIZE)
    },
];

/// The most of a deployment node there can be.
pub const MAX_INSTANCE_COUNT: u32 = 9999;

/// What agents can put in an element's and an arrow's `props`.
pub const PROPS_DOC: &str = concat!(
    "A C4 diagram's subtype (\"context\", \"container\", \"component\", \"landscape\", \"deployment\", or \"dynamic\"; omit for context) names its level. ",
    "Kinds: person, system, container, component, element (a kind of its own, such as a policy), boundary, and infrastructure-node (on deployment diagrams: a load balancer, a firewall). ",
    "Element props: every element {color: \"green\" | \"orange\" | \"red\"; omit for blue. ",
    "By C4's custom, blue is the software system in scope and what's in it, orange another of the organisation's own systems, and red a system outside it. ",
    "a boundary's line is drawn in it} and a description (≤ 500). ",
    "person, system, and element {typeName (≤ 40), shown in square brackets in place of [Person], [Software System], or [Element], e.g. ",
    "\"Customer\"; omit for the usual type}. ",
    "container {containerType: \"web-application\" (a browser window) | \"static-content\" (a folder) | \"backend\" (a box with a prompt) | \"service\" (a hexagon, 200 × 160: a microservice) | \"queue\" | \"topic\" (a cylinder on its side, 240 × 120: model each queue or topic as its own container, which publishers and subscribers point to) | \"store\" (a bucket) | \"database\" (a cylinder); ",
    "omit for a plain box; technology (≤ 60), shown as [Container: technology]}. ",
    "component and infrastructure-node {technology (≤ 60)}: a component is a box with two tabs on its left. ",
    "boundary {boundaryType: \"container\" | \"group\" (no type shown, a dashed line) | \"deployment-node\" (with technology and instanceCount: 1-9999, \"50+\", or \"2-6\"); ",
    "omit for a software system}: a line round what it holds, with its name, type, and description in its bottom-left corner; it holds any element, other boundaries too, and takes no relationships. ",
    "Any element but a boundary can take its own shape {c4Shape: \"box\" | \"square\" | \"person\" | \"browser\" | \"folder\" | \"terminal\" | \"bucket\" | \"cylinder\" | \"pipe\" | \"hexagon\" | \"component\" | \"ellipse\" | \"circle\" | \"diamond\" | \"robot\" | \"window\" | \"shell\" | \"mobile-portrait\" | \"mobile-landscape\"}, and any element its own look {fillColor, strokeColor, fontColor: lower-case #rrggbb, borderStyle: \"dashed\" | \"dotted\", opacity: 0-99, icon: a PNG, JPEG, GIF, WebP, or SVG image as a Base64 data URI (≤ 60000 characters)}. ",
    "Elements and relationships can carry Structurizr details {modelId (≤ 200), labels: [Structurizr tags, no commas], url (http or https), properties: {name: value}, perspectives: [{name, description?, value?, url?}]}. ",
    "People are drawn as a box holding their name, type, and description (two lines of it), with their head and shoulders in a white circle centred on its top edge, half above it; a person, like a system, container, or component, is 240 × 160. ",
    "Arrows are relationships, drawn dashed with their text on the middle: {description (≤ 150), e.g. ",
    "\"Makes API requests to\", technology (≤ 60), e.g. ",
    "\"JSON/HTTPS\", shown in square brackets, kind: \"async\" (drawn dotted) or, on a dynamic diagram, \"return\" (an answer to an earlier step), and on a dynamic diagram only order, such as \"2\" or \"2.1\" (a new step is numbered after the last; ",
    "the same two elements can be joined more than once)}. ",
    hiero_core::arrow_routing_doc!(),
    " Arrows also take {labelPosition: a whole number from 0 to 100 (how far along the line its description and technology are, from its start to its end; omit, or 50, for the middle)}. ",
    "A deployment diagram's palette offers systems, containers, elements, groups, deployment nodes, and infrastructure nodes. ",
    "update_diagram_details takes compact (no descriptions, larger text) and structurizr_view.",
);
