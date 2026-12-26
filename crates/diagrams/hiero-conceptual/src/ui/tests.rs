use egui::{Event, Id, Modifiers, PointerButton, Pos2, Vec2};
use hiero_core::engine::Engine;
use hiero_core::geometry::Point;
use hiero_core::look::DiagramColors;
use hiero_core::model::ElementId;
use hiero_core::text::EstimateText;
use hiero_editor::{DiagramEditor, Editor};

use crate::Conceptual;
use hiero_core::look::ArrowText;
use hiero_editor::DiagramView;

mod scenes;
mod scrolling;
mod typing;

static ESTIMATE: EstimateText = EstimateText;

/// An editor on a conceptual diagram, driven by events.
type Window = hiero_editor::testing::Window<Conceptual>;

/// Two actors above an application.
fn sample() -> Window {
    Window::with(serde_json::json!([
        { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 40 },
        { "id": "u2", "kind": "actor", "label": "Agent", "x": 240, "y": 40 },
        { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300 },
    ]))
}

#[test]
fn dragging_empty_canvas_selects_what_the_box_holds() {
    let mut w = sample();
    let at = |w: &Window, x, y| w.screen(Point::new(x, y), Vec2::ZERO);
    // Both actors, but not the application below them.
    let (from, to) = (at(&w, 20.0, 20.0), at(&w, 400.0, 160.0));
    w.drag(from, to, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.selection(), ["u1", "u2"]);
    // With Shift, the application is added to them.
    let (from, to) = (at(&w, 20.0, 280.0), at(&w, 400.0, 500.0));
    w.drag(from, to, PointerButton::Primary, Modifiers::SHIFT);
    assert_eq!(w.selection(), ["a1", "u1", "u2"]);
    // Without, a box around only part of an element selects nothing.
    let (from, to) = (at(&w, 20.0, 20.0), at(&w, 100.0, 100.0));
    w.drag(from, to, PointerButton::Primary, Modifiers::NONE);
    assert!(w.selection().is_empty());
}

#[test]
fn drawing_an_arrow_selects_it_or_the_one_already_there() {
    use hiero_core::engine::DiagramType;
    let mut w = sample();
    let rep = w.editor.eng.laid(&"u1".into()).unwrap().clone();
    let click = w.screen(rep.rect.center(), Vec2::ZERO);
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.selection(), ["u1"]);
    // The round handle is centred on the right edge of the arrow's area, as the editor
    // puts it.
    let r = Conceptual::arrow_rect(&w.editor.eng, &rep);
    let handle = w.screen(Point::new(r.right(), r.y + r.height / 2.0), Vec2::ZERO);
    let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
    let target = w.screen(crm.center(), Vec2::ZERO);
    w.drag(handle, target, PointerButton::Primary, Modifiers::NONE);
    let arrows = w.editor.eng.connections().to_vec();
    assert_eq!(arrows.len(), 1);
    assert_eq!(w.editor.eng.selected_connection, Some(arrows[0].id.clone()));
    assert!(w.selection().is_empty());
    // A person's arrow starts out manual.
    assert!(arrows[0].props.is_manual());
    // Drawn again, it selects the arrow already there rather than adding another.
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.editor.eng.selected_connection, None);
    w.drag(handle, target, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.editor.eng.connections().len(), 1);
    assert_eq!(w.editor.eng.selected_connection, Some(arrows[0].id.clone()));
}

#[test]
fn cut_and_paste_go_through_the_system_clipboard() {
    let mut w = sample();
    let rep = ElementId::from("u1");
    w.editor.eng.select(&rep);
    w.frame(vec![Event::Cut], Modifiers::NONE);
    let text = w.copied.clone().expect("cutting copies");
    assert!(w.editor.eng.element(&rep).is_none());
    assert_eq!(w.editor.take_changes().len(), 1);

    w.frame(vec![Event::Paste(text)], Modifiers::NONE);
    assert_eq!(w.editor.take_changes().len(), 1);
    let pasted = w
        .editor
        .eng
        .selected()
        .expect("the pasted actor is selected");
    assert_eq!((pasted.el.label.as_str(), pasted.rect.x), ("Rep", 40.0));

    // Other text isn't pasted, and the app is told why.
    w.frame(vec![Event::Paste("Hello".into())], Modifiers::NONE);
    assert!(w.editor.take_changes().is_empty());
    assert_eq!(
        w.editor.take_notice().as_deref(),
        Some("The clipboard doesn’t hold diagram elements.")
    );
}

#[test]
fn dropping_a_palette_entry_adds_it_and_its_keys_still_work() {
    use crate::model::ConceptualKind;
    let mut w = sample();
    let count = |w: &Window| w.editor.eng.elements().len();
    let before = count(&w);
    // Application, the second entry, dragged onto the canvas.
    let button = w
        .ctx
        .read_response(w.salt.with(("palette", 1_usize)))
        .unwrap()
        .rect
        .center();
    let at = Point::new(900.0, 700.0);
    let to = w.screen(at, Vec2::ZERO);
    w.drag(button, to, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(count(&w), before + 1);
    let added = w.editor.eng.selected().unwrap().clone();
    assert_eq!(added.el.kind, ConceptualKind::Application);
    assert!(
        (added.rect.center().x - at.x).abs() <= 10.0,
        "{:?}",
        added.rect
    );
    // Then a key adds one under the pointer, the canvas focused as it is after the drop.
    let at = Point::new(500.0, 700.0);
    w.frame(
        vec![Event::PointerMoved(w.screen(at, Vec2::ZERO))],
        Modifiers::NONE,
    );
    w.key(egui::Key::Num1);
    assert_eq!(count(&w), before + 2);
    assert_eq!(
        w.editor.eng.selected().unwrap().el.kind,
        ConceptualKind::Actor
    );
}

#[test]
fn a_palette_entrys_key_adds_it_where_the_pointer_is() {
    use crate::model::ConceptualKind;
    let mut w = sample();
    let press = |w: &mut Window, key: egui::Key, modifiers: Modifiers| {
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        w.frame(vec![event(true)], modifiers);
        w.frame(vec![event(false)], Modifiers::NONE);
    };
    let count = |w: &Window| w.editor.eng.elements().len();
    // 1 adds an actor centred under the pointer.
    let at = Point::new(700.0, 600.0);
    w.frame(
        vec![Event::PointerMoved(w.screen(at, Vec2::ZERO))],
        Modifiers::NONE,
    );
    press(&mut w, egui::Key::Num1, Modifiers::NONE);
    let added = w.editor.eng.selected().unwrap().clone();
    assert_eq!(added.el.kind, ConceptualKind::Actor);
    assert!((added.rect.center().x - at.x).abs() <= 10.0);
    assert!((added.rect.center().y - at.y).abs() <= 10.0);
    // A, the eleventh, adds storage; with Cmd held, nothing.
    press(&mut w, egui::Key::A, Modifiers::NONE);
    assert_eq!(
        w.editor.eng.selected().unwrap().el.props.component_type,
        Some(crate::model::ComponentType::Storage)
    );
    let before = count(&w);
    press(&mut w, egui::Key::Num2, Modifiers::COMMAND);
    assert_eq!(count(&w), before);
    // Off the canvas, at a free spot.
    w.frame(
        vec![Event::PointerMoved(Pos2::new(20.0, 400.0))],
        Modifiers::NONE,
    );
    press(&mut w, egui::Key::Num7, Modifiers::NONE);
    assert_eq!(count(&w), before + 1);
    assert_eq!(
        w.editor.eng.selected().unwrap().el.kind,
        ConceptualKind::Domain
    );
    // Not while typing.
    let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
    w.double_click(w.screen(crm.center(), Vec2::ZERO));
    press(&mut w, egui::Key::Num3, Modifiers::NONE);
    assert_eq!(count(&w), before + 1);
}

#[test]
fn the_toolbar_sets_a_relationships_cardinality() {
    use crate::model::EntityRelation;
    use hiero_editor::formatting::Format;
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "e1", "kind": "entity", "label": "Customer", "x": 40, "y": 40 },
        { "id": "e2", "kind": "entity", "label": "Order", "x": 400, "y": 40 },
    ]))
    .unwrap();
    let arrows = serde_json::from_value(serde_json::json!([
        { "id": "r1", "sourceId": "e1", "targetId": "e2" },
    ]))
    .unwrap();
    let eng = Engine::<Conceptual>::new(elements, arrows, DiagramColors::default())
        .with_measure(&ESTIMATE);
    let mut editor = Editor::new(eng, Id::unique("test"));
    editor.eng.selected_connection = Some("r1".into());
    let arrow = editor.formatting().arrow;
    assert_eq!(arrow.menus.len(), 1);
    assert_eq!(arrow.menus[0].title, "Relationship");
    assert_eq!(arrow.menus[0].value, "One to one");
    assert_eq!(arrow.menus[0].options[2].preview.marks.len(), 2);
    assert_eq!((arrow.bidirectional, arrow.payload), (None, None));

    editor.apply_format(&Format::ArrowMenu(
        "entity-relation",
        "Many to many".to_owned(),
    ));
    // Not a type or direction, which a relationship hasn't.
    editor.apply_format(&Format::ArrowMenu("mode", "Manual".to_owned()));
    editor.apply_format(&Format::Bidirectional(true));
    let props = &editor.eng.connection(&"r1".into()).unwrap().props;
    assert_eq!(props.entity_relation, EntityRelation::ManyToMany);
    assert!(!props.is_manual() && !props.bidirectional);
}

#[test]
fn the_toolbar_sets_a_selected_arrows_type_direction_and_payload() {
    use hiero_core::model::ArrowPayload;
    use hiero_editor::formatting::Format;
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 40 },
        { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300 },
    ]))
    .unwrap();
    let arrows = serde_json::from_value(serde_json::json!([
        { "id": "c1", "sourceId": "u1", "targetId": "a1" },
    ]))
    .unwrap();
    let eng = Engine::<Conceptual>::new(elements, arrows, DiagramColors::default())
        .with_measure(&ESTIMATE);
    let mut editor = Editor::new(eng, Id::unique("test"));
    editor.eng.selected_connection = Some("c1".into());
    let arrow = editor.formatting().arrow;
    assert_eq!(arrow.menus.len(), 1);
    assert_eq!(arrow.menus[0].value, "Automated");
    assert_eq!(arrow.menus[0].preview.dash, None);
    assert_eq!(arrow.menus[0].options[1].preview.dash, Some((4.0, 2.5)));
    assert_eq!(arrow.bidirectional, Some(false));
    assert_eq!(arrow.payload, Some(ArrowPayload::None));

    editor.apply_format(&Format::ArrowMenu("mode", "Manual".to_owned()));
    editor.apply_format(&Format::Bidirectional(true));
    editor.apply_format(&Format::Payload(ArrowPayload::File));
    let props = &editor.eng.connection(&"c1".into()).unwrap().props;
    assert!(props.is_manual());
    assert!(props.bidirectional);
    assert_eq!(props.payload, ArrowPayload::File);

    editor.apply_format(&Format::ArrowMenu("mode", "Automated".to_owned()));
    let props = &editor.eng.connection(&"c1".into()).unwrap().props;
    assert_eq!(props.mode, None, "automated is left unset");
}
