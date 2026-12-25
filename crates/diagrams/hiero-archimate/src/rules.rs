//! ArchiMate 4's rules: what each element can hold, the relationship drawn between two
//! kinds by default, how relationships are stored, and how they're checked and read out.

use hiero_core::arrow_path::ArrowRoute;
use hiero_core::arrow_path::distance_from_polyline;
use hiero_core::engine::{
    Conn, DiagramType, El, Engine, LabelPart, Laid, MovableLabel, validate_label, validate_length,
};
use hiero_core::file_check::{
    Field, FieldRule, LABEL_POSITION_FIELD, ROUTING_FIELD, SOURCE_ANCHOR_FIELD,
    TARGET_ANCHOR_FIELD, VERTICES_FIELD,
};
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
    ROUTING_FIELD,
    VERTICES_FIELD,
    SOURCE_ANCHOR_FIELD,
    TARGET_ANCHOR_FIELD,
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
pub const DOMAIN_LETTERS: &str = "showDomainLetters";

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

    fn arrow_route(arrow: &ArchimateArrow) -> Option<ArrowRoute> {
        Some(ArrowRoute {
            routing: arrow.routing,
            vertices: arrow.vertices.clone(),
            source_anchor: arrow.source_anchor,
            target_anchor: arrow.target_anchor,
        })
    }

    fn with_arrow_route(arrow: &ArchimateArrow, route: ArrowRoute) -> ArchimateArrow {
        ArchimateArrow {
            routing: route.routing,
            vertices: route.vertices,
            source_anchor: route.source_anchor,
            target_anchor: route.target_anchor,
            ..arrow.clone()
        }
    }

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

    /// Whether it shows its elements' domain letters: `true`, or left out.
    fn check_file_diagram(
        diagram: &serde_json::Map<String, serde_json::Value>,
        _elements: &[serde_json::Value],
    ) -> Result<(), String> {
        match diagram.get(DOMAIN_LETTERS) {
            None | Some(serde_json::Value::Bool(true)) => Ok(()),
            Some(_) => Err(format!(
                "The diagram: “{DOMAIN_LETTERS}” must be true, or left out when it's false."
            )),
        }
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
pub(crate) mod tests {
    use super::*;
    use hiero_core::geometry::Point;
    use hiero_core::model::Element;
    use hiero_core::text::EstimateText;

    static ESTIMATE: EstimateText = EstimateText;

    pub(crate) fn engine() -> Engine<Archimate> {
        let mut n = 0;
        Engine::new(Vec::new(), Vec::new(), NoColors {})
            .with_measure(&ESTIMATE)
            .with_ids(move || {
                n += 1;
                format!("id{n}")
            })
    }

    pub(crate) fn add(e: &mut Engine<Archimate>, kind: ArchimateKind, at: (f64, f64)) -> ElementId {
        // Free-standing, not in what's selected.
        e.clear_selection();
        e.add_at_free_position(kind);
        let id = e.elements().last().unwrap().id.clone();
        e.replace(&id, |el| Element {
            x: at.0,
            y: at.1,
            ..el
        });
        id
    }

    #[test]
    fn a_new_relationship_is_the_one_archimate_means_between_its_kinds() {
        let mut e = engine();
        let node = add(&mut e, ArchimateKind::Node, (40.0, 40.0));
        let app = add(&mut e, ArchimateKind::ApplicationComponent, (400.0, 40.0));
        assert!(e.add_connection(&node, &app).is_some());
        let made = e.connections().last().unwrap();
        assert_eq!(made.props.relation_type, Relation::Serving);
        assert_eq!(
            Archimate::connection_name(&e, made),
            "Serving relationship from Node to Application Component"
        );
    }

    #[test]
    fn an_element_holds_others_but_not_a_grouping() {
        let mut e = engine();
        let node = add(&mut e, ArchimateKind::Node, (40.0, 40.0));
        let grouping = add(&mut e, ArchimateKind::Grouping, (600.0, 40.0));
        let software = add(&mut e, ArchimateKind::SystemSoftware, (900.0, 40.0));
        for (child, parent) in [(&software, &node), (&grouping, &node)] {
            e.replace(child, |el| el.with_parent(Some(parent.clone())));
        }
        assert_eq!(
            e.element(&software).unwrap().parent_id.as_ref(),
            Some(&node)
        );
        assert_eq!(e.element(&grouping).unwrap().parent_id, None);
        // The node's grown to hold it, below its name.
        let node_rect = e.laid(&node).unwrap().rect;
        let soft_rect = e.laid(&software).unwrap().rect;
        assert!(
            node_rect.contains_rect(&soft_rect),
            "{node_rect:?} {soft_rect:?}"
        );
        let _ = Point::default();
    }

    #[test]
    fn a_relationship_can_end_on_another_and_goes_with_it() {
        let mut e = engine();
        let a = add(&mut e, ArchimateKind::Process, (40.0, 40.0));
        let b = add(&mut e, ArchimateKind::Process, (400.0, 40.0));
        let data = add(&mut e, ArchimateKind::BusinessObject, (220.0, 300.0));
        let flow = e.add_connection(&a, &b).unwrap();
        let on_flow = ElementId(flow.0.clone());
        // Offered in the panel after the elements, and dropped onto its line.
        e.select(&data);
        let options = e.arrow_target_options();
        assert!(
            options
                .iter()
                .any(|(id, label)| *id == on_flow && label == "Relationship: Process → Process")
        );
        assert_eq!(
            e.connect_target_at(&data, Point::new(280.0, 80.0)),
            Some(on_flow.clone())
        );
        let association = e.add_connection(&data, &on_flow).unwrap();
        let made = e.connection(&association).unwrap();
        assert_eq!(made.props.relation_type, Relation::Association);
        assert_eq!(
            Archimate::connection_name(&e, made),
            "Association relationship from Business Object to Relationship: Process → Process"
        );
        // Not to a relationship it's already on, nor from one end of it to itself.
        assert!(!e.can_connect(&a, &on_flow));
        // Removing the flow removes what's on it.
        e.remove_connection(&flow);
        assert!(e.connections().is_empty());
    }

    #[test]
    fn corners_move_with_relationships_whose_ends_move_together() {
        use hiero_core::arrow_path::{ArrowRoute, Routing};
        let mut e = engine();
        let a = add(&mut e, ArchimateKind::Process, (40.0, 40.0));
        let b = add(&mut e, ArchimateKind::Process, (400.0, 40.0));
        let data = add(&mut e, ArchimateKind::BusinessObject, (220.0, 300.0));
        let flow = e.add_connection(&a, &b).unwrap();
        let on_flow = e.add_connection(&data, &ElementId(flow.0.clone())).unwrap();
        let bend = |e: &mut Engine<Archimate>, id: &ConnectionId, at: (f64, f64)| {
            let route = ArrowRoute {
                routing: Routing::Elbow,
                vertices: vec![Point::new(at.0, at.1)],
                ..ArrowRoute::default()
            };
            e.set_arrow_route(id, route, "bend");
        };
        bend(&mut e, &flow, (300.0, 10.0));
        bend(&mut e, &on_flow, (260.0, 200.0));
        let corner = |e: &Engine<Archimate>, id: &ConnectionId| {
            e.route_of(e.connection(id).unwrap()).vertices[0]
        };
        // All three moved together: both relationships' corners go with them, the one on the
        // flow too.
        e.select(&a);
        e.toggle_selected(&b, None);
        e.toggle_selected(&data, None);
        let placements = e.group_placements(Point::new(40.0, 60.0));
        // While dragged, as drawn.
        let after = e.preview_placements(&placements);
        let shifts = e.moved_arrow_shifts(e.layout(), &after);
        assert_eq!(shifts.get(&flow), Some(&Point::new(40.0, 60.0)));
        assert_eq!(shifts.get(&on_flow), Some(&Point::new(40.0, 60.0)));
        e.commit_group_move(&placements);
        assert_eq!(corner(&e, &flow), Point::new(340.0, 70.0));
        assert_eq!(corner(&e, &on_flow), Point::new(300.0, 260.0));
        // One end alone: the corners stay where they were set.
        e.clear_selection();
        e.replace(&a, |el| Element {
            x: el.x + 100.0,
            ..el
        });
        assert_eq!(corner(&e, &flow), Point::new(340.0, 70.0));
        assert_eq!(corner(&e, &on_flow), Point::new(300.0, 260.0));
    }

    #[test]
    fn corners_move_with_a_relationship_inside_a_moved_grouping() {
        use hiero_core::arrow_path::{ArrowRoute, Routing};
        let mut e = engine();
        let group = add(&mut e, ArchimateKind::Grouping, (0.0, 0.0));
        e.commit_resize(
            &group,
            hiero_core::geometry::Rect::new(0.0, 0.0, 600.0, 300.0),
        );
        let a = add(&mut e, ArchimateKind::Process, (40.0, 60.0));
        let b = add(&mut e, ArchimateKind::Process, (400.0, 60.0));
        for id in [&a, &b] {
            e.replace(id, |el| Element {
                parent_id: Some(group.clone()),
                ..el
            });
        }
        let flow = e.add_connection(&a, &b).unwrap();
        let route = ArrowRoute {
            routing: Routing::Elbow,
            vertices: vec![Point::new(300.0, 200.0)],
            ..ArrowRoute::default()
        };
        e.set_arrow_route(&flow, route, "bend");
        let laid = e.laid(&group).unwrap().clone();
        let placement = e.move_placement(&laid, Point::new(100.0, 40.0));
        e.commit_move(&group, placement);
        assert_eq!(
            e.laid(&a).unwrap().rect.position(),
            Point::new(140.0, 100.0)
        );
        let corner = e.route_of(e.connection(&flow).unwrap()).vertices[0];
        assert_eq!(corner, Point::new(400.0, 240.0));
    }

    #[test]
    fn removing_an_element_removes_what_is_on_its_relationships() {
        let mut e = engine();
        let a = add(&mut e, ArchimateKind::Process, (40.0, 40.0));
        let b = add(&mut e, ArchimateKind::Process, (400.0, 40.0));
        let data = add(&mut e, ArchimateKind::BusinessObject, (220.0, 300.0));
        let flow = e.add_connection(&a, &b).unwrap();
        e.add_connection(&data, &ElementId(flow.0)).unwrap();
        e.base_remove(&a);
        assert!(e.connections().is_empty());
    }

    #[test]
    fn a_relationship_keeps_only_the_fields_its_kind_has() {
        let stored = normalized_arrow(ArchimateArrow {
            relation_type: Relation::Serving,
            access_type: AccessType::Read,
            influence_strength: Some("+".into()),
            directed: true,
            label: Some("  ".into()),
            source_multiplicity: Some(" 1 ".into()),
            ..ArchimateArrow::default()
        });
        assert_eq!(
            stored,
            ArchimateArrow {
                relation_type: Relation::Serving,
                source_multiplicity: Some("1".into()),
                ..ArchimateArrow::default()
            }
        );
    }
}
