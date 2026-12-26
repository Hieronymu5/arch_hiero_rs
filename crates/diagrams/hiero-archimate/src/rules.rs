//! ArchiMate 4's rules: what each element can hold, the relationship drawn between two
//! kinds by default, how relationships are stored, and how they're checked and read out.

use hiero_core::arrow_path::distance_from_polyline;
use hiero_core::engine::{
    Conn, DiagramType, El, Engine, LabelPart, Laid, MovableLabel, validate_label, validate_length,
};
use hiero_core::file_check::{Field, FieldRule, LABEL_POSITION_FIELD};
use hiero_core::geometry::Point;
use hiero_core::model::{ConnectionId, DiagramTypeId, ElementId, KindInfo, NoColors};

use crate::model::{
    AccessType, Archimate, ArchimateArrow, ArchimateKind, ArchimateProps, INFLUENCE_MAX,
    JunctionType, LABEL_MAX, MULTIPLICITY_MAX, PALETTE, Relation, default_relation,
};

const ARROW_FIELDS: &[Field] = &[
    Field {
        key: "label",
        rule: FieldRule::Text {
            name: "Label",
            max: LABEL_MAX,
        },
    },
    LABEL_POSITION_FIELD,
    Field {
        key: "relationType",
        rule: FieldRule::OneOf {
            values: &[
                "composition",
                "aggregation",
                "assignment",
                "realization",
                "serving",
                "access",
                "influence",
                "triggering",
                "flow",
                "specialization",
            ],
            default: Some("association"),
        },
    },
    Field {
        key: "accessType",
        rule: FieldRule::OneOf {
            values: &["read", "read-write", "none"],
            default: Some("write"),
        },
    },
    Field {
        key: "influenceStrength",
        rule: FieldRule::Text {
            name: "Influence strength",
            max: INFLUENCE_MAX,
        },
    },
    Field {
        key: "directed",
        rule: FieldRule::True,
    },
    Field {
        key: "sourceMultiplicity",
        rule: FieldRule::Text {
            name: "Source multiplicity",
            max: MULTIPLICITY_MAX,
        },
    },
    Field {
        key: "targetMultiplicity",
        rule: FieldRule::Text {
            name: "Target multiplicity",
            max: MULTIPLICITY_MAX,
        },
    },
];

/// The diagram's field saying it shows each element's domain letter in its corner.
pub const DOMAIN_LETTERS: &str = hiero_core::model::DOMAIN_LETTERS_FIELD;

const JUNCTION_FIELDS: &[Field] = &[Field {
    key: "junctionType",
    rule: FieldRule::OneOf {
        values: &["or"],
        default: Some("and"),
    },
}];

const NOTATION_FIELDS: &[Field] = &[Field {
    key: "notation",
    rule: FieldRule::OneOf {
        values: &["symbol"],
        default: Some("box"),
    },
}];

fn trimmed(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// A relationship as stored: its text trimmed and left out when blank, and the fields only
/// its kind has (an access's direction, an influence's strength, an association's
/// direction) left out on the others, so every relationship has one spelling.
pub fn normalized_arrow(arrow: ArchimateArrow) -> ArchimateArrow {
    let relation = arrow.relation_type;
    ArchimateArrow {
        label: trimmed(arrow.label),
        access_type: if relation == Relation::Access {
            arrow.access_type
        } else {
            AccessType::Write
        },
        influence_strength: trimmed(arrow.influence_strength)
            .filter(|_| relation == Relation::Influence),
        directed: arrow.directed && relation == Relation::Association,
        source_multiplicity: trimmed(arrow.source_multiplicity),
        target_multiplicity: trimmed(arrow.target_multiplicity),
        ..arrow
    }
}

/// An element's properties as stored: a junction's type only on a junction, and the symbol
/// notation only on a kind with a symbol.
pub fn kept(kind: ArchimateKind, props: ArchimateProps) -> ArchimateProps {
    ArchimateProps {
        junction_type: props
            .junction_type
            .filter(|_| kind == ArchimateKind::Junction),
        notation: props.notation.filter(|_| kind.symbol().is_some()),
    }
}

/// Such as "Serving to Customer portal: shows", for the list of an element's relationships.
pub fn arrow_title(arrow: &ArchimateArrow, outgoing: bool, other: &str) -> String {
    let mut out = format!(
        "{} {} {other}",
        arrow.relation_type.label(),
        if outgoing { "to" } else { "from" }
    );
    if let Some(label) = arrow.shown_label() {
        out.push_str(&format!(": {label}"));
    }
    out
}

/// Such as "serving relationship to Portal", for screen readers.
fn relationship_details(eng: &Engine<Archimate>, element: &Laid<Archimate>) -> Vec<String> {
    let label = |id: &ElementId| eng.end_label(id);
    let kind = |c: &Conn<Archimate>| c.props.relation_type.label().to_lowercase();
    eng.connections()
        .iter()
        .filter_map(|c| {
            if c.source_id == *element.id() {
                Some(format!(
                    "{} relationship to {}",
                    kind(c),
                    label(&c.target_id)
                ))
            } else if c.target_id == *element.id() {
                Some(format!(
                    "{} relationship from {}",
                    kind(c),
                    label(&c.source_id)
                ))
            } else {
                None
            }
        })
        .collect()
}

impl DiagramType for Archimate {
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const ID: DiagramTypeId = DiagramTypeId::Archimate;
    type Kind = ArchimateKind;
    type Props = ArchimateProps;
    type Arrow = ArchimateArrow;
    type Colors = NoColors;

    const ARROW_FIELDS: &'static [Field] = ARROW_FIELDS;

    /// An association can be drawn to a flow, say, to say what flows.
    const ARROWS_ON_ARROWS: bool = true;

    /// The relationship between two elements whose line is nearest `point`, within a few
    /// pixels.
    fn arrow_at(eng: &Engine<Self>, point: Point) -> Option<ConnectionId> {
        const NEAR: f64 = 8.0;
        crate::scene::drawn_arrows(eng, eng.layout())
            .into_iter()
            .filter(|a| eng.element(&a.source_id).is_some() && eng.element(&a.target_id).is_some())
            .map(|a| {
                (
                    distance_from_polyline(&a.bend.geometry.polyline, point),
                    a.id,
                )
            })
            .filter(|(d, _)| *d <= NEAR)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// One on another relationship stays on it: its ends can't be dragged elsewhere.
    fn reconnectable(eng: &Engine<Self>, connection: &Conn<Self>) -> bool {
        eng.element(&connection.source_id).is_some() && eng.element(&connection.target_id).is_some()
    }

    hiero_core::arrow_route_methods!(ArchimateArrow);

    fn movable_labels(arrow: &ArchimateArrow) -> Vec<MovableLabel> {
        if arrow.shown_label().is_some() {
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

    fn label_position(arrow: &ArchimateArrow, part: LabelPart) -> Option<u8> {
        (part == LabelPart::Label).then_some(arrow.label_position)?
    }

    fn with_label_position(
        arrow: &ArchimateArrow,
        part: LabelPart,
        position: Option<u8>,
    ) -> ArchimateArrow {
        match part {
            LabelPart::Label => ArchimateArrow {
                label_position: position,
                ..arrow.clone()
            },
            LabelPart::Transformation => arrow.clone(),
        }
    }

    fn normalized_arrow(arrow: ArchimateArrow) -> ArchimateArrow {
        normalized_arrow(arrow)
    }

    fn palette() -> &'static [KindInfo<ArchimateKind>] {
        &PALETTE
    }

    fn file_fields(kind: ArchimateKind) -> &'static [Field] {
        if kind == ArchimateKind::Junction {
            JUNCTION_FIELDS
        } else if kind.symbol().is_some() {
            NOTATION_FIELDS
        } else {
            &[]
        }
    }

    /// An element in one that can't hold it, such as a grouping saved inside a node, is
    /// shown on its own.
    fn arrange(_eng: &Engine<Self>, elements: Vec<El<Self>>) -> Vec<El<Self>> {
        let kinds: std::collections::BTreeMap<ElementId, ArchimateKind> =
            elements.iter().map(|e| (e.id.clone(), e.kind)).collect();
        elements
            .into_iter()
            .map(|e| {
                let can_hold = e
                    .parent_id
                    .as_ref()
                    .and_then(|p| kinds.get(p))
                    .is_none_or(|parent| Self::info(*parent).can_contain.contains(&e.kind));
                if can_hold { e } else { e.with_parent(None) }
            })
            .collect()
    }

    /// Such as "Junction (or)".
    fn kind_description(_eng: &Engine<Self>, element: &Laid<Self>) -> String {
        if element.el.kind == ArchimateKind::Junction {
            format!(
                "Junction ({})",
                JunctionType::label(element.el.props.junction_type).to_lowercase()
            )
        } else {
            format!(
                "{} ({})",
                element.info.label,
                element.el.kind.domain().label().to_lowercase()
            )
        }
    }

    fn extra_details(eng: &Engine<Self>, element: &Laid<Self>) -> Vec<String> {
        relationship_details(eng, element)
    }

    /// The relationship ArchiMate 4 most often means between the two kinds, such as serving
    /// from a node to an application component.
    fn new_arrow(eng: &Engine<Self>, source: &ElementId, target: &ElementId) -> ArchimateArrow {
        match (eng.element(source), eng.element(target)) {
            (Some(s), Some(t)) => ArchimateArrow {
                relation_type: default_relation(s.kind, t.kind),
                ..ArchimateArrow::default()
            },
            _ => ArchimateArrow::default(),
        }
    }

    /// Such as "Serving relationship from Server to Portal".
    fn connection_name(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        let label = |id: &ElementId| eng.end_label(id);
        format!(
            "{} relationship from {} to {}",
            connection.props.relation_type.label(),
            label(&connection.source_id),
            label(&connection.target_id)
        )
    }

    fn arrow_added(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        format!("{} added.", Self::connection_name(eng, connection))
    }

    fn apply_element(
        eng: &mut Engine<Self>,
        id: &ElementId,
        with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        let props = kept(with.kind, with.props.clone());
        eng.apply_changes(id, El::<Self> { props, ..with }, parent_id);
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_label(&element.label)
    }

    fn validate_arrow(arrow: &ArchimateArrow) -> Result<(), String> {
        validate_length(
            "Label",
            arrow.label.as_deref().unwrap_or_default(),
            LABEL_MAX,
        )?;
        validate_length(
            "Influence strength",
            arrow.influence_strength.as_deref().unwrap_or_default(),
            INFLUENCE_MAX,
        )?;
        for (name, text) in [
            ("Source multiplicity", &arrow.source_multiplicity),
            ("Target multiplicity", &arrow.target_multiplicity),
        ] {
            validate_length(name, text.as_deref().unwrap_or_default(), MULTIPLICITY_MAX)?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests;
