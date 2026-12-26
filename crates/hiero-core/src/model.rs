//! The diagram model: ids, elements, connections, element kinds, and colour schemes. Each
//! diagram type supplies its own kind enum `K`, element properties `P`, arrow properties `A`,
//! and colour scheme; this module holds what they share.

use std::collections::BTreeMap;
use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::geometry::Size;

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            /// A new random (v4 UUID) id.
            pub fn new_v4() -> Self {
                Self(uuid::Uuid::new_v4().to_string())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }
    };
}

id_type!(
    /// A diagram's id. Prototype files use UUIDs, but any non-empty string is accepted.
    DiagramId
);
id_type!(
    /// An element's id, unique within its diagram.
    ElementId
);
id_type!(
    /// An arrow's id, unique within its diagram.
    ConnectionId
);

/// The kinds of diagram that can be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramTypeId {
    Conceptual,
    DeployedComponent,
    Physical,
    /// The C4 model's diagrams: its sub type says which level, context, container, or
    /// component, a diagram shows.
    C4,
    /// A process mapped out step by step, free-form or in swimlanes.
    Flowchart,
    /// The messages participants send each other over time, one under the other.
    Sequence,
    /// A landscape at a glance: applications in groups, groups in groups, and wide arrows
    /// between them.
    HighLevelConceptual,
    /// A whole Structurizr workspace, kept as its `workspace` field: its model, as a tree, and
    /// the views drawn from it, rather than elements of its own.
    C4Model,
    /// An enterprise architecture in ArchiMate 4's notation: elements of its seven domains,
    /// nested to show what's part of what, and its eleven kinds of relationship.
    Archimate,
    /// A database's tables and views, with their attributes and keys, joined by relationships
    /// with a crow's foot at each end.
    Erd,
}

/// A kind of diagram within a type, such as a C4 diagram's level: it names the diagram, and
/// is chosen in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subtype {
    /// As stored and in files.
    pub id: &'static str,
    pub label: &'static str,
}

/// A C4 diagram's levels, the first the default.
const C4_SUBTYPES: &[Subtype] = &[
    Subtype {
        id: "context",
        label: "Context",
    },
    Subtype {
        id: "container",
        label: "Container",
    },
    Subtype {
        id: "component",
        label: "Component",
    },
    // The kinds of view Structurizr adds.
    Subtype {
        id: "landscape",
        label: "Landscape",
    },
    Subtype {
        id: "deployment",
        label: "Deployment",
    },
    Subtype {
        id: "dynamic",
        label: "Dynamic",
    },
];

/// Fails to build when a type is added to `DiagramTypeId` but not to `ALL`, so that `ALL`, and
/// every list sized by it (the registry's `types()`, the MCP server's `SPECS`), take it in too.
const _: () = {
    const fn listed(id: DiagramTypeId) -> bool {
        let mut i = 0;
        while i < DiagramTypeId::ALL.len() {
            if DiagramTypeId::ALL[i] as u8 == id as u8 {
                return true;
            }
            i += 1;
        }
        false
    }
    /// The type after `id`, round to the first: a new type fails this match until it has an
    /// arm, which puts it in the round that's checked below.
    const fn next(id: DiagramTypeId) -> DiagramTypeId {
        match id {
            DiagramTypeId::Conceptual => DiagramTypeId::DeployedComponent,
            DiagramTypeId::DeployedComponent => DiagramTypeId::Physical,
            DiagramTypeId::Physical => DiagramTypeId::C4,
            DiagramTypeId::C4 => DiagramTypeId::Flowchart,
            DiagramTypeId::Flowchart => DiagramTypeId::Sequence,
            DiagramTypeId::Sequence => DiagramTypeId::HighLevelConceptual,
            DiagramTypeId::HighLevelConceptual => DiagramTypeId::C4Model,
            DiagramTypeId::C4Model => DiagramTypeId::Archimate,
            DiagramTypeId::Archimate => DiagramTypeId::Erd,
            DiagramTypeId::Erd => DiagramTypeId::Conceptual,
        }
    }
    let mut id = DiagramTypeId::Conceptual;
    loop {
        assert!(
            listed(id),
            "a diagram type is missing from DiagramTypeId::ALL"
        );
        id = next(id);
        if id as u8 == DiagramTypeId::Conceptual as u8 {
            break;
        }
    }
};

/// Canonical keys for diagram-level fields stored in [`StoredDiagram::fields`](crate::stored::StoredDiagram::fields).
pub const COMPACT_FIELD: &str = "compact";
pub const STRUCTURIZR_VIEW_FIELD: &str = "structurizrView";
pub const WORKSPACE_FIELD: &str = "workspace";
pub const DOMAIN_LETTERS_FIELD: &str = "showDomainLetters";
pub const ENTITY_ATTRIBUTES_FIELD: &str = crate::entity_attributes::SHOW_ENTITY_ATTRIBUTES;

/// What kind of value a diagram-level field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagramFieldKind {
    /// A boolean toggle stored as `true` when on and omitted when off.
    BoolFlag,
    /// A structured JSON object omitted when empty/null.
    Object,
}

/// Declarative descriptor for a diagram-level field owned by a diagram type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiagramFieldSpec {
    pub key: &'static str,
    pub kind: DiagramFieldKind,
}

const C4_FIELDS: &[DiagramFieldSpec] = &[
    DiagramFieldSpec {
        key: COMPACT_FIELD,
        kind: DiagramFieldKind::BoolFlag,
    },
    DiagramFieldSpec {
        key: STRUCTURIZR_VIEW_FIELD,
        kind: DiagramFieldKind::Object,
    },
];

const C4_MODEL_FIELDS: &[DiagramFieldSpec] = &[DiagramFieldSpec {
    key: WORKSPACE_FIELD,
    kind: DiagramFieldKind::Object,
}];

const ARCHIMATE_FIELDS: &[DiagramFieldSpec] = &[DiagramFieldSpec {
    key: DOMAIN_LETTERS_FIELD,
    kind: DiagramFieldKind::BoolFlag,
}];

const CONCEPTUAL_FIELDS: &[DiagramFieldSpec] = &[DiagramFieldSpec {
    key: ENTITY_ATTRIBUTES_FIELD,
    kind: DiagramFieldKind::BoolFlag,
}];

impl DiagramTypeId {
    /// Every diagram type, in menu order.
    pub const ALL: [Self; 10] = [
        Self::Conceptual,
        Self::DeployedComponent,
        Self::Physical,
        Self::C4,
        Self::Flowchart,
        Self::Sequence,
        Self::HighLevelConceptual,
        Self::C4Model,
        Self::Archimate,
        Self::Erd,
    ];

    /// Every diagram type in the order they're offered to choose from: alphabetically by name.
    pub fn by_label() -> [Self; Self::ALL.len()] {
        let mut types = Self::ALL;
        types.sort_by_key(|t| t.label());
        types
    }

    /// The kinds of diagram of this type, the first the default. Empty for a type without.
    pub const fn subtypes(self) -> &'static [Subtype] {
        match self {
            Self::C4 => C4_SUBTYPES,
            _ => &[],
        }
    }

    /// The sub type `id` names, if this type has it.
    pub fn subtype(self, id: &str) -> Option<Subtype> {
        self.subtypes().iter().copied().find(|s| s.id == id)
    }

    /// The type's name with a diagram's sub type, such as "C4 - Container", or the type's own
    /// for a type without one.
    pub fn label_with(self, subtype: Option<&str>) -> String {
        let chosen = subtype
            .and_then(|id| self.subtype(id))
            .or_else(|| self.subtypes().first().copied());
        match chosen {
            Some(s) => format!("{} - {}", self.label(), s.label),
            None => self.label().to_owned(),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Conceptual => "conceptual",
            Self::DeployedComponent => "deployed-component",
            Self::Physical => "physical",
            Self::C4 => "c4",
            Self::Flowchart => "flowchart",
            Self::Sequence => "sequence",
            Self::HighLevelConceptual => "high-level-conceptual",
            Self::C4Model => "c4-model",
            Self::Archimate => "archimate",
            Self::Erd => "erd",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Conceptual => "Conceptual",
            Self::DeployedComponent => "Deployed Component",
            Self::Physical => "Physical",
            Self::C4 => "C4",
            Self::Flowchart => "Flowchart",
            Self::Sequence => "Sequence",
            Self::HighLevelConceptual => "Conceptual - High Level",
            Self::C4Model => "C4 Model",
            Self::Archimate => "ArchiMate 4",
            Self::Erd => "Entity Relationship",
        }
    }

    /// What a diagram of this type shows, for the lists of types `scripts/regen.sh` writes into
    /// the README, the architecture notes, and the agents' skill.
    pub const fn summary(self) -> &'static str {
        match self {
            Self::Conceptual => {
                "Actors, domains, applications, the components, processes, entities, and files in them, and jobs"
            }
            Self::DeployedComponent => {
                "Components in layers, such as network zones, with protocols, tech stacks, and instance counts"
            }
            Self::Physical => {
                "Users, servers, databases, load balancers, firewalls, gateways, and storage in zones and networks"
            }
            Self::C4 => {
                "The C4 model: people, systems, containers (websites, services, queues, databases, and more), and components, in boundaries. Its `subtype` (`context`, `container`, `component`, `landscape`, `deployment`, or `dynamic`) names the view"
            }
            Self::Flowchart => {
                "The steps of a process, its decisions, starts, and ends, with optional swimlanes"
            }
            Self::Sequence => {
                "Participants in a row, and the messages between them in time order, with activations and notes"
            }
            Self::HighLevelConceptual => {
                "A landscape at a glance: blocks in groups, groups in groups or empty, each with its own color, font size, and border"
            }
            Self::C4Model => {
                "A whole Structurizr workspace: one model, every view drawn from it (context, each system's containers, each container's components, each environment's deployment), with no elements of its own"
            }
            Self::Archimate => {
                "An enterprise architecture in ArchiMate 4: elements of its seven domains, nested to show what's part of what"
            }
            Self::Erd => {
                "A database: tables and views, each listing its attributes with types and keys"
            }
        }
    }

    /// What this type's arrows are, for the same lists.
    pub const fn arrows_summary(self) -> &'static str {
        match self {
            Self::Conceptual => {
                "Labelled, with a connector (interface), manual or automated, one- or two-way"
            }
            Self::DeployedComponent => "None",
            Self::Physical => "Protocol and port",
            Self::C4 => "Relationships: dashed, with a description and technology",
            Self::Flowchart => "Flows, with a label such as Yes or No",
            Self::Sequence => "Messages, to another participant or the same one",
            Self::HighLevelConceptual => "Wide arrows, one way or both",
            Self::C4Model => "In its model",
            Self::Archimate => "ArchiMate's eleven kinds of relationship",
            Self::Erd => {
                "Relationships with a cardinality (crow's foot) at each end; a table can relate to itself"
            }
        }
    }

    /// Whether diagrams of this type have arrows. Deployed component diagrams don't, and a C4
    /// model's are in its workspace.
    pub const fn has_arrows(self) -> bool {
        !matches!(self, Self::DeployedComponent | Self::C4Model)
    }

    /// Whether diagrams of this type keep a Structurizr workspace in place of elements of their
    /// own: a C4 model.
    pub const fn keeps_workspace(self) -> bool {
        matches!(self, Self::C4Model)
    }

    /// Declarative descriptors for the diagram-level fields the type owns beyond the common
    /// diagram metadata.
    pub const fn diagram_field_specs(self) -> &'static [DiagramFieldSpec] {
        match self {
            Self::C4 => C4_FIELDS,
            Self::C4Model => C4_MODEL_FIELDS,
            Self::Archimate => ARCHIMATE_FIELDS,
            Self::Conceptual => CONCEPTUAL_FIELDS,
            _ => &[],
        }
    }

    /// The diagram-level fields the type has of its own, beyond those every diagram has, as a
    /// file names them: a C4 diagram's `compact` and `structurizrView` (see
    /// [`StoredDiagram::fields`](crate::stored::StoredDiagram::fields)).
    pub const fn diagram_fields(self) -> &'static [&'static str] {
        match self {
            Self::C4 => &[COMPACT_FIELD, STRUCTURIZR_VIEW_FIELD],
            Self::C4Model => &[WORKSPACE_FIELD],
            Self::Archimate => &[DOMAIN_LETTERS_FIELD],
            Self::Conceptual => &[ENTITY_ATTRIBUTES_FIELD],
            _ => &[],
        }
    }

    /// Whether the type's tags hold its arrows rather than its elements, as a sequence
    /// diagram's messages: its participants are in no tag, and show throughout.
    pub const fn tags_hold_arrows(self) -> bool {
        matches!(self, Self::Sequence)
    }

    /// What the type calls its arrows: C4 calls them relationships, and a sequence diagram
    /// messages.
    pub const fn arrow_noun(self) -> Noun {
        match self {
            Self::C4 | Self::C4Model | Self::Archimate | Self::Erd => {
                Noun::new("relationship", "relationships")
            }
            Self::Sequence => Noun::new("message", "messages"),
            _ => Noun::new("arrow", "arrows"),
        }
    }

    /// How thick elements' lines are unless a diagram chooses otherwise: deployed component
    /// diagrams are drawn thin, and the C4, flowchart, sequence, and high level conceptual types,
    /// which came after the setting, medium.
    pub const fn default_line_weight(self) -> LineWeight {
        match self {
            Self::DeployedComponent => LineWeight::Thin,
            Self::Conceptual | Self::Physical => LineWeight::Thick,
            Self::C4
            | Self::Flowchart
            | Self::Sequence
            | Self::HighLevelConceptual
            | Self::C4Model
            | Self::Archimate
            | Self::Erd => LineWeight::Medium,
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.as_str() == text)
    }
}

/// What an arrow carries, shown as an icon beside its start: an e-mail (an envelope) or a file
/// (a page). `None`, the default, shows nothing and is left out when stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArrowPayload {
    #[default]
    None,
    Email,
    File,
}

impl ArrowPayload {
    /// Every payload, in the order offered.
    pub const ALL: [Self; 3] = [Self::None, Self::Email, Self::File];

    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Email => "E-mail",
            Self::File => "File",
        }
    }

    /// Such as "an e-mail", as read out.
    pub const fn spoken(self) -> &'static str {
        match self {
            Self::None => "nothing shown",
            Self::Email => "an e-mail",
            Self::File => "a file",
        }
    }
}

/// How thick elements' lines are drawn: their borders, outlines, figures, and the boxes and
/// tags on arrows, all alike. Arrows' lines keep their own width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineWeight {
    Thin,
    Medium,
    Thick,
}

impl LineWeight {
    pub const ALL: [Self; 3] = [Self::Thin, Self::Medium, Self::Thick];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Medium => "medium",
            Self::Thick => "thick",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Thin => "Thin",
            Self::Medium => "Medium",
            Self::Thick => "Thick",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.as_str() == text)
    }

    /// The width of every line it applies to.
    pub const fn width(self) -> f64 {
        match self {
            Self::Thin => 1.0,
            Self::Medium => 1.5,
            Self::Thick => 2.0,
        }
    }
}

impl fmt::Display for DiagramTypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Serialises whole-number coordinates without a decimal point, as the prototype's JSON has
/// them, so files and agents see `40` rather than `40.0`.
pub mod num {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &f64, s: S) -> Result<S::Ok, S::Error> {
        if value.fract() == 0.0 && value.abs() < 9e15 {
            s.serialize_i64(*value as i64)
        } else {
            s.serialize_f64(*value)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        f64::deserialize(d)
    }

    pub mod opt {
        use serde::{Deserialize, Deserializer, Serializer};

        pub fn serialize<S: Serializer>(value: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
            match value {
                Some(v) => super::serialize(v, s),
                None => s.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
            Option::<f64>::deserialize(d)
        }
    }
}

/// An element placed on a diagram. Positions are canvas pixels from the top-left corner.
/// `K` is the diagram type's kinds and `P` its per-element properties, flattened into the
/// same JSON object as the common fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Element<K, P> {
    pub id: ElementId,
    pub kind: K,
    /// The element's name, shown in bold. Starts as the kind's label.
    pub label: String,
    /// Shown under the name for kinds with a description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Id of the container element this element sits in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<ElementId>,
    /// The diagram this element opens: a more detailed diagram of what it stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_diagram_id: Option<DiagramId>,
    /// The ids of the diagram's tags the element is in, each once, in the order of the
    /// diagram's tags. It shows while any of them does; one in no tag always shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(flatten)]
    pub props: P,
    /// Size set by resizing. Unset means the kind's natural size.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "num::opt")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "num::opt")]
    pub height: Option<f64>,
    #[serde(with = "num")]
    pub x: f64,
    #[serde(with = "num")]
    pub y: f64,
}

impl<K, P> Element<K, P> {
    /// The element with `parent_id` set, or cleared.
    pub fn with_parent(mut self, parent_id: Option<ElementId>) -> Self {
        self.parent_id = parent_id;
        self
    }
}

/// An arrow drawn from one element to another, with the diagram type's arrow properties `A`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection<A> {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    /// The ids of the diagram's tags the arrow is in, each once, in the order of the diagram's
    /// tags, where tags hold arrows rather than elements, as a sequence diagram's messages: see
    /// [`DiagramTypeId::tags_hold_arrows`]. It shows while any of them does; one in no tag
    /// always shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(flatten)]
    pub props: A,
}

/// How a container is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerLook {
    /// A filled region with its name as a header, such as a domain.
    Region,
    /// Looks like any other box until it holds elements, when its text moves to the top.
    Boxed,
}

/// Whether elements of a kind can be resized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resizable {
    No,
    Both,
    /// Across only, from handles on the left and right ends, such as a section.
    Width,
}

/// A kind of element that can be placed on a diagram: what every diagram type's editor
/// understands. Each type keeps its own extra settings in its own tables.
#[derive(Debug, Clone, Copy)]
pub struct KindInfo<K: 'static> {
    pub kind: K,
    pub label: &'static str,
    /// Whether elements of this kind show a description under their name.
    pub has_description: bool,
    /// Size in pixels. Unset means `DEFAULT_ELEMENT_SIZE`.
    pub size: Option<Size>,
    /// Kinds of element this kind can hold. Containers grow to fit what they hold.
    pub can_contain: &'static [K],
    pub container_look: ContainerLook,
    /// Height of a container's header. Unset means `CONTAINER_HEADER`.
    pub header: Option<f64>,
    /// Space a container keeps below what it holds, on top of its padding.
    pub footer: Option<f64>,
    /// Gap a container keeps around what it holds. Unset means `CONTAINER_PADDING`.
    pub padding: Option<f64>,
    /// Whether it can be resized. Containers always can.
    pub resizable: Resizable,
    /// The smallest a resizable element of this kind can be made, such as one that starts
    /// shorter than other elements. Unset means `MIN_ELEMENT_SIZE`, or `MIN_CONTAINER_SIZE` for
    /// a region.
    pub min_size: Option<Size>,
    /// Drawing order for elements not in a container: lower layers behind higher ones.
    pub layer: i32,
    /// Kinds of element this kind can draw arrows to.
    pub connects_to: &'static [K],
    /// A heading the palette shows above this entry, starting a group of entries, such as a
    /// C4 diagram's "Containers".
    pub palette_heading: Option<&'static str>,
    /// The entry's text in the palette, and the name of an element added from it, when it
    /// differs from the kind's label, such as a C4 boundary's "System" under "Boundaries".
    pub palette_label: Option<&'static str>,
    /// Left out of the palette, such as a C4 deployment node, which only a deployment diagram
    /// offers: elements of its kind are still drawn and edited as any other's. Such entries go
    /// after the others, so theirs keep their shortcuts.
    pub palette_hidden: bool,
}

impl<K: Copy> KindInfo<K> {
    /// A kind with the usual settings: a plain, unresizable box of the default size.
    pub const fn new(kind: K, label: &'static str) -> Self {
        Self {
            kind,
            label,
            has_description: false,
            size: None,
            can_contain: &[],
            container_look: ContainerLook::Region,
            header: None,
            footer: None,
            padding: None,
            resizable: Resizable::No,
            min_size: None,
            layer: 0,
            connects_to: &[],
            palette_heading: None,
            palette_label: None,
            palette_hidden: false,
        }
    }

    /// The entry's text in the palette.
    pub fn entry_label(&self) -> &'static str {
        self.palette_label.unwrap_or(self.label)
    }

    pub fn size(&self) -> Size {
        self.size.unwrap_or(crate::layout::DEFAULT_ELEMENT_SIZE)
    }

    pub fn header(&self) -> f64 {
        self.header.unwrap_or(crate::layout::CONTAINER_HEADER)
    }

    pub fn padding(&self) -> f64 {
        self.padding.unwrap_or(crate::layout::CONTAINER_PADDING)
    }

    pub fn footer(&self) -> f64 {
        self.footer.unwrap_or(0.0)
    }
}

/// A diagram's colours: a struct of `#rrggbb` strings with defaults, edited generically
/// through `FIELDS` and stored as the values that differ from the defaults.
pub trait ColorScheme:
    Clone + Default + PartialEq + fmt::Debug + Serialize + DeserializeOwned + Send + Sync + 'static
{
    /// Every colour's key (as serialised) and label, in the order offered.
    const FIELDS: &'static [(&'static str, &'static str)];

    /// The defaults with `overrides` applied. Unknown keys and malformed colours are ignored.
    fn from_overrides(overrides: &BTreeMap<String, String>) -> Self {
        let mut value = serde_json::to_value(Self::default()).unwrap_or_default();
        if let Some(map) = value.as_object_mut() {
            for (key, color) in overrides {
                if map.contains_key(key) && crate::color::is_hex_color(color) {
                    map.insert(key.clone(), serde_json::Value::String(color.to_lowercase()));
                }
            }
        }
        serde_json::from_value(value).unwrap_or_default()
    }

    /// The colours that differ from the defaults.
    fn overrides(&self) -> BTreeMap<String, String> {
        let defaults = Self::default();
        Self::FIELDS
            .iter()
            .filter_map(|(key, _)| {
                let mine = self.get(key)?;
                (Some(mine.clone()) != defaults.get(key)).then(|| ((*key).to_owned(), mine))
            })
            .collect()
    }

    fn get(&self, key: &str) -> Option<String> {
        serde_json::to_value(self)
            .ok()?
            .get(key)?
            .as_str()
            .map(str::to_owned)
    }

    fn set(&mut self, key: &str, color: &str) {
        let mut overrides = self.overrides();
        overrides.insert(key.to_owned(), color.to_owned());
        *self = Self::from_overrides(&overrides);
    }
}

/// The colour scheme of a diagram type without custom colours.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NoColors {}

impl ColorScheme for NoColors {
    const FIELDS: &'static [(&'static str, &'static str)] = &[];
}

/// The properties of an element or arrow with nothing beyond the common fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NoProps {}

/// A diagram's name, type, description, and dates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramMeta {
    pub id: DiagramId,
    #[serde(rename = "type")]
    pub diagram_type: DiagramTypeId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// RFC 3339 UTC.
    pub created_at: String,
    pub updated_at: String,
}

/// The current time as RFC 3339 UTC with milliseconds, as the prototype's `toISOString`.
pub fn now_rfc3339() -> String {
    jiff::Timestamp::now()
        .round(jiff::TimestampRound::new().smallest(jiff::Unit::Millisecond))
        .map_or_else(|_| jiff::Timestamp::now().to_string(), |t| t.to_string())
}

/// The longest diagram name, and description.
pub const NAME_MAX: usize = 100;
pub const DESCRIPTION_MAX: usize = 1000;

/// Checks a diagram's name, returning the message to show when it isn't valid.
pub fn validate_name(name: &str) -> Result<(), &'static str> {
    if name.trim().is_empty() {
        Err("Enter a name.")
    } else if name.chars().count() > NAME_MAX {
        Err("Name must be 100 characters or fewer.")
    } else {
        Ok(())
    }
}

/// Checks a diagram's description, returning the message to show when it isn't valid.
pub fn validate_description(description: &str) -> Result<(), &'static str> {
    if description.chars().count() > DESCRIPTION_MAX {
        Err("Description must be 1000 characters or fewer.")
    } else {
        Ok(())
    }
}

/// A word in its singular and plural, in lower case, such as "arrow" and "arrows".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Noun {
    pub one: &'static str,
    pub many: &'static str,
}

impl Noun {
    pub const fn new(one: &'static str, many: &'static str) -> Self {
        Self { one, many }
    }

    /// The singular after "a" or "an", such as "an arrow".
    pub fn with_article(self) -> String {
        let an = self.one.starts_with(['a', 'e', 'i', 'o', 'u']);
        format!("{} {}", if an { "an" } else { "a" }, self.one)
    }

    /// The singular after "A" or "An", to start a sentence, such as "An arrow".
    pub fn with_capital_article(self) -> String {
        capitalized(&self.with_article())
    }

    /// The singular with a capital, such as "Arrow", to start a sentence or a button.
    pub fn one_capitalized(self) -> String {
        capitalized(self.one)
    }

    /// The plural with a capital, such as "Arrows", for a heading.
    pub fn many_capitalized(self) -> String {
        capitalized(self.many)
    }
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
