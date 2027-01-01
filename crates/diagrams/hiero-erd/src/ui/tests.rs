use super::*;
use hiero_core::geometry::Point;
use hiero_core::model::NoColors;

fn engine() -> Engine<Erd> {
    Engine::new(
        serde_json::from_value(serde_json::json!([
            { "id": "person", "kind": "table", "label": "person", "x": 100, "y": 100 },
            { "id": "team", "kind": "table", "label": "team", "x": 500, "y": 100 },
        ]))
        .unwrap(),
        serde_json::from_value(serde_json::json!([
            { "id": "c", "sourceId": "person", "targetId": "team" },
        ]))
        .unwrap(),
        NoColors {},
    )
}

#[test]
fn the_toolbar_sets_the_cardinality_at_each_end() {
    let e = engine();
    let connection = &e.connections()[0];
    let menus = Erd::arrow_formatting(&e, connection).menus;
    let titles: Vec<&str> = menus.iter().map(|m| m.title.as_ref()).collect();
    assert_eq!(titles, ["Cardinality at person", "Cardinality at team"]);
    assert_eq!(menus[0].value, "One (and only one)");
    assert_eq!(menus[1].options.len(), 6);
    let format = Format::ArrowMenu(TARGET_MENU, "One or many".into());
    let changed = Erd::with_arrow_format(&e, connection, &format).unwrap();
    assert_eq!(changed.target_cardinality, Cardinality::OneOrMany);
    assert_eq!(changed.source_cardinality, Cardinality::OneOnly);
}

#[test]
fn a_relationships_text_can_be_taken_away() {
    let named = Erd::with_arrow_text(&Relationship::default(), ArrowText::Label, " places ");
    assert_eq!(named.label.as_deref(), Some("places"));
    let blank = Erd::with_arrow_text(&named, ArrowText::Label, "  ");
    assert_eq!(blank, Relationship::default());
}

/// Driven by events: the drag handle relates two tables, and the panels draw.
#[test]
fn dragging_from_a_table_to_another_relates_them() {
    use egui::{Modifiers, PointerButton, Vec2};
    let mut w = hiero_editor::testing::Window::<Erd>::with(serde_json::json!([
        { "id": "person", "kind": "table", "label": "person", "x": 40, "y": 60 },
        { "id": "team", "kind": "table", "label": "team", "x": 340, "y": 60 },
    ]));
    let person = w.screen(Point::new(100.0, 110.0), Vec2::ZERO);
    w.click(person, Modifiers::NONE);
    assert_eq!(w.selection(), ["person"]);
    let rect = w.editor.eng.laid(&"person".into()).unwrap().rect;
    let handle = w.screen(Point::new(rect.right(), rect.center().y), Vec2::ZERO);
    let team = w.screen(Point::new(400.0, 100.0), Vec2::ZERO);
    w.drag(handle, team, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.editor.eng.connections().len(), 1);
    w.settle();
    // A corner makes the table wider instead, and never taller.
    w.click(person, Modifiers::NONE);
    let corner = w.screen(Point::new(rect.right(), rect.bottom()), Vec2::ZERO);
    w.frame(vec![egui::Event::PointerMoved(corner)], Modifiers::NONE);
    w.settle();
    assert_eq!(w.cursor, egui::CursorIcon::ResizeNwSe);
    let wide = corner + Vec2::new(40.0, 40.0);
    w.drag(corner, wide, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.editor.eng.connections().len(), 1);
    let wider = w.editor.eng.laid(&"person".into()).unwrap().rect;
    assert_eq!(
        (wider.width, wider.height),
        (rect.width + 40.0, rect.height)
    );
}

#[test]
fn double_clicking_a_table_names_it_in_place() {
    use egui::Vec2;
    let mut w = hiero_editor::testing::Window::<Erd>::with(serde_json::json!([
        { "id": "person", "kind": "table", "label": "person", "x": 40, "y": 60 },
    ]));
    let name = w.screen(Point::new(120.0, 77.0), Vec2::ZERO);
    w.double_click(name);
    w.type_text("customer");
    w.key(egui::Key::Enter);
    w.settle();
    assert_eq!(w.label("person"), "customer");
}

#[test]
fn a_selected_relationships_corner_goes_with_a_double_click() {
    use egui::{Modifiers, Vec2};
    let mut w = hiero_editor::testing::Window::<Erd>::with_arrows(
        serde_json::json!([
            { "id": "person", "kind": "table", "label": "person", "x": 40, "y": 60 },
            { "id": "team", "kind": "table", "label": "team", "x": 440, "y": 260 },
        ]),
        serde_json::json!([
            { "id": "r", "sourceId": "person", "targetId": "team", "routing": "elbow",
              "vertices": [{ "x": 300, "y": 80 }] },
        ]),
    );
    let corner = w.screen(Point::new(300.0, 80.0), Vec2::ZERO);
    w.click(corner, Modifiers::NONE);
    w.settle();
    w.double_click(corner);
    assert!(w.editor.eng.connections()[0].props.vertices.is_empty());
}
