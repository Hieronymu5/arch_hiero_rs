use super::*;
use crate::model::PhysicalColors;

#[test]
fn the_toolbar_colours_a_zone_blue_by_leaving_its_colour_out() {
    let eng = Engine::<Physical>::new_diagram(PhysicalColors::default());
    let zone = eng
        .layout()
        .iter()
        .find(|l| l.el.kind.has_zone_color() && !is_stacked(&eng, &l.el))
        .unwrap()
        .clone();
    let (current, choices) = Physical::element_formatting(&eng, &zone).color.unwrap();
    let labels: Vec<&str> = choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Blue", "Red", "Yellow", "Green"]);
    let red = Physical::with_format(&eng, &zone, &Format::Color("Red".into())).unwrap();
    assert_eq!(red.props.zone_color, Some(ZoneColor::Red));
    let blue = Physical::with_format(&eng, &zone, &Format::Color("Blue".into())).unwrap();
    assert_eq!(blue.props.zone_color, None);
    assert_eq!(
        current,
        zone.el.props.zone_color.map_or("Blue", |c| c.info().label)
    );
}

#[test]
fn the_toolbar_formats_any_zones_name() {
    let eng = Engine::<Physical>::new_diagram(PhysicalColors::default());
    let stacked = eng.layout().iter().find(|l| l.el.label == "Perimeter");
    let zone = stacked.unwrap().clone();
    let offered = Physical::element_formatting(&eng, &zone);
    assert_eq!(offered.font_size.map(|(size, _)| size), Some(14));
    assert_eq!(offered.vertical_align, Some(VerticalAlign::Bottom));
    assert_eq!(offered.align, Some(TextAlign::Left));
    assert!(offered.color.is_none(), "it takes its colour from below");
    let with = |format| Physical::with_format(&eng, &zone, &format).unwrap().props;
    let top = with(Format::VerticalAlign(VerticalAlign::Top));
    assert_eq!(top.name_position, Some(NamePosition::Top));
    let right = with(Format::Align(TextAlign::Right));
    assert_eq!(right.name_align, Some(NameAlign::Right));
    assert_eq!(with(Format::FontSize(20)).font_size, Some(20));
}

/// An editor on a physical diagram, driven by events.
type Window = hiero_editor::testing::Window<Physical>;

/// Where element `id` is drawn, on the canvas.
fn rect(w: &Window, id: &str) -> hiero_core::geometry::Rect {
    let laid = w.editor.eng.layout();
    laid.iter().find(|l| l.el.id.as_str() == id).unwrap().rect
}

#[test]
fn a_server_is_selected_with_a_box_and_renamed_by_double_clicking() {
    let mut w = Window::with(serde_json::json!([
        { "id": "n1", "kind": "network", "label": "Internet", "x": 40, "y": 40 },
        { "id": "s1", "kind": "server", "label": "Web", "parentId": "n1", "x": 80, "y": 100 },
    ]));
    let (network, server) = (rect(&w, "n1"), rect(&w, "s1"));
    // A box from outside the network to just past the server holds all of the server and
    // only part of the network, so it selects only the server.
    let from = w.at(network.x - 20.0, network.y - 20.0);
    let to = w.at(
        server.x + server.width + 10.0,
        server.y + server.height + 10.0,
    );
    w.drag(
        from,
        to,
        egui::PointerButton::Primary,
        egui::Modifiers::NONE,
    );
    assert_eq!(w.selection(), ["s1"]);
    // Double-clicking it edits its name, and Enter keeps the new one.
    let centre = server.center();
    w.double_click(w.at(centre.x, centre.y));
    w.type_text("Web tier");
    w.key(egui::Key::Enter);
    assert_eq!(w.label("s1"), "Web tier");
}

/// Two servers side by side, and a third under the second.
fn three_servers() -> Window {
    Window::with(serde_json::json!([
        { "id": "s1", "kind": "server", "label": "Web", "x": 100, "y": 100 },
        { "id": "s2", "kind": "server", "label": "App", "x": 300, "y": 100 },
        { "id": "s3", "kind": "server", "label": "DB", "x": 300, "y": 300 },
    ]))
}

/// How far left each of the three servers is.
fn lefts(w: &Window) -> [f64; 3] {
    ["s1", "s2", "s3"].map(|id| rect(w, id).x)
}

#[test]
fn the_arrow_keys_move_what_a_box_selected() {
    let mut w = three_servers();
    let [a, b, c] = lefts(&w);
    let (first, second) = (rect(&w, "s1"), rect(&w, "s2"));
    let from = w.at(first.x - 20.0, first.y - 20.0);
    let to = w.at(
        second.x + second.width + 10.0,
        second.y + second.height + 10.0,
    );
    w.drag(
        from,
        to,
        egui::PointerButton::Primary,
        egui::Modifiers::NONE,
    );
    assert_eq!(w.selection(), ["s1", "s2"]);
    w.key(egui::Key::ArrowRight);
    assert_eq!(lefts(&w), [a + 10.0, b + 10.0, c]);
    // Option leaves several as they are, and so does Cmd.
    w.key_with(egui::Key::ArrowRight, egui::Modifiers::ALT);
    w.key_with(egui::Key::ArrowRight, egui::Modifiers::COMMAND);
    assert_eq!(w.selection(), ["s1", "s2"]);
    assert_eq!(lefts(&w), [a + 10.0, b + 10.0, c]);
}

#[test]
fn the_arrow_keys_move_whats_selected_when_nothing_has_the_focus() {
    let mut w = three_servers();
    let [a, b, c] = lefts(&w);
    w.editor.eng.select(&"s1".into());
    assert!(w.ctx.memory(|m| m.focused().is_none()));
    w.key(egui::Key::ArrowRight);
    w.key(egui::Key::ArrowRight);
    assert_eq!(lefts(&w), [a + 20.0, b, c]);
    // A control's arrow keys stay its own.
    let control = egui::Id::unique("a control");
    w.ctx.memory_mut(|m| m.request_focus(control));
    let event = egui::Event::Key {
        key: egui::Key::ArrowRight,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    w.frame(vec![event], egui::Modifiers::NONE);
    assert_eq!(lefts(&w), [a + 20.0, b, c]);
}

#[test]
fn option_and_an_arrow_key_go_to_the_closest_element_that_way() {
    let mut w = three_servers();
    let before = lefts(&w);
    let centre = rect(&w, "s1").center();
    w.click(w.at(centre.x, centre.y), egui::Modifiers::NONE);
    for (key, reached) in [
        (egui::Key::ArrowRight, "s2"),
        (egui::Key::ArrowDown, "s3"),
        // Nothing is further down.
        (egui::Key::ArrowDown, "s3"),
        (egui::Key::ArrowUp, "s2"),
        (egui::Key::ArrowLeft, "s1"),
    ] {
        w.key_with(key, egui::Modifiers::ALT);
        assert_eq!(w.selection(), [reached]);
    }
    assert_eq!(lefts(&w), before);
    // It's focused too: the arrow keys alone move it.
    w.key_with(egui::Key::ArrowRight, egui::Modifiers::ALT);
    w.key(egui::Key::ArrowRight);
    assert_eq!(lefts(&w), [before[0], before[1] + 10.0, before[2]]);
}

#[test]
fn an_overlay_is_picked_anywhere_in_it_when_its_on_top() {
    let mut w = Window::with(serde_json::json!([
        { "id": "z1", "kind": "zone", "label": "Back", "x": 40, "y": 40, "width": 400, "height": 300 },
        { "id": "z2", "kind": "zone", "label": "VPC", "overlay": true,
          "x": 100, "y": 100, "width": 400, "height": 300 },
    ]));
    for (x, y, picked) in [
        (60.0, 200.0, Some("z1")),
        // Over both, the one on top.
        (300.0, 250.0, Some("z2")),
        (470.0, 370.0, Some("z2")),
        (600.0, 500.0, None),
    ] {
        w.click(w.at(x, y), egui::Modifiers::NONE);
        assert_eq!(w.selection(), Vec::from_iter(picked), "at {x}, {y}");
    }
}

#[test]
fn the_toolbar_sends_a_zone_backward_and_brings_it_forward() {
    use hiero_editor::DiagramEditor as _;
    let mut w = Window::with(serde_json::json!([
        { "id": "z1", "kind": "zone", "label": "Back", "x": 40, "y": 40 },
        { "id": "z2", "kind": "zone", "label": "VPC", "overlay": true, "x": 100, "y": 100 },
    ]));
    let first = |w: &Window| w.editor.eng.elements()[0].id.0.clone();
    w.editor.eng.select(&"z2".into());
    w.check_layout();
    let offered = w.editor.formatting().element.order.unwrap();
    assert!(offered.backward && !offered.forward);
    w.editor.apply_format(&Format::Order(LayerOrder::Backward));
    assert_eq!(first(&w), "z2");
    w.editor.apply_format(&Format::Order(LayerOrder::Forward));
    assert_eq!(first(&w), "z1");
}

#[test]
fn the_toolbar_makes_a_zone_outside_a_network_an_overlay() {
    use hiero_editor::DiagramEditor as _;
    let mut w = Window::with(serde_json::json!([
        { "id": "z1", "kind": "zone", "label": "VPC", "x": 40, "y": 40 },
        { "id": "n1", "kind": "network", "label": "LAN", "x": 40, "y": 400 },
        { "id": "z2", "kind": "zone", "label": "App", "parentId": "n1", "x": 40, "y": 440 },
    ]));
    let offered = |w: &Window| w.editor.formatting().element.overlay;
    w.editor.eng.select(&"z2".into());
    assert_eq!(offered(&w), None);
    w.editor.eng.select(&"z1".into());
    assert_eq!(offered(&w), Some(false));
    for on in [true, false] {
        w.editor.apply_format(&Format::Overlay(on));
        assert_eq!(offered(&w), Some(on));
    }
}

#[test]
fn an_svg_is_dropped_on_the_canvas_or_in_the_properties() {
    use hiero_editor::DiagramEditor as _;
    const SVG: &str = r#"<svg viewBox="0 0 24 24"><rect width="24" height="24"/></svg>"#;
    let mut w = Window::with(serde_json::json!([
        { "id": "z1", "kind": "zone", "label": "VPC", "x": 40, "y": 40 },
    ]));
    let icon = |w: &Window, id: &str| w.editor.eng.element(&id.into()).unwrap().props.icon.clone();
    w.drop_file(w.at(300.0, 400.0), "redis-cache.svg", SVG);
    let added = w.editor.eng.selected().unwrap().el.clone();
    assert_eq!(added.label, "Redis cache");
    assert!(added.props.icon.is_some());
    // One undo step, with the icon and its name in it.
    assert_eq!(w.editor.take_changes().len(), 1);
    // Anything else says why it isn't taken.
    w.drop_file(w.at(300.0, 400.0), "photo.png", "");
    assert!(w.editor.take_notice().unwrap().contains("Only SVG"));
    assert!(w.editor.take_changes().is_empty());
    // In the properties, it's the selected element's.
    w.editor.eng.select(&"z1".into());
    w.settle();
    w.check_layout();
    let canvas = w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
    let panel = if canvas.left() > 100.0 {
        egui::pos2(canvas.left() / 2.0, canvas.center().y)
    } else {
        egui::pos2(
            f32::midpoint(canvas.right(), hiero_editor::testing::SIZE.x),
            canvas.center().y,
        )
    };
    w.drop_file(panel, "vpc.svg", SVG);
    assert!(icon(&w, "z1").is_some());
    assert_eq!(w.editor.eng.elements().len(), 2);
    w.check_layout();
}
