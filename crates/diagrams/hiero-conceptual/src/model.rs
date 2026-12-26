//! The conceptual diagram's kinds, element and arrow properties, and colours.

use hiero_core::arrow_path::{ConnectionAnchor, Routing};
use hiero_core::arrow_style::RelationEnd;
use hiero_core::entity_attributes::EntityAttribute;
use hiero_core::figures::component::FIGURE_SIZE;
use hiero_core::geometry::{Point, Size};
use hiero_core::look::DiagramColors;
pub use hiero_core::model::ArrowPayload;
use hiero_core::model::{ContainerLook, KindInfo, Resizable};
use hiero_core::perspectives::Perspective;
use serde::{Deserialize, Serialize};

/// The conceptual diagram type.
pub struct Conceptual;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConceptualKind {
    Actor,
    Domain,
    Application,
    Component,
    Process,
    Job,
    Entity,
    File,
    Section,
}

/// What a component is, which sets how it's drawn. Unset means a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComponentType {
    Database,
    Storage,
}

impl ComponentType {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Database => "Database",
            Self::Storage => "Storage",
        }
    }
}

/// Where a domain's name sits. Unset means centred along its top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NamePosition {
    /// Centred along its bottom, under the applications it holds.
    Bottom,
}

/// The usual size of an element's name, in pixels.
pub const NAME_FONT_SIZE: u32 = 16;
/// The usual size of a domain's name, in pixels: larger, as a heading for what it holds.
pub const DOMAIN_FONT_SIZE: u32 = 20;

fn is_false(value: &bool) -> bool {
    !*value
}

/// What a conceptual element can have beyond the common fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConceptualProps {
    /// Shown as a bot, for actors.
    #[serde(default, skip_serializing_if = "is_false")]
    pub agent: bool,
    /// Shown as a group, such as a team, for actors: three people, or bots, one in front of
    /// two. Unset means one.
    #[serde(default, skip_serializing_if = "is_false")]
    pub group: bool,
    /// A database or storage, for components.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_type: Option<ComponentType>,
    /// Drawn as a cloud, for applications.
    #[serde(default, skip_serializing_if = "is_false")]
    pub cloud_hosted: bool,
    /// The size of its name, in pixels, for a domain or a box such as an application. Unset
    /// means the kind's: 20 for a domain, 16 for the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u32>,
    /// Where a domain's name sits. Unset means centred along its top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_position: Option<NamePosition>,
    /// Views of it from one angle each, such as "Security", shown while the diagram is
    /// viewed from one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub perspectives: Vec<Perspective>,
    /// An entity's attributes, in order, drawn in it while the diagram shows them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<EntityAttribute>,
}

impl ConceptualProps {
    /// The size of its name, as an element of `kind`.
    pub fn font_size_of(&self, kind: ConceptualKind) -> u32 {
        self.font_size.unwrap_or(kind.default_font_size())
    }

    /// Whether its name sits along its bottom, as a domain's can.
    pub fn name_at_bottom(&self) -> bool {
        self.name_position == Some(NamePosition::Bottom)
    }
}

/// Whether what an arrow shows happens automatically (solid) or by hand (dashed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArrowMode {
    Automated,
    Manual,
}

/// How many of each entity a relationship between two entities joins.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntityRelation {
    /// A plain line, with no head.
    #[default]
    OneToOne,
    /// A solid dot at its target.
    OneToMany,
    /// A solid dot at each end.
    ManyToMany,
}

impl EntityRelation {
    /// Every one, in the order offered.
    pub const ALL: [Self; 3] = [Self::OneToOne, Self::OneToMany, Self::ManyToMany];

    /// As a file has it, such as "one-to-many".
    pub const fn key(self) -> &'static str {
        match self {
            Self::OneToOne => "one-to-one",
            Self::OneToMany => "one-to-many",
            Self::ManyToMany => "many-to-many",
        }
    }

    /// As it's offered, such as "One to many".
    pub const fn label(self) -> &'static str {
        match self {
            Self::OneToOne => "One to one",
            Self::OneToMany => "One to many",
            Self::ManyToMany => "Many to many",
        }
    }

    /// Whether it's the default, which is left out when stored.
    pub const fn is_one_to_one(&self) -> bool {
        matches!(self, Self::OneToOne)
    }

    /// The shapes at its start and end, in place of an arrowhead.
    pub const fn ends(self) -> (Option<RelationEnd>, Option<RelationEnd>) {
        match self {
            Self::OneToOne => (None, None),
            Self::OneToMany => (None, Some(RelationEnd::ManyDot)),
            Self::ManyToMany => (Some(RelationEnd::ManyDot), Some(RelationEnd::ManyDot)),
        }
    }
}

/// What a conceptual arrow can have beyond its ends.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConceptualArrow {
    /// Unset means automated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ArrowMode>,
    /// Text shown beside the start of the arrow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Whether a value also comes back, shown as a small return arrow.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bidirectional: bool,
    /// What the arrow carries, shown as an icon beside its start, on the other side of the line
    /// from its text. Unset means none.
    #[serde(default, skip_serializing_if = "ArrowPayload::is_none")]
    pub payload: ArrowPayload,
    /// How many of each a relationship between two entities joins, which only such a
    /// relationship has. Unset means one to one.
    #[serde(default, skip_serializing_if = "EntityRelation::is_one_to_one")]
    pub entity_relation: EntityRelation,
    /// How the target is reached, such as API: shown in a box where the arrow meets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector: Option<String>,
    /// How what the arrow carries is changed on the way: shown on the middle of the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transformation: Option<String>,
    /// Set when the arrow was moved by hand so it runs straight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_offset: Option<f64>,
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
    /// How far along the line its text has been moved, from 0 at its start to 100 at its end.
    /// Unset means beside the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_position: Option<u8>,
    /// How far along the line its transformation has been moved. Unset means the middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transformation_position: Option<u8>,
}

impl ConceptualArrow {
    pub fn is_manual(&self) -> bool {
        self.mode == Some(ArrowMode::Manual)
    }

    /// With only what an arrow joining two entities (`entities`) or other elements has: a
    /// relationship between entities has its text and cardinality, but no type, direction,
    /// payload, connector, or transformation, and other arrows have no cardinality.
    #[must_use]
    pub fn for_ends(&self, entities: bool) -> Self {
        if entities {
            Self {
                mode: None,
                bidirectional: false,
                payload: ArrowPayload::None,
                connector: None,
                transformation: None,
                transformation_position: None,
                ..self.clone()
            }
        } else {
            Self {
                entity_relation: EntityRelation::OneToOne,
                ..self.clone()
            }
        }
    }
}

/// The longest arrow text, connector, and transformation.
pub const ARROW_LABEL_MAX: usize = 100;
pub const CONNECTOR_MAX: usize = 20;
pub const TRANSFORMATION_MAX: usize = 40;
/// The longest description of a domain, an application, a component, a process, a job, or an
/// entity.
pub const DESCRIPTION_MAX: usize = 500;

/// Which of the diagram's colours fills elements of a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillRole {
    Applications,
    Components,
    Data,
    Processes,
    Connectors,
}

impl FillRole {
    pub fn of(self, colors: &DiagramColors) -> String {
        match self {
            Self::Applications => colors.applications.clone(),
            Self::Components => colors.components.clone(),
            Self::Data => colors.data.clone(),
            Self::Processes => colors.processes.clone(),
            Self::Connectors => colors.connectors.clone(),
        }
    }
}

/// The drawing order for elements on their own: domains at the back, then applications, then
/// components, then everything else.
const DOMAINS: i32 = 0;
const APPLICATIONS: i32 = 1;
const COMPONENTS: i32 = 2;
const FIGURES: i32 = 3;

use ConceptualKind as K;

/// The smallest a process, a job, or an entity can be resized to: as short as it starts, so
/// making one wider doesn't also make it taller.
const SMALL_BOX_MIN_SIZE: Size = Size::new(120.0, 40.0);

/// A component, which a palette entry can start as a database or storage.
const COMPONENT: KindInfo<ConceptualKind> = KindInfo {
    // Other components only as databases or storage (see `Conceptual::hold_problem`), such as
    // the database a service keeps its data in.
    can_contain: &[K::Process, K::Entity, K::File, K::Component],
    container_look: ContainerLook::Boxed,
    // Actors too, such as a person a system sends a report to, and domains, for a system that
    // acts on a whole domain.
    connects_to: &[
        K::Actor,
        K::Application,
        K::Component,
        K::Domain,
        K::Job,
        K::Process,
        K::Entity,
        K::File,
    ],
    // A component box's description is drawn under its name; a database's or storage's isn't.
    has_description: true,
    // The name and a line of description: the usual 40 without a description.
    header: Some(60.0),
    layer: COMPONENTS,
    ..KindInfo::new(K::Component, "Component")
};

/// The palette entries for a database and storage: components that start as that type, at
/// the size of their figure. Their type can be changed afterwards.
pub const DATABASE_ENTRY: &str = "Database";
pub const STORAGE_ENTRY: &str = "Storage";

/// The elements offered in a conceptual diagram's palette: actors, applications, components,
/// processes, and jobs, then sections and domains, and the data elements (entities, files,
/// databases, and storage, the last two being components that start as that type), as the
/// prototype's.
pub static PALETTE: [KindInfo<ConceptualKind>; 11] = [
    KindInfo {
        // Other actors too, such as a person who hands work to an assistant.
        connects_to: &[
            K::Actor,
            K::Application,
            K::Component,
            K::Domain,
            K::Job,
            K::Process,
            K::Entity,
            K::File,
        ],
        layer: FIGURES,
        size: Some(Size::new(120.0, 80.0)),
        ..KindInfo::new(K::Actor, "Actor")
    },
    KindInfo {
        has_description: true,
        can_contain: &[K::Component, K::Process, K::Entity, K::File],
        container_look: ContainerLook::Boxed,
        // The name and a line of description: the usual 40 without a description.
        header: Some(60.0),
        // Actors too, such as a person a system sends a report to, and domains, for a system
        // that acts on a whole domain.
        connects_to: &[
            K::Actor,
            K::Application,
            K::Component,
            K::Domain,
            K::Job,
            K::Process,
            K::Entity,
            K::File,
        ],
        layer: APPLICATIONS,
        resizable: Resizable::Both,
        size: Some(Size::new(200.0, 100.0)),
        ..KindInfo::new(K::Application, "Application")
    },
    COMPONENT,
    KindInfo {
        layer: FIGURES,
        // Actors too, such as a person a system sends a report to, and domains, for a system
        // that acts on a whole domain.
        connects_to: &[
            K::Actor,
            K::Application,
            K::Component,
            K::Domain,
            K::Job,
            K::Process,
            K::Entity,
            K::File,
        ],
        resizable: Resizable::Both,
        min_size: Some(SMALL_BOX_MIN_SIZE),
        size: Some(Size::new(140.0, 40.0)),
        has_description: true,
        ..KindInfo::new(K::Process, "Process")
    },
    KindInfo {
        connects_to: &[
            K::Actor,
            K::Application,
            K::Component,
            K::Domain,
            K::Process,
            K::Entity,
            K::File,
        ],
        layer: FIGURES,
        resizable: Resizable::Both,
        min_size: Some(SMALL_BOX_MIN_SIZE),
        size: Some(Size::new(160.0, 40.0)),
        has_description: true,
        ..KindInfo::new(K::Job, "Job")
    },
    // Placed above a part of the diagram, and stretched across it, to name that part.
    KindInfo {
        layer: FIGURES,
        resizable: Resizable::Width,
        size: Some(Size::new(480.0, 40.0)),
        ..KindInfo::new(K::Section, "Section")
    },
    KindInfo {
        can_contain: &[K::Application],
        has_description: true,
        layer: DOMAINS,
        size: Some(Size::new(480.0, 180.0)),
        ..KindInfo::new(K::Domain, "Domain")
    },
    // Entities only connect to other entities, in relationships of one to one, one to many,
    // or many to many.
    KindInfo {
        connects_to: &[K::Entity],
        layer: FIGURES,
        resizable: Resizable::Both,
        min_size: Some(SMALL_BOX_MIN_SIZE),
        size: Some(Size::new(140.0, 40.0)),
        has_description: true,
        ..KindInfo::new(K::Entity, "Entity")
    },
    // Data kept as a file, such as an export: placed as an entity is, but drawn as a page with
    // its name underneath, sized as a component drawn as a figure.
    KindInfo {
        layer: FIGURES,
        size: Some(FIGURE_SIZE),
        ..KindInfo::new(K::File, "File")
    },
    // Components drawn as a figure, which, as a file, can't be resized.
    KindInfo {
        palette_label: Some(DATABASE_ENTRY),
        size: Some(FIGURE_SIZE),
        ..COMPONENT
    },
    KindInfo {
        palette_label: Some(STORAGE_ENTRY),
        size: Some(FIGURE_SIZE),
        ..COMPONENT
    },
];

impl ConceptualKind {
    /// Which colour fills it. Unset means white.
    pub const fn fill(self) -> Option<FillRole> {
        match self {
            Self::Application => Some(FillRole::Applications),
            Self::Component => Some(FillRole::Components),
            Self::Process | Self::Job => Some(FillRole::Processes),
            Self::Entity | Self::File => Some(FillRole::Data),
            _ => None,
        }
    }

    pub const fn can_be_agent(self) -> bool {
        matches!(self, Self::Actor)
    }

    pub const fn can_be_group(self) -> bool {
        matches!(self, Self::Actor)
    }

    pub const fn has_component_type(self) -> bool {
        matches!(self, Self::Component)
    }

    pub const fn can_be_cloud_hosted(self) -> bool {
        matches!(self, Self::Application)
    }

    /// Whether its name can sit along its bottom instead of its top, as a domain's.
    pub const fn has_name_position(self) -> bool {
        matches!(self, Self::Domain)
    }

    /// Whether its name can be given a larger or smaller font. A component drawn as a figure
    /// keeps its name's usual size.
    pub const fn has_font_size(self) -> bool {
        matches!(
            self,
            Self::Domain
                | Self::Application
                | Self::Component
                | Self::Process
                | Self::Job
                | Self::Entity
        )
    }

    /// The size of its name unless it has its own.
    pub const fn default_font_size(self) -> u32 {
        match self {
            Self::Domain => DOMAIN_FONT_SIZE,
            _ => NAME_FONT_SIZE,
        }
    }
}

/// What agents can put in an element's and an arrow's `props`.
pub const PROPS_DOC: &str = concat!(
    "Element props: actor {agent: bool (a bot), group: bool (a team or a group, such as a sales team or a swarm of agents: three people, or bots, one in front of two, in the same 120 × 80 area, so its arrows attach as one actor's do)}; ",
    "domain {namePosition: \"bottom\" (its name centred along its bottom, under the applications it holds; ",
    "omit for the top)} and a description (≤ 500), wrapped under its name to at most three lines, in a smaller font (down to 8 px) when it needs more, never cut short, its name band growing to fit it and moving the applications it holds down; ",
    "application {cloudHosted: bool} and a description (≤ 500), its header 60 tall with a description and 40 without; component {componentType: \"database\" | \"storage\" (drawn as that figure, which holds nothing; ",
    "a component holds another component only as a database or storage, such as the database a service keeps its data in)} and a description (≤ 500), drawn under its name in a smaller regular font, its header 60 tall with a description and 40 without, a box growing taller to fit it (a database's or storage's isn't shown, but kept); ",
    "process, job, and entity: a description (≤ 500), drawn under the name, the box growing taller to fit it (and kept at least 60 tall while it has one); ",
    "every description is drawn at 0.85 times its element's name size (14 px under the usual 16, never under 8); ",
    "domains, applications, components, processes, jobs, and entities also take {fontSize: a whole number of pixels from 8 to 48 (omit for 20 on a domain, 16 on the others; ",
    "a domain's, application's, or component's header grows to fit its name; a component drawn as a database or storage keeps its name's usual size)}; processes, jobs, and entities can be resized (at least 120 × 40); ",
    "file has none (a page in the data color, held like an entity). ",
    "An entity also takes {attributes: [{name (≤ 80), type? (≤ 80, any text, such as \"string\", \"uuid\", or \"DiagramTag[]\"), required?: true (omit when optional)}], in order; [] or omit for none}; ",
    "while the diagram's showEntityAttributes is on (update_diagram_details), each entity with attributes draws them under its name and a line, one to a row, as \"name: type\" when required (its name bold) and \"name?: type\" when not (lighter), growing as wide as its widest row (to 400) and tall enough for them all, without changing its stored size. ",
    "Entities connect only to other entities, in relationships; files take arrows but don't start them. ",
    "Actors take arrows from other actors, applications, components, jobs, and processes, such as a system that sends someone a report. ",
    "Actors, applications, components, jobs, and processes can point to a domain, such as a system that acts on a whole domain, but not to the domain they're in. ",
    "Arrow props: {label (≤ 100), mode: \"manual\" (dashed) | \"automated\" (solid; ",
    "an arrow from an actor that's a person, not an agent, starts manual, and any other starts automated), bidirectional: bool, payload: \"email\" | \"file\" (what it carries, shown as an icon beside its start, opposite its text: an envelope or a page; ",
    "\"none\" or omit for none), connector (≤ 20, e.g. ",
    "\"API\"; ",
    "on an actor's arrow to a process in an application or component, it's drawn where the arrow crosses into that application or component, and the arrow runs on to the process), transformation (≤ 40), manualOffset: number (pins it straight there; ",
    "arrows run straight where their sides overlap anyway; ignored on an arrow to or from an actor, which always meets the actor in the middle of its side, and on one with routing, vertices, or an anchor)}. ",
    "A relationship between two entities takes {entityRelation: \"one-to-many\" (a solid dot at its target) | \"many-to-many\" (a solid dot at each end); ",
    "\"one-to-one\" or omit for a plain line with no head} and its label, routing, vertices, sourceAnchor, targetAnchor, manualOffset, and labelPosition, but no mode, bidirectional, payload, connector, or transformation, which aren't drawn on it; ",
    "only a relationship between two entities can have an entityRelation. ",
    hiero_core::arrow_routing_doc!(),
    " Arrows also take {labelPosition: a whole number from 0 to 100 (how far along the line its label is, from its start to its end; omit for beside the start), transformationPosition: 0 to 100 (where its transformation box is along the line; omit, or 50, for the middle)}. ",
    hiero_core::perspectives_doc!(),
    "elements (but domains and sections) without it.",
);
