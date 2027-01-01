//! The types of diagram there are, and what sets each apart: its names, sub types, and fields.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::{LineWeight, Noun};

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
    /// The states a thing can be in, such as an order, and the actions that take it from one
    /// to another.
    State,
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
            DiagramTypeId::Sequence => DiagramTypeId::State,
            DiagramTypeId::State => DiagramTypeId::HighLevelConceptual,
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
pub const ENTITY_ATTRIBUTES_FIELD: &str = "showEntityAttributes";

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
    pub const ALL: [Self; 11] = [
        Self::Conceptual,
        Self::DeployedComponent,
        Self::Physical,
        Self::C4,
        Self::Flowchart,
        Self::Sequence,
        Self::State,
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
            Self::State => "state",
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
            Self::State => "State",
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
                "Users, servers, databases, load balancers, firewalls, gateways, storage, and icons of your own in zones and networks"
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
            Self::State => {
                "The states a thing can be in, such as an order, with starts, ends, forks, joins, and groups laid over them"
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
            Self::State => "Transitions, each with its action; a state can lead to itself",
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

    /// What the type calls its arrows: C4 calls them relationships, a sequence diagram
    /// messages, and a state diagram transitions.
    pub const fn arrow_noun(self) -> Noun {
        match self {
            Self::C4 | Self::C4Model | Self::Archimate | Self::Erd => {
                Noun::new("relationship", "relationships")
            }
            Self::Sequence => Noun::new("message", "messages"),
            Self::State => Noun::new("transition", "transitions"),
            _ => Noun::new("arrow", "arrows"),
        }
    }

    /// How thick elements' lines are unless a diagram chooses otherwise: deployed component
    /// diagrams are drawn thin, and the C4, flowchart, sequence, state, and high level conceptual types,
    /// which came after the setting, medium.
    pub const fn default_line_weight(self) -> LineWeight {
        match self {
            Self::DeployedComponent => LineWeight::Thin,
            Self::Conceptual | Self::Physical => LineWeight::Thick,
            Self::C4
            | Self::Flowchart
            | Self::Sequence
            | Self::State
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

impl fmt::Display for DiagramTypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
