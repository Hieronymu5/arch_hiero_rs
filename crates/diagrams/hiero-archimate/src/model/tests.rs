use super::*;
use hiero_core::arrow_style::RelationEnd;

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
