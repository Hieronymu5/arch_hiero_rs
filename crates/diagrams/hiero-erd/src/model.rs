//! The entity relationship type, its kinds of element, and what its relationships have.

use hiero_core::arrow_path::{ConnectionAnchor, Routing};
use hiero_core::crows_foot::Cardinality;
use hiero_core::entity_attributes::EntityAttribute;
use hiero_core::geometry::{Point, Size};
use hiero_core::model::{KindInfo, Resizable};
use hiero_core::palette::FillColors;
use serde::{Deserialize, Serialize};

/// The entity relationship diagram type.
pub struct Erd;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErdKind {
    Table,
    /// A query kept as a table, drawn with a dashed border.
    View,
}

impl ErdKind {
    /// The fill of the band with its name, and its border.
    pub const fn colors(self) -> FillColors {
        match self {
            Self::Table => FillColors {
                fill: "#dae8fc",
                border: "#6c8ebf",
            },
            Self::View => FillColors {
                fill: "#d5e8d4",
                border: "#82b366",
            },
        }
    }

    pub const fn is_dashed(self) -> bool {
        matches!(self, Self::View)
    }
}

/// The most characters a relationship's text can have.
pub const LABEL_MAX: usize = 100;

/// What a table or view has beyond the common fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErdProps {
    /// Its attributes, in order, each drawn in a row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<EntityAttribute>,
}

/// What a new relationship joins: one row of its source to any number of its target's.
pub const DEFAULT_SOURCE: Cardinality = Cardinality::OneOnly;
pub const DEFAULT_TARGET: Cardinality = Cardinality::ZeroOrMany;

const fn default_source() -> Cardinality {
    DEFAULT_SOURCE
}

const fn default_target() -> Cardinality {
    DEFAULT_TARGET
}

fn is_default_source(cardinality: &Cardinality) -> bool {
    *cardinality == DEFAULT_SOURCE
}

fn is_default_target(cardinality: &Cardinality) -> bool {
    *cardinality == DEFAULT_TARGET
}

/// A relationship: how many rows it joins at each end, its text, and its line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relationship {
    /// Shown along the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// How many of its source's rows it joins. Unset means one and only one.
    #[serde(default = "default_source", skip_serializing_if = "is_default_source")]
    pub source_cardinality: Cardinality,
    /// How many of its target's rows it joins. Unset means zero or many.
    #[serde(default = "default_target", skip_serializing_if = "is_default_target")]
    pub target_cardinality: Cardinality,
    /// How the line is shaped. Unset means straight; a new one is elbowed.
    #[serde(default, skip_serializing_if = "Routing::is_straight")]
    pub routing: Routing,
    /// The corners the line passes through, set by hand, in canvas pixels, from its start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vertices: Vec<Point>,
    /// Where its start was moved to on its table's border. Unset means where it's routed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_anchor: Option<ConnectionAnchor>,
    /// Where its end was moved to on its table's border. Unset means where it's routed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_anchor: Option<ConnectionAnchor>,
    /// How far along the line its text has been moved; unset, the middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_position: Option<u8>,
}

impl Default for Relationship {
    fn default() -> Self {
        Self {
            label: None,
            source_cardinality: DEFAULT_SOURCE,
            target_cardinality: DEFAULT_TARGET,
            routing: Routing::Straight,
            vertices: Vec::new(),
            source_anchor: None,
            target_anchor: None,
            label_position: None,
        }
    }
}

const fn entry(kind: ErdKind, label: &'static str) -> KindInfo<ErdKind> {
    KindInfo {
        size: Some(Size::new(160.0, 60.0)),
        connects_to: &[ErdKind::Table, ErdKind::View],
        resizable: Resizable::Width,
        ..KindInfo::new(kind, label)
    }
}

pub static PALETTE: [KindInfo<ErdKind>; 2] =
    [entry(ErdKind::Table, "Table"), entry(ErdKind::View, "View")];

/// What agents can put in an element's and an arrow's `props`.
pub const PROPS_DOC: &str = concat!(
    "An entity relationship diagram shows a database's tables and views, each listing its attributes, joined by relationships with a crow's foot at each end for its cardinality. ",
    "Element props, for a table or a view: {attributes: [{name (≤ 80), type? (≤ 80, any text, such as \"int\" or \"varchar(255)\"), primaryKey?: true (PK, underlined, and always required), foreignKey?: true (FK), required?: true (omit when optional, shown with \"?\", or a primary key)}], in order; [] or omit for none}. ",
    "A new table starts with an id int primary key unless given its own attributes; a view starts with none. ",
    "Each attribute is a row 20 px tall under a 34 px band with the name, so a table's height always follows its attributes (34 + 20 each + 6) and only its width can be resized; it's never narrower than its text, and at least 160 wide unless resized. ",
    "A relationship usually runs from the table that is referred to, with its primary key, to the one with the foreign key. Two tables can have several, such as an order's billing and shipping address, and one can go from a table to itself, such as an employee's manager, drawn as a loop round its corner. ",
    "Arrow props: {sourceCardinality, targetCardinality: \"zero-or-one\" | \"many\" | \"one\" | \"one-only\" | \"zero-or-many\" | \"one-or-many\" (how many of that end's rows it joins; omit for one-only at the source and zero-or-many at the target), label (≤ 100, shown along the line), labelPosition (0–100 along the line; omit for the middle)}. ",
    "A new relationship has routing \"elbow\". ",
    hiero_core::arrow_routing_doc!(),
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relationship_leaves_out_its_usual_cardinalities() {
        let usual = Relationship::default();
        assert_eq!(serde_json::to_value(&usual).unwrap(), serde_json::json!({}));
        let read: Relationship = serde_json::from_value(serde_json::json!({
            "sourceCardinality": "zero-or-many", "targetCardinality": "one-only"
        }))
        .unwrap();
        assert_eq!(read.source_cardinality, Cardinality::ZeroOrMany);
        assert_eq!(
            serde_json::to_value(&read).unwrap(),
            serde_json::json!({
                "sourceCardinality": "zero-or-many", "targetCardinality": "one-only"
            })
        );
    }

    #[test]
    fn kinds_take_the_prototypes_colours() {
        let colors = |k: ErdKind| (k.colors().fill, k.colors().border);
        assert_eq!(colors(ErdKind::Table), ("#dae8fc", "#6c8ebf"));
        assert_eq!(colors(ErdKind::View), ("#d5e8d4", "#82b366"));
    }
}
