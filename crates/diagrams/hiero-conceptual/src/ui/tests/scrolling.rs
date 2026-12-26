//! Moving around the canvas: scrolling, zooming, and viewing.

use super::*;

/// Three elements, and one far off, so the drawing is larger than the window even while
/// viewing, which shows only the drawing.
fn wide() -> Window {
    Window::with(serde_json::json!([
        { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 40 },
        { "id": "u2", "kind": "actor", "label": "Agent", "x": 240, "y": 40 },
        { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300 },
        { "id": "a2", "kind": "application", "label": "ERP", "x": 2000, "y": 1300 },
    ]))
}

#[test]
fn closing_the_properties_panel_at_the_right_edge_scrolls_back_once() {
    let mut w = Window::with(serde_json::json!([
        { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 40 },
        { "id": "a2", "kind": "application", "label": "Billing", "x": 2180, "y": 40 },
    ]));
    let canvas = |w: &Window| w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
    let wide = canvas(&w);
    let paper = w.editor.view().paper_size().x;
    // Scrolled all the way right, Billing is at the paper's right edge.
    let from = wide.center();
    w.drag(
        from,
        from - Vec2::new(5000.0, 0.0),
        PointerButton::Secondary,
        Modifiers::NONE,
    );
    let edge = w.editor.view().scroll;
    assert_eq!(edge.x, wide.width() - paper);
    let billing = w.editor.eng.laid(&"a2".into()).unwrap().rect;
    let click = w.screen(billing.center(), edge);
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.selection(), ["a2"]);
    let narrow = canvas(&w);
    assert_eq!(w.editor.view().scroll.x, narrow.width() - paper);
    // Selecting nothing puts the canvas back where it was, not further right.
    let empty = w.screen(Point::new(1600.0, 600.0), w.editor.view().scroll);
    w.drag(empty, empty, PointerButton::Primary, Modifiers::NONE);
    assert!(w.selection().is_empty());
    assert_eq!(w.editor.view().scroll, edge);
}

#[test]
fn dragging_with_the_right_button_scrolls_over_elements() {
    let mut w = wide();
    let u1 = w.editor.eng.laid(&"u1".into()).unwrap().rect;
    let u2 = w.editor.eng.laid(&"u2".into()).unwrap().rect;
    let from = w.screen(u1.center(), Vec2::ZERO);
    let pan = Vec2::new(-100.0, -50.0);
    w.drag(from, from + pan, PointerButton::Secondary, Modifiers::NONE);
    // Starting on the actor neither selected nor moved it.
    assert!(w.selection().is_empty());
    assert_eq!(w.editor.eng.laid(&"u1".into()).unwrap().rect, u1);
    // The canvas moved with the pointer: the other actor is where it's now drawn.
    let click = w.screen(u2.center(), pan);
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.selection(), ["u2"]);
}

#[test]
fn the_scroll_wheel_scrolls_and_zooms_with_cmd_or_ctrl() {
    use egui::{MouseWheelSource as Source, MouseWheelUnit as Unit};

    let scroll = |w: &mut Window, unit, source, y: f32, modifiers: Modifiers| {
        let wheel = Event::MouseWheel {
            unit,
            delta: Vec2::new(0.0, y),
            phase: egui::TouchPhase::Move,
            source,
            modifiers,
        };
        let at = w.screen(Point::new(400.0, 400.0), w.editor.view().scroll);
        w.frame(vec![Event::PointerMoved(at), wheel], modifiers);
        // Zooming with the wheel is spread over a few frames.
        for _ in 0..30 {
            w.frame(vec![], modifiers);
        }
        w.editor.view()
    };
    let mut w = wide();
    let start = w.editor.view();
    // A mouse wheel turned towards the user scrolls down, as does a trackpad, and neither
    // zooms.
    let down = scroll(&mut w, Unit::Line, Source::Wheel, -1.0, Modifiers::NONE);
    assert_eq!(down.zoom, start.zoom);
    assert!(down.scroll.y < start.scroll.y, "{down:?}");
    let pad = scroll(
        &mut w,
        Unit::Point,
        Source::Trackpad,
        -30.0,
        Modifiers::NONE,
    );
    assert_eq!(pad.zoom, start.zoom);
    assert!(pad.scroll.y < down.scroll.y, "{pad:?}");
    // With Shift it scrolls sideways.
    let sideways = scroll(&mut w, Unit::Line, Source::Wheel, -1.0, Modifiers::SHIFT);
    assert_eq!(sideways.zoom, start.zoom);
    assert!(sideways.scroll.x < pad.scroll.x, "{sideways:?}");
    // With Cmd, or Ctrl, it zooms out towards the user and in the other way.
    let out = scroll(&mut w, Unit::Line, Source::Wheel, -1.0, Modifiers::COMMAND);
    assert!(out.zoom < start.zoom, "{out:?}");
    let back = scroll(&mut w, Unit::Line, Source::Wheel, 1.0, Modifiers::CTRL);
    assert!(back.zoom > out.zoom, "{back:?}");
    let ctrl = scroll(&mut w, Unit::Line, Source::Wheel, -1.0, Modifiers::CTRL);
    assert!(ctrl.zoom < back.zoom, "{ctrl:?}");
}

#[test]
fn cmd_or_ctrl_and_plus_or_minus_zoom() {
    let key = |w: &mut Window, key, modifiers| {
        let press = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        w.frame(vec![press], modifiers);
        w.frame(vec![], Modifiers::NONE);
        w.editor.view().zoom
    };
    let mut w = sample();
    w.frame(vec![], Modifiers::NONE);
    let start = w.editor.view().zoom;
    let out = key(&mut w, egui::Key::Minus, Modifiers::COMMAND);
    assert!(out < start, "{out}");
    let further = key(&mut w, egui::Key::Minus, Modifiers::CTRL);
    assert!(further < out, "{further}");
    let back = key(&mut w, egui::Key::Plus, Modifiers::COMMAND);
    assert!((back - out).abs() < 1e-4, "{back}");
    let equals = key(&mut w, egui::Key::Equals, Modifiers::CTRL);
    assert!((equals - start).abs() < 1e-4, "{equals}");
    // The window itself isn't scaled.
    assert_eq!(w.ctx.zoom_factor(), 1.0);
    // Without Cmd or Ctrl, the keys don't zoom.
    assert_eq!(key(&mut w, egui::Key::Minus, Modifiers::NONE), equals);
}

#[test]
fn dragging_with_the_middle_button_moves_the_canvas() {
    for viewing in [false, true] {
        let mut w = wide();
        w.editor.set_viewing(viewing);
        w.frame(vec![], Modifiers::NONE);
        let u1 = w.editor.eng.laid(&"u1".into()).unwrap().rect;
        let start = w.editor.view().scroll;
        // From over an element, which stays where it is.
        let from = w.screen(u1.center(), start);
        let pan = Vec2::new(-100.0, -50.0);
        w.drag(from, from + pan, PointerButton::Middle, Modifiers::NONE);
        assert_eq!(w.editor.view().scroll, start + pan, "viewing: {viewing}");
        assert_eq!(w.editor.eng.laid(&"u1".into()).unwrap().rect, u1);
        assert!(w.selection().is_empty());
    }
}

#[test]
fn viewing_shows_a_hand_only_when_the_canvas_can_move() {
    for (mut w, movable) in [(sample(), false), (wide(), true)] {
        w.editor.set_viewing(true);
        w.frame(vec![], Modifiers::NONE);
        // Over empty paper, between the actors and the application.
        let at = w.screen(Point::new(400.0, 200.0), w.editor.view().scroll);
        w.frame(vec![Event::PointerMoved(at)], Modifiers::NONE);
        let hand = if movable {
            egui::CursorIcon::Grab
        } else {
            egui::CursorIcon::Default
        };
        assert_eq!(w.cursor, hand, "movable: {movable}");
    }
}

#[test]
fn viewing_only_moves_the_canvas() {
    let mut w = wide();
    let u1 = w.editor.eng.laid(&"u1".into()).unwrap().rect;
    let u2 = w.editor.eng.laid(&"u2".into()).unwrap().rect;
    w.editor.eng.select(&"u1".into());
    w.editor.set_viewing(true);
    assert!(w.selection().is_empty(), "viewing drops the selection");
    // The canvas takes the palette's room.
    w.frame(vec![], Modifiers::NONE);
    // Dragging an element with the left button moves the canvas, not the element.
    let from = w.screen(u1.center(), Vec2::ZERO);
    let pan = Vec2::new(-100.0, -50.0);
    w.drag(from, from + pan, PointerButton::Primary, Modifiers::NONE);
    assert!(w.selection().is_empty());
    assert_eq!(w.editor.eng.laid(&"u1".into()).unwrap().rect, u1);
    // Clicking selects nothing, and deleting, cutting, and pasting change nothing.
    let click = w.screen(u2.center(), pan);
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    assert!(w.selection().is_empty());
    let delete = Event::Key {
        key: egui::Key::Delete,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    w.frame(vec![delete, Event::Cut], Modifiers::NONE);
    w.frame(vec![Event::Paste("Hello".into())], Modifiers::NONE);
    assert_eq!(w.editor.eng.elements().len(), 4);
    assert!(w.editor.take_changes().is_empty());
    assert!(w.editor.take_notice().is_none());
    // Editing again, a click selects.
    w.editor.set_viewing(false);
    // The palette comes back, and the canvas settles beside it.
    w.frame(vec![], Modifiers::NONE);
    w.frame(vec![], Modifiers::NONE);
    let click = w.screen(u2.center(), pan);
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.selection(), ["u2"]);
}

#[test]
fn a_diagram_too_big_for_the_view_is_fitted_when_first_viewed_no_smaller_than_half() {
    // ERP sits far off, so the drawing is wider and taller than the window.
    let mut w = wide();
    w.editor.set_viewing(true);
    w.editor.fit_when_first_viewed();
    w.frame(vec![], Modifiers::NONE);
    let zoom = w.editor.view().zoom;
    assert!((0.5..1.0).contains(&zoom), "{zoom}");
    // Only the first time: zoomed in again, it stays.
    w.editor.set_zoom_percent(100);
    w.frame(vec![], Modifiers::NONE);
    assert_eq!(w.editor.view().zoom, 1.0);
    // Opened for editing, it's left as it is.
    let mut w = wide();
    w.editor.fit_when_first_viewed();
    w.frame(vec![], Modifiers::NONE);
    assert_eq!(w.editor.view().zoom, 1.0);
}
