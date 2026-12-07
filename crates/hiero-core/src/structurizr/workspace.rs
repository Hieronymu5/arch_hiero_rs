//! A Structurizr workspace, as its JSON form holds it (<https://docs.structurizr.com>): a model
//! of people, software systems, containers, components, custom elements, and deployment nodes,
//! with the relationships between them, and the views (diagrams) drawn from it. Both the DSL
//! parser and the JSON reader produce one, and both writers read one. The fields follow what
//! Structurizr 6.2 writes, which differs from its published schema in places.
//!
//! Every field Structurizr leaves out when it's empty or at its default is optional here too,
//! and a list that's there but empty is kept apart from one that's left out, so a workspace is
//! written back as it was read. Numbers are `f64`, as JSON's are, and written without a
//! fraction when they're whole.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// An enumeration Structurizr writes as text, with every value it can be, in `VALUES`.
macro_rules! text_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant),+
        }

        impl $name {
            /// Every value, as Structurizr writes it.
            pub const VALUES: &'static [&'static str] = &[$($text),+];

            /// As Structurizr writes it.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            /// The value Structurizr writes as `text`.
            pub fn parse(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

text_enum!(
    /// The shapes an element style can draw an element as.
    Shape {
        Box = "Box",
        RoundedBox = "RoundedBox",
        Circle = "Circle",
        Ellipse = "Ellipse",
        Hexagon = "Hexagon",
        Diamond = "Diamond",
        Cylinder = "Cylinder",
        Bucket = "Bucket",
        Pipe = "Pipe",
        Person = "Person",
        Robot = "Robot",
        Folder = "Folder",
        WebBrowser = "WebBrowser",
        Window = "Window",
        Terminal = "Terminal",
        Shell = "Shell",
        MobileDevicePortrait = "MobileDevicePortrait",
        MobileDeviceLandscape = "MobileDeviceLandscape",
        Component = "Component",
    }
);

text_enum!(
    /// How an element's border, or a relationship's line, is drawn.
    LineStyle { Solid = "Solid", Dashed = "Dashed", Dotted = "Dotted" }
);

text_enum!(
    /// Where an element's icon sits.
    IconPosition { Top = "Top", Bottom = "Bottom", Left = "Left" }
);

text_enum!(
    /// How a relationship's line is routed.
    Routing { Direct = "Direct", Curved = "Curved", Orthogonal = "Orthogonal" }
);

text_enum!(
    /// The color scheme a style applies in. A style without one applies in both.
    ColorScheme { Light = "Light", Dark = "Dark" }
);

text_enum!(
    /// Which way automatic layout ranks elements.
    RankDirection {
        TopBottom = "TopBottom",
        BottomTop = "BottomTop",
        LeftRight = "LeftRight",
        RightLeft = "RightLeft",
    }
);

text_enum!(
    /// The brackets round an element's type and technology line, such as "[Container: Java]".
    MetadataSymbols {
        SquareBrackets = "SquareBrackets",
        RoundBrackets = "RoundBrackets",
        CurlyBrackets = "CurlyBrackets",
        AngleBrackets = "AngleBrackets",
        DoubleAngleBrackets = "DoubleAngleBrackets",
        None = "None",
    }
);

text_enum!(
    /// The paper sizes a view can be drawn for.
    PaperSize {
        A6Portrait = "A6_Portrait",
        A6Landscape = "A6_Landscape",
        A5Portrait = "A5_Portrait",
        A5Landscape = "A5_Landscape",
        A4Portrait = "A4_Portrait",
        A4Landscape = "A4_Landscape",
        A3Portrait = "A3_Portrait",
        A3Landscape = "A3_Landscape",
        A2Portrait = "A2_Portrait",
        A2Landscape = "A2_Landscape",
        A1Portrait = "A1_Portrait",
        A1Landscape = "A1_Landscape",
        A0Portrait = "A0_Portrait",
        A0Landscape = "A0_Landscape",
        LetterPortrait = "Letter_Portrait",
        LetterLandscape = "Letter_Landscape",
        LegalPortrait = "Legal_Portrait",
        LegalLandscape = "Legal_Landscape",
        Slide4x3 = "Slide_4_3",
        Slide16x9 = "Slide_16_9",
        Slide16x10 = "Slide_16_10",
    }
);

text_enum!(
    /// Whether a filtered view keeps or drops the elements with its tags.
    FilterMode { Include = "Include", Exclude = "Exclude" }
);

text_enum!(
    /// Whether a relationship waits for an answer. The DSL says so only with tags.
    InteractionStyle { Synchronous = "Synchronous", Asynchronous = "Asynchronous" }
);

text_enum!(
    /// A person's or software system's place, from before groups. Read, but never written.
    Location { Internal = "Internal", External = "External", Unspecified = "Unspecified" }
);

text_enum!(
    /// How the list of views is sorted in Structurizr's viewer.
    ViewSortOrder { Default = "Default", Type = "Type", Key = "Key" }
);

text_enum!(
    /// Which elements a workspace may detail: one software system's, or none (a landscape).
    Scope { Landscape = "Landscape", SoftwareSystem = "SoftwareSystem" }
);

text_enum!(Visibility { Private = "Private", Public = "Public" });

text_enum!(Role { ReadWrite = "ReadWrite", ReadOnly = "ReadOnly" });

text_enum!(
    /// The format of a documentation section or decision.
    DocumentFormat { Markdown = "Markdown", AsciiDoc = "AsciiDoc" }
);

/// The tags Structurizr gives every element or relationship of a type, first in its tag list.
/// Styles use them, such as an element style for "Container".
pub mod built_in_tags {
    pub const ELEMENT: &str = "Element";
    pub const RELATIONSHIP: &str = "Relationship";
    pub const PERSON: &str = "Person";
    pub const SOFTWARE_SYSTEM: &str = "Software System";
    pub const CONTAINER: &str = "Container";
    pub const COMPONENT: &str = "Component";
    pub const DEPLOYMENT_NODE: &str = "Deployment Node";
    pub const INFRASTRUCTURE_NODE: &str = "Infrastructure Node";
    pub const SOFTWARE_SYSTEM_INSTANCE: &str = "Software System Instance";
    pub const CONTAINER_INSTANCE: &str = "Container Instance";
    pub const SYNCHRONOUS: &str = "Synchronous";
    pub const ASYNCHRONOUS: &str = "Asynchronous";
}

/// The deployment environment a top-level deployment node is in, kept on the node's boundary,
/// which has nowhere else to hold it, and taken off again when it's exported.
pub const ENVIRONMENT_PROPERTY: &str = "structurizr.environment";

/// The property that holds the DSL identifier an element or relationship was given.
pub const DSL_IDENTIFIER_PROPERTY: &str = "structurizr.dsl.identifier";

/// The model property that lets nested groups be written as paths, such as "Org/Team".
pub const GROUP_SEPARATOR_PROPERTY: &str = "structurizr.groupSeparator";

/// Name and value pairs, which most parts of a workspace can have.
pub type Properties = BTreeMap<String, String>;

/// A view of an element or relationship from one angle, such as "Security". One with a `url`
/// is dynamic: its value is fetched from there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Perspective {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The colour of its badge while it's shown, left out for the usual accent badge. Only a
    /// conceptual, high level, or physical element's has one, not Structurizr's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<crate::perspectives::PerspectiveColor>,
    /// Whether its badge has a dashed border, left out when solid. Not Structurizr's either.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dashed: bool,
}

/// What every element and relationship has.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelItem {
    /// Unique across the model's elements and relationships, such as "12".
    pub id: String,
    /// Comma-separated, the built-in tags first, such as "Element,Container,Database".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Properties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perspectives: Option<Vec<Perspective>>,
}

/// A relationship, kept in its source element's `relationships`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relationship {
    #[serde(flatten)]
    pub item: ModelItem,
    pub source_id: String,
    pub destination_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interaction_style: Option<InteractionStyle>,
    /// The relationship this one was copied from: set on the relationships between deployment
    /// instances that Structurizr makes from those between their containers or systems.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_relationship_id: Option<String>,
}

/// What every element has.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    #[serde(flatten)]
    pub item: ModelItem,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relationships: Option<Vec<Relationship>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    #[serde(flatten)]
    pub element: Element,
    /// Its group's name, or path of names joined by the group separator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoftwareSystem {
    #[serde(flatten)]
    pub element: Element,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub containers: Option<Vec<Container>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documentation: Option<Documentation>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    #[serde(flatten)]
    pub element: Element,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub components: Option<Vec<Component>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documentation: Option<Documentation>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    #[serde(flatten)]
    pub element: Element,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documentation: Option<Documentation>,
}

/// An element of a kind the C4 model doesn't name, such as a policy or a regulation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomElement {
    #[serde(flatten)]
    pub element: Element,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Its type line, such as "Policy".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<String>,
}

/// Infrastructure that software is deployed to, such as a server, cluster, or cloud region.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentNode {
    #[serde(flatten)]
    pub element: Element,
    /// The deployment environment it's in, such as "Live".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// The group it's in, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<String>,
    /// How many there are: a whole number, or a range such as "3..12". Written as text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instances: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<DeploymentNode>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infrastructure_nodes: Option<Vec<InfrastructureNode>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software_system_instances: Option<Vec<SoftwareSystemInstance>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_instances: Option<Vec<ContainerInstance>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment_groups: Option<Vec<String>>,
}

/// Infrastructure that's part of a deployment, such as a load balancer or DNS.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InfrastructureNode {
    #[serde(flatten)]
    pub element: Element,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// The group it's in, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<String>,
}

/// A check that an instance is up. Deprecated since Structurizr 6.1, in favour of perspectives.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheck {
    pub name: String,
    pub url: String,
    /// Seconds between checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<f64>,
    /// Milliseconds before a check fails.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers: Option<Properties>,
}

/// What every deployed instance has. Unlike other elements, it has no name of its own: it's
/// named after the system or container it's an instance of.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    #[serde(flatten)]
    pub item: ModelItem,
    /// Structurizr names an instance after what it's of, and doesn't write this; kept when a
    /// file has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relationships: Option<Vec<Relationship>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// The group of the deployment node it's in, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Numbers the instances of the same thing in the same deployment node, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment_groups: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_checks: Option<Vec<HealthCheck>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoftwareSystemInstance {
    #[serde(flatten)]
    pub instance: Instance,
    pub software_system_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerInstance {
    #[serde(flatten)]
    pub instance: Instance,
    pub container_id: String,
}

/// An enterprise, only in workspaces from before groups; Structurizr 6 no longer reads it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Enterprise {
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Properties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enterprise: Option<Enterprise>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<Vec<Person>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software_systems: Option<Vec<SoftwareSystem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_elements: Option<Vec<CustomElement>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment_nodes: Option<Vec<DeploymentNode>>,
}

/// Where an element is placed on a view, by its top left corner, in pixels.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ElementView {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

/// A bend in a relationship's line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub x: f64,
    pub y: f64,
}

/// A relationship on a view, with how it's drawn there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationshipView {
    pub id: String,
    /// A dynamic view's own description of the step, in place of the relationship's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// A dynamic view's step number, such as "1" or "2.1".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    /// A dynamic view's step that runs against the relationship's direction: an answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertices: Option<Vec<Vertex>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routing: Option<Routing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump: Option<bool>,
    /// Where its text sits along the line, from 0 (start) to 100 (end).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Properties>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomaticLayout {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank_direction: Option<RankDirection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank_separation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_separation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_separation: Option<f64>,
    /// Whether layout adds bends to relationships.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertices: Option<bool>,
}

/// One step of a view's animation: what it adds, by id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimationStep {
    pub order: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elements: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relationships: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Dimensions {
    pub width: f64,
    pub height: f64,
}

/// What every view has.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// Unique among the workspace's views.
    pub key: String,
    /// Whether Structurizr made the key up, such as "Container-001", the view having none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_key: Option<bool>,
    /// The order views were made in, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    /// Made up by Structurizr from the view's type and scope, such as "Container View: Shop".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Properties>,
}

/// What every view of the model's elements has. A system context or container view's
/// `software_system_id` must be set, and a deployment view's may be.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelView {
    #[serde(flatten)]
    pub view: View,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software_system_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper_size: Option<PaperSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<Dimensions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic_layout: Option<AutomaticLayout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elements: Option<Vec<ElementView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relationships: Option<Vec<RelationshipView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animations: Option<Vec<AnimationStep>>,
}

/// A system landscape or system context view.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LandscapeView {
    #[serde(flatten)]
    pub view: ModelView,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enterprise_boundary_visible: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerView {
    #[serde(flatten)]
    pub view: ModelView,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_software_system_boundaries_visible: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentView {
    #[serde(flatten)]
    pub view: ModelView,
    pub container_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_container_boundaries_visible: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicView {
    #[serde(flatten)]
    pub view: ModelView,
    /// The system or container in scope. Unset for `dynamic *`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_boundaries_visible: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentView {
    #[serde(flatten)]
    pub view: ModelView,
    pub environment: String,
}

/// Another static view, showing only the elements with, or without, some tags.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilteredView {
    #[serde(flatten)]
    pub view: View,
    pub base_view_key: String,
    pub mode: FilterMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

/// An image made elsewhere, such as by PlantUML, Mermaid, or Kroki.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageView {
    #[serde(flatten)]
    pub view: View,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    /// A URL or data URI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_light: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_dark: Option<String>,
    /// Such as "image/png" or "image/svg+xml".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementStyle {
    /// The tag it applies to, such as "Database", or "Group:Name" or "Boundary:Container".
    pub tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_scheme: Option<ColorScheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Properties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    /// `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    /// From 1 to 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<f64>,
    /// The text's color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<LineStyle>,
    /// From 0 to 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    /// A URL or data URI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_position: Option<IconPosition>,
    /// Whether the type and technology line shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<bool>,
    /// Whether the description shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationshipStyle {
    pub tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_scheme: Option<ColorScheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Properties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dashed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<LineStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routing: Option<Routing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    /// The width of its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Styles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elements: Option<Vec<ElementStyle>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relationships: Option<Vec<RelationshipStyle>>,
}

/// Words used on diagrams in place of the C4 model's, such as "Service" for "Container".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Terminology {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enterprise: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software_system: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment_node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infrastructure_node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relationship: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewConfiguration {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub styles: Option<Styles>,
    /// Theme names, such as "amazon-web-services-2025.07", or URLs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub themes: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminology: Option<Terminology>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_symbols: Option<MetadataSymbols>,
    /// The key of the view to open first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_view: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_saved_view: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_sort_order: Option<ViewSortOrder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Properties>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Views {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_landscape_views: Option<Vec<LandscapeView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_context_views: Option<Vec<LandscapeView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_views: Option<Vec<ContainerView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_views: Option<Vec<ComponentView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamic_views: Option<Vec<DynamicView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment_views: Option<Vec<DeploymentView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filtered_views: Option<Vec<FilteredView>>,
    /// Views of custom elements only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_views: Option<Vec<ModelView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_views: Option<Vec<ImageView>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<ViewConfiguration>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentationSection {
    /// The file it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    /// Its heading, in workspaces from before sections were files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The element it documents, in older workspaces. Unset means the workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<DocumentFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DecisionLink {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// An architecture decision record.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub id: String,
    /// The element it was made for, in older workspaces. Unset means the workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// ISO 8601.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Such as "Accepted" or "Superseded".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<DocumentFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<DecisionLink>>,
}

/// An image used in documentation, as Base64 content.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub name: String,
    pub content: String,
    /// Such as "image/png". Older workspaces leave it out.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Documentation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sections: Option<Vec<DocumentationSection>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decisions: Option<Vec<Decision>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<Image>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub username: String,
    pub role: Role,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceConfiguration {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<User>>,
}

/// A whole workspace: a model, the views drawn from it, and their documentation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// A data URI of a PNG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    /// ISO 8601.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified_user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Properties>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<WorkspaceConfiguration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Model>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views: Option<Views>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documentation: Option<Documentation>,
}
