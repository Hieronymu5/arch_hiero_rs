//! The ArchiMate 4 type: its kinds of element, in seven domains, and its eleven kinds of
//! relationship. A port of the prototype's `model/archimate-diagram.ts`.

use hiero_core::archimate::{ArchimateIcon, ArchimateShape, LinePreview, RelationEnd, Symbol};
use hiero_core::arrow_path::{ConnectionAnchor, Routing};
use hiero_core::geometry::{Point, Size};
use hiero_core::model::{ContainerLook, KindInfo, Resizable};
use serde::{Deserialize, Serialize};

/// The ArchiMate 4 diagram type.
pub struct Archimate;

/// What an element is, in ArchiMate 4's terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArchimateKind {
    // Common
    Grouping,
    Location,
    Role,
    Collaboration,
    Process,
    Function,
    Event,
    Service,
    Path,
    Junction,
    // Motivation
    Stakeholder,
    Driver,
    Assessment,
    Goal,
    Outcome,
    Principle,
    Requirement,
    Meaning,
    Value,
    // Strategy
    Resource,
    Capability,
    ValueStream,
    CourseOfAction,
    // Business
    BusinessActor,
    BusinessInterface,
    BusinessObject,
    Product,
    // Application
    ApplicationComponent,
    ApplicationInterface,
    DataObject,
    // Technology, physical elements included
    Node,
    Device,
    SystemSoftware,
    TechnologyInterface,
    CommunicationNetwork,
    DistributionNetwork,
    Artifact,
    Equipment,
    Facility,
    Material,
    // Implementation & Migration
    WorkPackage,
    Deliverable,
    Plateau,
}

/// The domain an element belongs to, which colours it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Domain {
    Common,
    Motivation,
    Strategy,
    Business,
    Application,
    Technology,
    Implementation,
}

/// A domain's fill, its lighter fill for an element holding others, and its border.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DomainColors {
    pub fill: &'static str,
    pub container_fill: &'static str,
    pub border: &'static str,
}

impl Domain {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Common => "Common",
            Self::Motivation => "Motivation",
            Self::Strategy => "Strategy",
            Self::Business => "Business",
            Self::Application => "Application",
            Self::Technology => "Technology",
            Self::Implementation => "Implementation & Migration",
        }
    }

    /// The letter ArchiMate 4 puts in an element's top-left corner to say its domain.
    pub const fn letter(self) -> char {
        match self {
            Self::Common => 'C',
            Self::Motivation => 'M',
            Self::Strategy => 'S',
            Self::Business => 'B',
            Self::Application => 'A',
            Self::Technology => 'T',
            Self::Implementation => 'I',
        }
    }

    pub const fn colors(self) -> DomainColors {
        let (fill, container_fill) = match self {
            Self::Common => ("#e4dfd4", "#f3f0eb"),
            Self::Motivation => ("#cdbbd9", "#e8ddef"),
            Self::Strategy => ("#e7bf6c", "#faebce"),
            Self::Business => ("#e9d886", "#f4e6aa"),
            Self::Application => ("#b6cfd8", "#dde9ed"),
            Self::Technology => ("#c1d8b2", "#e2eddc"),
            Self::Implementation => ("#e9bdb8", "#f5e1de"),
        };
        DomainColors {
            fill,
            container_fill,
            border: LINES,
        }
    }
}

/// The colour of borders, symbols, and relationships.
pub const LINES: &str = "#000000";

/// What part an element plays, which decides the relationship drawn from one to another by
/// default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aspect {
    Active,
    Behavior,
    Passive,
    Motivation,
    Composite,
    Junction,
}

use ArchimateKind as K;

impl ArchimateKind {
    pub const fn domain(self) -> Domain {
        match self {
            K::Grouping
            | K::Location
            | K::Role
            | K::Collaboration
            | K::Process
            | K::Function
            | K::Event
            | K::Service
            | K::Path
            | K::Junction => Domain::Common,
            K::Stakeholder
            | K::Driver
            | K::Assessment
            | K::Goal
            | K::Outcome
            | K::Principle
            | K::Requirement
            | K::Meaning
            | K::Value => Domain::Motivation,
            K::Resource | K::Capability | K::ValueStream | K::CourseOfAction => Domain::Strategy,
            K::BusinessActor | K::BusinessInterface | K::BusinessObject | K::Product => {
                Domain::Business
            }
            K::ApplicationComponent | K::ApplicationInterface | K::DataObject => {
                Domain::Application
            }
            K::Node
            | K::Device
            | K::SystemSoftware
            | K::TechnologyInterface
            | K::CommunicationNetwork
            | K::DistributionNetwork
            | K::Artifact
            | K::Equipment
            | K::Facility
            | K::Material => Domain::Technology,
            K::WorkPackage | K::Deliverable | K::Plateau => Domain::Implementation,
        }
    }

    pub const fn aspect(self) -> Aspect {
        match self {
            K::Junction => Aspect::Junction,
            K::Grouping | K::Location | K::Product | K::Plateau => Aspect::Composite,
            K::Process
            | K::Function
            | K::Event
            | K::Service
            | K::Capability
            | K::ValueStream
            | K::CourseOfAction
            | K::WorkPackage => Aspect::Behavior,
            K::BusinessObject | K::DataObject | K::Artifact | K::Material | K::Deliverable => {
                Aspect::Passive
            }
            K::Stakeholder
            | K::Driver
            | K::Assessment
            | K::Goal
            | K::Outcome
            | K::Principle
            | K::Requirement
            | K::Meaning
            | K::Value => Aspect::Motivation,
            _ => Aspect::Active,
        }
    }

    /// Its outline: a junction's is chosen by its type, And or Or.
    pub const fn shape(self, junction: Option<JunctionType>) -> ArchimateShape {
        match self {
            K::Junction => match junction {
                Some(JunctionType::Or) => ArchimateShape::JunctionOr,
                None => ArchimateShape::JunctionAnd,
            },
            K::Grouping => ArchimateShape::Grouping,
            _ => match (self.aspect(), self.domain()) {
                (_, Domain::Motivation) => ArchimateShape::Chamfered,
                (Aspect::Behavior, _) => ArchimateShape::Rounded,
                _ => ArchimateShape::Square,
            },
        }
    }

    /// The symbol it can be drawn as, in place of its box, as ArchiMate allows: none for most
    /// motivation, strategy, and implementation kinds.
    pub const fn symbol(self) -> Option<Symbol> {
        Some(match self {
            K::Role => Symbol::Role,
            K::Collaboration => Symbol::Collaboration,
            K::Process => Symbol::Process,
            K::Function => Symbol::Function,
            K::Service => Symbol::Service,
            K::Event => Symbol::Event,
            K::Grouping => Symbol::Grouping,
            K::Location => Symbol::Location,
            K::BusinessActor => Symbol::Actor,
            K::BusinessInterface | K::ApplicationInterface | K::TechnologyInterface => {
                Symbol::Interface
            }
            K::BusinessObject | K::DataObject => Symbol::Object,
            K::Product => Symbol::Product,
            K::ApplicationComponent => Symbol::Component,
            K::Node => Symbol::Node,
            K::Device => Symbol::Device,
            K::SystemSoftware => Symbol::SystemSoftware,
            K::Facility => Symbol::Facility,
            K::Artifact => Symbol::Artifact,
            K::Deliverable => Symbol::Deliverable,
            K::Meaning => Symbol::Cloud,
            K::Value => Symbol::Oval,
            K::ValueStream => Symbol::ValueStream,
            _ => return None,
        })
    }

    /// Whether an element of this kind can be drawn as its symbol: one that's a small figure
    /// with its name under it can't while it `holds` others.
    pub fn can_be_symbol(self, holds: bool) -> bool {
        self.symbol().is_some_and(|s| !(holds && s.label_below()))
    }

    /// The outline an element is drawn with: its symbol when `props` ask for it and it can
    /// be, else its box.
    pub fn drawn_shape(self, props: &ArchimateProps, holds: bool) -> ArchimateShape {
        match self.symbol() {
            Some(symbol) if props.notation.is_some() && self.can_be_symbol(holds) => {
                ArchimateShape::Symbol(symbol)
            }
            _ => self.shape(props.junction_type),
        }
    }

    /// The symbol in its top-right corner: none for a junction.
    pub const fn icon(self) -> Option<ArchimateIcon> {
        use ArchimateIcon as I;
        Some(match self {
            K::Junction => return None,
            K::Grouping => I::Grouping,
            K::Location => I::Location,
            K::Role => I::Role,
            K::Collaboration => I::Collaboration,
            K::Process => I::Process,
            K::Function => I::Function,
            K::Event => I::Event,
            K::Service => I::Service,
            K::Path => I::Path,
            K::Stakeholder => I::Stakeholder,
            K::Driver => I::Driver,
            K::Assessment => I::Assessment,
            K::Goal => I::Goal,
            K::Outcome => I::Outcome,
            K::Principle => I::Principle,
            K::Requirement => I::Requirement,
            K::Meaning => I::Meaning,
            K::Value => I::Value,
            K::Resource => I::Resource,
            K::Capability => I::Capability,
            K::ValueStream => I::ValueStream,
            K::CourseOfAction => I::CourseOfAction,
            K::BusinessActor => I::BusinessActor,
            K::BusinessInterface | K::ApplicationInterface | K::TechnologyInterface => I::Interface,
            K::BusinessObject | K::DataObject => I::Object,
            K::Product => I::Product,
            K::ApplicationComponent => I::ApplicationComponent,
            K::Node => I::Node,
            K::Device => I::Device,
            K::SystemSoftware => I::SystemSoftware,
            K::CommunicationNetwork => I::Network,
            K::DistributionNetwork => I::DistributionNetwork,
            K::Artifact => I::Artifact,
            K::Equipment => I::Equipment,
            K::Facility => I::Facility,
            K::Material => I::Material,
            K::WorkPackage => I::WorkPackage,
            K::Deliverable => I::Deliverable,
            K::Plateau => I::Plateau,
        })
    }

    /// What draw.io's ArchiMate 3 shapes call it, their `appType`.
    pub const fn drawio_app_type(self) -> &'static str {
        match self {
            K::Grouping => "grouping",
            K::Location => "location",
            K::Role | K::Stakeholder => "role",
            K::Collaboration => "collab",
            K::Process => "proc",
            K::Function => "func",
            K::Event => "event",
            K::Service => "serv",
            K::Path => "path",
            K::Junction => "junction",
            K::Driver => "driver",
            K::Assessment => "assess",
            K::Goal => "goal",
            K::Outcome => "outcome",
            K::Principle => "principle",
            K::Requirement => "requirement",
            K::Meaning => "meaning",
            K::Value => "value",
            K::Resource => "resource",
            K::Capability => "capability",
            K::ValueStream => "valueStream",
            K::CourseOfAction => "course",
            K::BusinessActor => "actor",
            K::BusinessInterface | K::ApplicationInterface | K::TechnologyInterface => "interface",
            K::BusinessObject | K::DataObject => "passive",
            K::Product => "product",
            K::ApplicationComponent => "comp",
            K::Node => "node",
            K::Device => "device",
            K::SystemSoftware => "sysSw",
            K::CommunicationNetwork => "netw",
            K::DistributionNetwork => "distribution",
            K::Artifact => "artifact",
            K::Equipment => "equipment",
            K::Facility => "facility",
            K::Material => "material",
            K::WorkPackage => "workPackage",
            K::Deliverable => "deliverable",
            K::Plateau => "plateau",
        }
    }

    /// Its fill, its fill while it holds others, and its border: a grouping has no fill.
    pub const fn colors(self) -> DomainColors {
        let colors = self.domain().colors();
        if matches!(self, K::Grouping) {
            DomainColors {
                fill: "none",
                container_fill: "none",
                ..colors
            }
        } else {
            colors
        }
    }
}

/// Whether a junction is an And junction (a filled dot) or an Or junction (an open one).
/// Unset is And.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum JunctionType {
    Or,
}

impl JunctionType {
    /// Every choice, And first.
    pub const CHOICES: [Option<Self>; 2] = [None, Some(Self::Or)];

    pub const fn label(junction: Option<Self>) -> &'static str {
        match junction {
            None => "And",
            Some(Self::Or) => "Or",
        }
    }
}

/// Whether an element is drawn as its kind's symbol rather than a box. Unset is a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Notation {
    Symbol,
}

/// What an ArchiMate element has beyond the common fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchimateProps {
    /// A junction's type: unset is And.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub junction_type: Option<JunctionType>,
    /// Drawn as its kind's symbol, for a kind that has one: unset is a box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notation: Option<Notation>,
}

/// One of ArchiMate 4's eleven kinds of relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Relation {
    Composition,
    Aggregation,
    Assignment,
    Realization,
    Serving,
    Access,
    Influence,
    Triggering,
    Flow,
    Specialization,
    #[default]
    Association,
}

/// How a relationship's line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStyle {
    Solid,
    Dashed,
    Dotted,
}

impl Relation {
    /// Every kind, in ArchiMate 4's order: structural, dependency, dynamic, then other.
    pub const ALL: [Self; 11] = [
        Self::Aggregation,
        Self::Composition,
        Self::Assignment,
        Self::Realization,
        Self::Serving,
        Self::Access,
        Self::Influence,
        Self::Association,
        Self::Triggering,
        Self::Flow,
        Self::Specialization,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Composition => "Composition",
            Self::Aggregation => "Aggregation",
            Self::Assignment => "Assignment",
            Self::Realization => "Realization",
            Self::Serving => "Serving",
            Self::Access => "Access",
            Self::Influence => "Influence",
            Self::Triggering => "Triggering",
            Self::Flow => "Flow",
            Self::Specialization => "Specialization",
            Self::Association => "Association",
        }
    }

    /// As stored and in files.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Composition => "composition",
            Self::Aggregation => "aggregation",
            Self::Assignment => "assignment",
            Self::Realization => "realization",
            Self::Serving => "serving",
            Self::Access => "access",
            Self::Influence => "influence",
            Self::Triggering => "triggering",
            Self::Flow => "flow",
            Self::Specialization => "specialization",
            Self::Association => "association",
        }
    }

    /// The group it's listed under.
    pub const fn category(self) -> &'static str {
        match self {
            Self::Aggregation | Self::Composition | Self::Assignment | Self::Realization => {
                "Structural"
            }
            Self::Serving | Self::Access | Self::Influence | Self::Association => "Dependency",
            Self::Triggering | Self::Flow => "Dynamic",
            Self::Specialization => "Other",
        }
    }

    /// The groups the kinds are listed in, each with its kinds in ArchiMate 4's order.
    pub const GROUPS: [(&'static str, &'static [Self]); 4] = [
        (
            "Structural",
            &[
                Self::Aggregation,
                Self::Composition,
                Self::Assignment,
                Self::Realization,
            ],
        ),
        (
            "Dependency",
            &[
                Self::Serving,
                Self::Access,
                Self::Influence,
                Self::Association,
            ],
        ),
        ("Dynamic", &[Self::Triggering, Self::Flow]),
        ("Other", &[Self::Specialization]),
    ];

    pub const fn is_association(&self) -> bool {
        matches!(self, Self::Association)
    }
}

/// Which way an access relationship's data goes. Unset is Write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccessType {
    #[default]
    Write,
    Read,
    ReadWrite,
    None,
}

impl AccessType {
    /// Every choice, in the order offered.
    pub const ALL: [Self; 4] = [Self::Write, Self::Read, Self::ReadWrite, Self::None];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Write => "Write",
            Self::Read => "Read",
            Self::ReadWrite => "Read / Write",
            Self::None => "Unspecified",
        }
    }

    pub const fn is_write(&self) -> bool {
        matches!(self, Self::Write)
    }
}

/// A relationship: one of the eleven kinds, with its text, its multiplicities, and its line.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchimateArrow {
    /// Shown on the middle of the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// How the line is shaped. Unset means straight.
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
    /// How far along the line its text has been moved; unset, the middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_position: Option<u8>,
    /// The kind of relationship: unset is an association.
    #[serde(default, skip_serializing_if = "Relation::is_association")]
    pub relation_type: Relation,
    /// An access relationship's direction: unset is Write.
    #[serde(default, skip_serializing_if = "AccessType::is_write")]
    pub access_type: AccessType,
    /// An influence relationship's strength, such as `+` or `--`, shown before its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub influence_strength: Option<String>,
    /// Whether an association has a direction, shown by a half arrowhead.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub directed: bool,
    /// How many there are at its start, such as `1` or `0..*`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_multiplicity: Option<String>,
    /// How many there are at its end, such as `1..*` or `*`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_multiplicity: Option<String>,
}

impl ArchimateArrow {
    /// Its line's style and the shapes at its start and end, as ArchiMate 4 draws its kind.
    pub fn visual(&self) -> (LineStyle, Option<RelationEnd>, Option<RelationEnd>) {
        use LineStyle::{Dashed, Dotted, Solid};
        use RelationEnd as E;
        match self.relation_type {
            Relation::Composition => (Solid, Some(E::DiamondFilled), None),
            Relation::Aggregation => (Solid, Some(E::DiamondOpen), None),
            Relation::Assignment => (Solid, Some(E::Dot), Some(E::TriangleFilled)),
            Relation::Realization => (Dashed, None, Some(E::TriangleOpen)),
            Relation::Serving => (Solid, None, Some(E::OpenArrow)),
            Relation::Access => {
                let access = self.access_type;
                let reads = matches!(access, AccessType::Read | AccessType::ReadWrite);
                let writes = matches!(access, AccessType::Write | AccessType::ReadWrite);
                (
                    Dotted,
                    reads.then_some(E::OpenArrow),
                    writes.then_some(E::OpenArrow),
                )
            }
            Relation::Influence => (Dashed, None, Some(E::OpenArrow)),
            Relation::Triggering => (Solid, None, Some(E::TriangleFilled)),
            Relation::Flow => (Dashed, None, Some(E::TriangleFilled)),
            Relation::Specialization => (Solid, None, Some(E::TriangleOpen)),
            Relation::Association => (Solid, None, self.directed.then_some(E::HalfArrow)),
        }
    }

    /// Its line and ends drawn small, for a dropdown.
    pub fn preview(&self) -> LinePreview {
        let (line, start, end) = self.visual();
        let dash = match line {
            LineStyle::Solid => None,
            LineStyle::Dashed => Some((4.0, 2.5)),
            LineStyle::Dotted => Some((1.5, 2.5)),
        };
        LinePreview::new(dash, start, end)
    }

    /// The text on its line: an influence's strength before its label.
    pub fn shown_label(&self) -> Option<String> {
        let label = self
            .label
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty());
        let strength = (self.relation_type == Relation::Influence)
            .then_some(self.influence_strength.as_deref())
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        match (strength, label) {
            (Some(s), Some(l)) => Some(format!("{s} {l}")),
            (s, l) => s.or(l).map(str::to_owned),
        }
    }
}

/// The relationship drawn from an element of kind `source` to one of kind `target` unless
/// another is chosen, by ArchiMate 4's usual meanings within and across domains.
pub fn default_relation(source: ArchimateKind, target: ArchimateKind) -> Relation {
    let (src, dst) = (source, target);
    if src == K::Grouping {
        return Relation::Aggregation;
    }
    if src.aspect() == Aspect::Junction || dst.aspect() == Aspect::Junction {
        return Relation::Triggering;
    }
    let (sd, dd) = (src.domain(), dst.domain());
    if sd == Domain::Motivation && dd == Domain::Motivation {
        return Relation::Influence;
    }
    if dd == Domain::Motivation {
        return Relation::Realization;
    }
    if sd == Domain::Motivation {
        return Relation::Influence;
    }
    if sd == Domain::Implementation && dd != Domain::Implementation {
        return Relation::Realization;
    }
    if src == K::WorkPackage && dst == K::Deliverable {
        return Relation::Realization;
    }
    // Across the core domains, from technology up to strategy, the lower serves the higher.
    let rank = |d: Domain| match d {
        Domain::Technology => Some(0),
        Domain::Application => Some(1),
        Domain::Business => Some(2),
        Domain::Strategy => Some(3),
        _ => None,
    };
    if let (Some(s), Some(d)) = (rank(sd), rank(dd))
        && s < d
    {
        return if src.aspect() == Aspect::Passive && dst.aspect() == Aspect::Passive {
            Relation::Realization
        } else {
            Relation::Serving
        };
    }
    match (src.aspect(), dst.aspect()) {
        (Aspect::Active, Aspect::Behavior) => Relation::Assignment,
        (Aspect::Behavior, Aspect::Passive) => Relation::Access,
        (Aspect::Behavior, Aspect::Behavior) => {
            if src == K::Service || dst == K::Service {
                Relation::Serving
            } else {
                Relation::Triggering
            }
        }
        _ if src == dst => Relation::Composition,
        _ => Relation::Serving,
    }
}

/// The longest relationship label.
pub const LABEL_MAX: usize = 60;
/// The longest influence strength.
pub const INFLUENCE_MAX: usize = 12;
/// The longest multiplicity.
pub const MULTIPLICITY_MAX: usize = 12;

/// An element's size, on the 20 px grid.
pub const ELEMENT_SIZE: Size = Size::new(160.0, 80.0);
pub const MIN_SIZE: Size = Size::new(120.0, 60.0);
pub const GROUPING_SIZE: Size = Size::new(280.0, 180.0);
pub const JUNCTION_SIZE: Size = Size::new(20.0, 20.0);
/// The band along an element's top holding its name while it holds others.
pub const HEADER: f64 = 36.0;
/// The space an element keeps around what it holds.
pub const PADDING: f64 = 20.0;

/// Every kind, the order of the prototype's.
pub const ALL: &[ArchimateKind] = &[
    K::Grouping,
    K::Location,
    K::Role,
    K::Collaboration,
    K::Process,
    K::Function,
    K::Event,
    K::Service,
    K::Path,
    K::Junction,
    K::Stakeholder,
    K::Driver,
    K::Assessment,
    K::Goal,
    K::Outcome,
    K::Principle,
    K::Requirement,
    K::Meaning,
    K::Value,
    K::Resource,
    K::Capability,
    K::ValueStream,
    K::CourseOfAction,
    K::BusinessActor,
    K::BusinessInterface,
    K::BusinessObject,
    K::Product,
    K::ApplicationComponent,
    K::ApplicationInterface,
    K::DataObject,
    K::Node,
    K::Device,
    K::SystemSoftware,
    K::TechnologyInterface,
    K::CommunicationNetwork,
    K::DistributionNetwork,
    K::Artifact,
    K::Equipment,
    K::Facility,
    K::Material,
    K::WorkPackage,
    K::Deliverable,
    K::Plateau,
];

/// What a grouping, a location, or a plateau holds: anything but a grouping.
const HOLDS_ANY: &[ArchimateKind] = &[
    K::Location,
    K::Role,
    K::Collaboration,
    K::Process,
    K::Function,
    K::Event,
    K::Service,
    K::Path,
    K::Junction,
    K::Stakeholder,
    K::Driver,
    K::Assessment,
    K::Goal,
    K::Outcome,
    K::Principle,
    K::Requirement,
    K::Meaning,
    K::Value,
    K::Resource,
    K::Capability,
    K::ValueStream,
    K::CourseOfAction,
    K::BusinessActor,
    K::BusinessInterface,
    K::BusinessObject,
    K::Product,
    K::ApplicationComponent,
    K::ApplicationInterface,
    K::DataObject,
    K::Node,
    K::Device,
    K::SystemSoftware,
    K::TechnologyInterface,
    K::CommunicationNetwork,
    K::DistributionNetwork,
    K::Artifact,
    K::Equipment,
    K::Facility,
    K::Material,
    K::WorkPackage,
    K::Deliverable,
    K::Plateau,
];

/// What any other element holds, nested to show it's part of it: elements, but not groupings
/// or junctions.
const HOLDS_ELEMENTS: &[ArchimateKind] = &[
    K::Location,
    K::Role,
    K::Collaboration,
    K::Process,
    K::Function,
    K::Event,
    K::Service,
    K::Path,
    K::Stakeholder,
    K::Driver,
    K::Assessment,
    K::Goal,
    K::Outcome,
    K::Principle,
    K::Requirement,
    K::Meaning,
    K::Value,
    K::Resource,
    K::Capability,
    K::ValueStream,
    K::CourseOfAction,
    K::BusinessActor,
    K::BusinessInterface,
    K::BusinessObject,
    K::Product,
    K::ApplicationComponent,
    K::ApplicationInterface,
    K::DataObject,
    K::Node,
    K::Device,
    K::SystemSoftware,
    K::TechnologyInterface,
    K::CommunicationNetwork,
    K::DistributionNetwork,
    K::Artifact,
    K::Equipment,
    K::Facility,
    K::Material,
    K::WorkPackage,
    K::Deliverable,
    K::Plateau,
];

const fn entry(
    kind: ArchimateKind,
    label: &'static str,
    heading: Option<&'static str>,
) -> KindInfo<ArchimateKind> {
    let base = KindInfo {
        connects_to: ALL,
        palette_heading: heading,
        ..KindInfo::new(kind, label)
    };
    match kind {
        // A junction joins relationships: a small dot, holding nothing, in front.
        K::Junction => KindInfo {
            size: Some(JUNCTION_SIZE),
            layer: 2,
            ..base
        },
        _ => KindInfo {
            size: Some(if matches!(kind, K::Grouping) {
                GROUPING_SIZE
            } else {
                ELEMENT_SIZE
            }),
            min_size: Some(MIN_SIZE),
            resizable: Resizable::Both,
            can_contain: if matches!(kind, K::Grouping | K::Location | K::Plateau) {
                HOLDS_ANY
            } else {
                HOLDS_ELEMENTS
            },
            // A grouping is a frame; any other element is a box until it holds others.
            container_look: if matches!(kind, K::Grouping) {
                ContainerLook::Region
            } else {
                ContainerLook::Boxed
            },
            header: Some(HEADER),
            padding: Some(PADDING),
            layer: if matches!(kind, K::Grouping) { -2 } else { 0 },
            ..base
        },
    }
}

/// The palette: each domain under its heading, motivation and strategy last.
pub static PALETTE: [KindInfo<ArchimateKind>; 43] = [
    entry(K::Role, "Role", Some("Common")),
    entry(K::Collaboration, "Collaboration", None),
    entry(K::Path, "Path", None),
    entry(K::Process, "Process", None),
    entry(K::Function, "Function", None),
    entry(K::Service, "Service", None),
    entry(K::Event, "Event", None),
    entry(K::Grouping, "Grouping", None),
    entry(K::Location, "Location", None),
    entry(K::Junction, "Junction", None),
    entry(K::BusinessActor, "Business Actor", Some("Business")),
    entry(K::BusinessInterface, "Business Interface", None),
    entry(K::BusinessObject, "Business Object", None),
    entry(K::Product, "Product", None),
    entry(
        K::ApplicationComponent,
        "Application Component",
        Some("Application"),
    ),
    entry(K::ApplicationInterface, "Application Interface", None),
    entry(K::DataObject, "Data Object", None),
    entry(K::Node, "Node", Some("Technology")),
    entry(K::TechnologyInterface, "Technology Interface", None),
    entry(K::Device, "Device", None),
    entry(K::SystemSoftware, "System Software", None),
    entry(K::Equipment, "Equipment", None),
    entry(K::Facility, "Facility", None),
    entry(K::CommunicationNetwork, "Communication Network", None),
    entry(K::DistributionNetwork, "Distribution Network", None),
    entry(K::Artifact, "Artifact", None),
    entry(K::Material, "Material", None),
    entry(
        K::WorkPackage,
        "Work Package",
        Some("Implementation & Migration"),
    ),
    entry(K::Deliverable, "Deliverable", None),
    entry(K::Plateau, "Plateau", None),
    entry(K::Stakeholder, "Stakeholder", Some("Motivation")),
    entry(K::Driver, "Driver", None),
    entry(K::Assessment, "Assessment", None),
    entry(K::Goal, "Goal", None),
    entry(K::Outcome, "Outcome", None),
    entry(K::Principle, "Principle", None),
    entry(K::Requirement, "Requirement", None),
    entry(K::Meaning, "Meaning", None),
    entry(K::Value, "Value", None),
    entry(K::Resource, "Resource", Some("Strategy")),
    entry(K::Capability, "Capability", None),
    entry(K::ValueStream, "Value Stream", None),
    entry(K::CourseOfAction, "Course of Action", None),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_in_the_palette_once() {
        assert_eq!(ALL.len(), PALETTE.len());
        for kind in ALL {
            assert_eq!(
                PALETTE.iter().filter(|e| e.kind == *kind).count(),
                1,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn shapes_follow_aspect_and_domain() {
        assert_eq!(K::Goal.shape(None), ArchimateShape::Chamfered);
        assert_eq!(K::Process.shape(None), ArchimateShape::Rounded);
        assert_eq!(K::Node.shape(None), ArchimateShape::Square);
        assert_eq!(K::Junction.shape(None), ArchimateShape::JunctionAnd);
        assert_eq!(
            K::Junction.shape(Some(JunctionType::Or)),
            ArchimateShape::JunctionOr
        );
        assert_eq!(K::Grouping.shape(None), ArchimateShape::Grouping);
    }

    #[test]
    fn the_relationship_drawn_by_default_reads_as_archimate_means() {
        use Relation as R;
        for (source, target, relation) in [
            (K::Grouping, K::Node, R::Aggregation),
            (K::Junction, K::Process, R::Triggering),
            (K::Goal, K::Outcome, R::Influence),
            (K::ApplicationComponent, K::Requirement, R::Realization),
            (K::WorkPackage, K::ApplicationComponent, R::Realization),
            (K::Node, K::ApplicationComponent, R::Serving),
            (K::Artifact, K::DataObject, R::Realization),
            (K::BusinessActor, K::Process, R::Assignment),
            (K::Process, K::BusinessObject, R::Access),
            (K::Process, K::Event, R::Triggering),
            (K::Process, K::Service, R::Serving),
            (K::Node, K::Node, R::Composition),
            (K::BusinessObject, K::BusinessActor, R::Serving),
        ] {
            assert_eq!(
                default_relation(source, target),
                relation,
                "{source:?} → {target:?}"
            );
        }
    }

    #[test]
    fn each_relationship_has_its_line_and_ends() {
        let arrow = |relation_type| ArchimateArrow {
            relation_type,
            ..ArchimateArrow::default()
        };
        assert_eq!(
            arrow(Relation::Composition).visual(),
            (LineStyle::Solid, Some(RelationEnd::DiamondFilled), None)
        );
        assert_eq!(
            arrow(Relation::Realization).visual(),
            (LineStyle::Dashed, None, Some(RelationEnd::TriangleOpen))
        );
        let read_write = ArchimateArrow {
            access_type: AccessType::ReadWrite,
            ..arrow(Relation::Access)
        };
        assert_eq!(
            read_write.visual(),
            (
                LineStyle::Dotted,
                Some(RelationEnd::OpenArrow),
                Some(RelationEnd::OpenArrow)
            )
        );
        assert_eq!(arrow(Relation::Association).visual().2, None);
        let directed = ArchimateArrow {
            directed: true,
            ..ArchimateArrow::default()
        };
        assert_eq!(directed.visual().2, Some(RelationEnd::HalfArrow));
    }

    #[test]
    fn the_menus_groups_list_every_relationship_once_in_order() {
        let grouped: Vec<Relation> = Relation::GROUPS
            .iter()
            .flat_map(|(_, kinds)| kinds.iter().copied())
            .collect();
        assert_eq!(grouped, Relation::ALL);
        for (heading, kinds) in Relation::GROUPS {
            assert!(kinds.iter().all(|k| k.category() == heading));
        }
    }

    #[test]
    fn an_influences_strength_comes_before_its_label() {
        let arrow = ArchimateArrow {
            relation_type: Relation::Influence,
            influence_strength: Some("++".into()),
            label: Some("adds".into()),
            ..ArchimateArrow::default()
        };
        assert_eq!(arrow.shown_label().as_deref(), Some("++ adds"));
        // On another kind, the strength isn't shown.
        let serving = ArchimateArrow {
            relation_type: Relation::Serving,
            ..arrow
        };
        assert_eq!(serving.shown_label().as_deref(), Some("adds"));
    }

    #[test]
    fn stored_relationships_leave_out_their_defaults() {
        let json = serde_json::to_value(ArchimateArrow::default()).unwrap();
        assert_eq!(json, serde_json::json!({}));
        let access: ArchimateArrow = serde_json::from_value(serde_json::json!({
            "relationType": "access", "accessType": "read-write"
        }))
        .unwrap();
        assert_eq!(access.access_type, AccessType::ReadWrite);
    }
}
