use super::*;
use crate::model::{DEFAULT_SOURCE, DEFAULT_TARGET};
use hiero_core::crows_foot::Cardinality;
use hiero_core::engine::ArrowEnd;
use hiero_core::geometry::Point;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

/// Two tables, "person" and "team", without attributes.
fn engine() -> Engine<Erd> {
    let mut n = 0;
    Engine::new(
        serde_json::from_value(serde_json::json!([
            { "id": "person", "kind": "table", "label": "person", "x": 100, "y": 100 },
            { "id": "team", "kind": "table", "label": "team", "x": 500, "y": 100 },
        ]))
        .unwrap(),
        Vec::new(),
        NoColors {},
    )
    .with_measure(&ESTIMATE)
    .with_ids(move || {
        n += 1;
        format!("id{n}")
    })
}

fn set_attributes(e: &mut Engine<Erd>, id: &ElementId, attributes: Vec<EntityAttribute>) {
    let mut with = e.element(id).unwrap().clone();
    with.props.attributes = attributes;
    Erd::apply_element(e, id, with, None);
}

#[test]
fn a_new_table_starts_with_a_primary_key_and_a_view_with_nothing() {
    let mut e = engine();
    e.add_at_free_position(ErdKind::Table);
    let added = |e: &Engine<Erd>| e.elements().last().unwrap().props.attributes.clone();
    assert_eq!(added(&e), [new_table_key()]);
    e.add_at_free_position(ErdKind::View);
    assert!(added(&e).is_empty());
}

#[test]
fn a_table_follows_its_attributes_and_is_resized_only_across() {
    let mut e = engine();
    let id: ElementId = "person".into();
    let height = |e: &Engine<Erd>| e.laid(&"person".into()).unwrap().rect.height;
    assert_eq!(height(&e), 60.0);
    let rows = ["id", "a", "b"].map(EntityAttribute::named).to_vec();
    set_attributes(&mut e, &id, rows);
    assert_eq!(height(&e), 100.0);
    e.commit_resize(&id, Rect::new(100.0, 100.0, 300.0, 400.0));
    let stored = e.element(&id).unwrap();
    assert_eq!((stored.width, stored.height), (Some(300.0), None));
    set_attributes(&mut e, &id, Vec::new());
    assert_eq!(height(&e), 60.0);
}

#[test]
fn a_primary_key_isnt_kept_as_required_too() {
    let mut e = engine();
    let id: ElementId = "person".into();
    let key = EntityAttribute {
        required: true,
        ..new_table_key()
    };
    set_attributes(&mut e, &id, vec![key]);
    assert_eq!(e.element(&id).unwrap().props.attributes, [new_table_key()]);
}

#[test]
fn two_tables_relate_more_than_once_and_a_table_to_itself_but_not_by_dragging() {
    let mut e = engine();
    let (person, team): (ElementId, ElementId) = ("person".into(), "team".into());
    let first = e.add_connection(&person, &team).unwrap();
    assert!(e.add_connection(&person, &team).is_some());
    let made = &e.connection(&first).unwrap().props;
    assert_eq!(made.routing, hiero_core::arrow_path::Routing::Elbow);
    assert_eq!(e.connect_target_at(&person, Point::new(150.0, 130.0)), None);
    assert_eq!(
        e.connect_target_at(&person, Point::new(550.0, 130.0)),
        Some(team.clone())
    );
    // Nor by dragging an end of one onto its other table.
    assert_eq!(
        e.reconnect_target_at(&first, ArrowEnd::Target, Point::new(150.0, 130.0)),
        None
    );
    e.select(&person);
    let options: Vec<String> = e.arrow_target_options().into_iter().map(|o| o.1).collect();
    assert_eq!(options, ["person (itself)", "team"]);
    assert!(e.add_connection(&person, &person).is_some());
}

#[test]
fn relationships_and_attributes_are_read_out() {
    let arrow = Relationship {
        label: Some("places".into()),
        ..Relationship::default()
    };
    assert_eq!(
        arrow_title(&arrow, true, "order"),
        "One (and only one) to zero or many, to order (places)"
    );
    assert_eq!(spoken(&new_table_key()), "id int primary key");
    let referred_by = EntityAttribute {
        data_type: Some("int".into()),
        foreign_key: true,
        ..EntityAttribute::named("referred_by")
    };
    assert_eq!(spoken(&referred_by), "referred_by int foreign key optional");
}

#[test]
fn a_relationships_ends_take_every_cardinality() {
    let name = |c: &Cardinality| serde_json::to_value(c).unwrap();
    for (key, usual) in [
        ("sourceCardinality", DEFAULT_SOURCE),
        ("targetCardinality", DEFAULT_TARGET),
    ] {
        let field = ARROW_FIELDS.iter().find(|f| f.key == key).unwrap();
        let FieldRule::OneOf { values, default } = field.rule else {
            panic!("{key} takes one of a list");
        };
        assert_eq!(name(&usual), default.unwrap());
        // The usual one is left out of a file, so it isn't among the values.
        let others: Vec<_> = Cardinality::ALL.iter().filter(|c| **c != usual).collect();
        let others: Vec<_> = others.into_iter().map(name).collect();
        assert_eq!(others, values);
    }
}
