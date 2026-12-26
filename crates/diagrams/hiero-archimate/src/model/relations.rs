//! ArchiMate's relationships: their eleven kinds, how each is drawn, what an arrow keeps of one, and
//! the one a new arrow starts as.

use ArchimateKind as K;
use hiero_core::arrow_path::{ConnectionAnchor, Routing};
use hiero_core::arrow_style::{LinePreview, RelationEnd};
use hiero_core::geometry::Point;
use serde::{Deserialize, Serialize};

use super::{ArchimateKind, Aspect, Domain};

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

/// How a relationship's line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStyle {
    Solid,
    Dashed,
    Dotted,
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
