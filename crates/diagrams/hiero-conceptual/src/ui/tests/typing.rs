//! Names, descriptions, and arrows' text typed in place.

use super::*;

#[test]
fn double_clicking_an_element_types_its_name_in_place() {
    let mut w = sample();
    let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
    let at = w.screen(crm.center(), Vec2::ZERO);
    w.double_click(at);
    w.type_text("Sales CRM");
    w.key(egui::Key::Enter);
    assert_eq!(w.label("a1"), "Sales CRM");
    assert_eq!(w.editor.eng.announcement, "Renamed CRM to Sales CRM.");
    // Escape leaves it as it was.
    w.double_click(at);
    w.type_text("Other");
    w.key(egui::Key::Escape);
    assert_eq!(w.label("a1"), "Sales CRM");
    // An empty name is refused, and the field stays open to say so, until Escape.
    w.double_click(at);
    w.key(egui::Key::Backspace);
    w.key(egui::Key::Enter);
    assert_eq!(w.label("a1"), "Sales CRM");
    w.type_text("CRM");
    w.key(egui::Key::Enter);
    assert_eq!(w.label("a1"), "CRM");
}

#[test]
fn f2_types_the_focused_elements_name_in_place() {
    let mut w = sample();
    let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
    let at = w.screen(crm.center(), Vec2::ZERO);
    w.drag(at, at, PointerButton::Primary, Modifiers::NONE);
    w.key(egui::Key::F2);
    w.type_text("ERP");
    w.key(egui::Key::Enter);
    assert_eq!(w.label("a1"), "ERP");
    // Clicking away saves too.
    w.key(egui::Key::F2);
    w.type_text("Billing");
    let away = w.screen(Point::new(900.0, 700.0), Vec2::ZERO);
    w.drag(away, away, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.label("a1"), "Billing");
}

#[test]
fn double_clicking_an_arrows_text_or_line_types_its_text_in_place() {
    let mut w = sample();
    w.editor.eng.add_connection(&"u1".into(), &"a1".into());
    let id = w.editor.eng.connections()[0].id.clone();
    w.frame(vec![], Modifiers::NONE);
    let line = Conceptual::arrow_lines(&w.editor.eng, w.editor.eng.layout(), None)
        .into_iter()
        .find(|l| l.id == id)
        .unwrap();
    let middle = Point::new(
        f64::midpoint(line.from.x, line.to.x),
        f64::midpoint(line.from.y, line.to.y),
    );
    // The line gives an arrow with no text some.
    w.double_click(w.screen(middle, Vec2::ZERO));
    w.type_text("Logs");
    // Its text wraps, so Shift+Enter starts a new line, and Enter saves.
    let shift_enter = Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    };
    w.frame(vec![shift_enter], Modifiers::SHIFT);
    w.type_text("calls");
    w.key(egui::Key::Enter);
    let label = |w: &Window| w.editor.eng.connection(&id).unwrap().props.label.clone();
    assert_eq!(label(&w).as_deref(), Some("Logs\ncalls"));
    // The text itself, where it's drawn, opens it too; cleared, it's taken away.
    let (_, _, rect) = Conceptual::arrow_texts(&w.editor.eng, w.editor.eng.layout())
        .into_iter()
        .find(|(a, field, _)| *a == id && *field == ArrowText::Label)
        .unwrap();
    w.double_click(w.screen(rect.center(), Vec2::ZERO));
    w.key(egui::Key::Backspace);
    w.key(egui::Key::Enter);
    assert_eq!(label(&w), None);
    assert_eq!(w.editor.eng.announcement, "Arrow's text removed.");
}

#[test]
fn double_clicking_a_description_types_it_in_place_over_several_lines() {
    use hiero_core::scene::placed_texts;
    let mut w = Window::with(serde_json::json!([
        { "id": "a1", "kind": "application", "label": "CRM",
          "description": "Logs calls", "x": 40, "y": 300 },
    ]));
    let scene = Conceptual::scene(&w.editor.eng, w.editor.eng.layout(), None);
    let at = |text: &str| {
        let placed = placed_texts(&scene.nodes)
            .into_iter()
            .find(|t| t.text == text)
            .unwrap();
        placed.rect(&ESTIMATE).center()
    };
    let (description, name) = (at("Logs calls"), at("CRM"));
    w.double_click(w.screen(description, Vec2::ZERO));
    w.type_text("Logs calls");
    // Shift+Enter starts a new line, and Enter saves.
    let shift_enter = Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    };
    w.frame(vec![shift_enter], Modifiers::SHIFT);
    w.type_text("and e-mails");
    w.key(egui::Key::Enter);
    let element = w.editor.eng.element(&"a1".into()).unwrap();
    assert_eq!(
        element.description.as_deref(),
        Some("Logs calls\nand e-mails")
    );
    assert_eq!(element.label, "CRM");
    assert_eq!(w.editor.eng.announcement, "CRM's description changed.");
    // Its name still opens its name.
    w.double_click(w.screen(name, Vec2::ZERO));
    w.type_text("Sales CRM");
    w.key(egui::Key::Enter);
    assert_eq!(w.label("a1"), "Sales CRM");
}
