//! Tags, scenes, and the camera that shows them.

use super::*;

#[test]
fn tags_hide_their_elements_and_are_applied_by_clicking() {
    use hiero_core::tags::{DiagramScene, DiagramTag};
    let mut w = sample();
    let tag = |id: &str| DiagramTag {
        id: id.into(),
        name: id.to_uppercase(),
    };
    let scene = DiagramScene {
        id: "s".into(),
        name: "First".into(),
        tags: vec!["one".into()],
    };
    w.editor.set_tags(&[tag("one"), tag("two")], &[scene]);
    // Applying a tag: clicking an element puts it in the tag, and selects nothing.
    w.editor.apply_tag(Some("two"));
    let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
    let click = w.screen(crm.center(), Vec2::ZERO);
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.editor.eng.element(&"a1".into()).unwrap().tags, ["two"]);
    assert!(w.selection().is_empty());
    assert_eq!(w.editor.take_changes().len(), 1);
    // Again takes it out, and Escape stops applying.
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    assert!(w.editor.eng.element(&"a1".into()).unwrap().tags.is_empty());
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    w.frame(
        vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        Modifiers::NONE,
    );
    w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.selection(), ["a1"]);
    // Applying a tag again keeps applying it; pressing empty canvas stops.
    w.editor.apply_tag(Some("two"));
    w.editor.apply_tag(Some("two"));
    assert_eq!(w.editor.applying_tag(), Some("two"));
    let empty = w.screen(Point::new(700.0, 600.0), Vec2::ZERO);
    w.drag(empty, empty, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(w.editor.applying_tag(), None);
    assert!(w.selection().is_empty());
    // Hiding the tag hides its element; while editing it's still drawn, faint.
    w.editor.toggle_tag("two");
    w.frame(vec![], Modifiers::NONE);
    assert_eq!(
        w.editor.tag_hidden().into_iter().collect::<Vec<_>>(),
        [ElementId::from("a1")]
    );
    w.editor.set_all_tags(true);
    assert!(w.editor.tag_hidden().is_empty());
    // While viewing, the first scene shows only its tag, whatever was hidden by hand.
    w.editor.set_viewing(true);
    w.frame(vec![], Modifiers::NONE);
    assert_eq!(
        w.editor.tag_hidden().into_iter().collect::<Vec<_>>(),
        [ElementId::from("a1")]
    );
}

#[test]
fn a_perspective_badge_is_drawn_as_its_element_is_in_a_scene_and_fades_nothing_then() {
    use hiero_core::tags::{DiagramScene, DiagramTag};
    let elements = serde_json::json!([
        { "id": "d1", "kind": "domain", "label": "Sales", "x": 600, "y": 40,
          "width": 400, "height": 300, "tags": ["one"] },
        { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 40, "tags": ["one"],
          "perspectives": [{ "name": "Security", "value": "High" }] },
        { "id": "u2", "kind": "actor", "label": "Agent", "x": 240, "y": 40,
          "tags": ["one"] },
        { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300,
          "tags": ["two"], "perspectives": [{ "name": "Security" }] },
    ]);
    let id = |id: &str| ElementId::from(id);
    // Without scenes, what hasn't the perspective is faded, but a domain, round what it
    // holds, isn't; what has it is badged with its value, or else the perspective's name.
    let mut w = Window::with(elements.clone());
    w.editor.set_viewing(true);
    w.frame(vec![], Modifiers::NONE);
    w.editor.set_perspective(Some("Security"));
    let (faded, badged) = w.editor.perspective_marks(1000.0);
    assert_eq!(faded, [id("u2")]);
    assert_eq!(
        badged,
        [
            (id("a1"), "Security".into(), 1.0),
            (id("u1"), "High".into(), 1.0)
        ]
    );
    // With a scene showing only the tag "one", it decides what's seen: CRM, which it
    // hides, is drawn faint, and so is its badge; and nothing is faded for want of the
    // perspective.
    let mut w = Window::with(elements);
    let tag = |id: &str| DiagramTag {
        id: id.into(),
        name: id.to_uppercase(),
    };
    let scene = DiagramScene {
        id: "s".into(),
        name: "First".into(),
        tags: vec!["one".into()],
    };
    w.editor.set_tags(&[tag("one"), tag("two")], &[scene]);
    w.editor.set_viewing(true);
    w.frame(vec![], Modifiers::NONE);
    assert_eq!(
        w.editor.tag_hidden().into_iter().collect::<Vec<_>>(),
        [id("a1")]
    );
    w.editor.set_perspective(Some("Security"));
    let (faded, badged) = w.editor.perspective_marks(1000.0);
    assert!(faded.is_empty(), "{faded:?}");
    assert_eq!(
        badged,
        [
            (id("a1"), "Security".into(), 0.08),
            (id("u1"), "High".into(), 1.0)
        ]
    );
}

#[test]
fn an_arrow_fades_when_an_element_at_either_end_does() {
    use hiero_core::model::ConnectionId;
    let security = serde_json::json!([{ "name": "Security" }]);
    let app = |id: &str, x: i32, perspectives: &serde_json::Value| {
        serde_json::json!({ "id": id, "kind": "application", "label": id, "x": x, "y": 200,
                            "perspectives": perspectives })
    };
    let none = serde_json::json!([]);
    let arrow = |id: &str, source: &str, target: &str| serde_json::json!({ "id": id, "sourceId": source, "targetId": target, "label": id });
    let mut w = Window::with(serde_json::json!([
        app("orders", 40, &security),
        app("billing", 340, &security),
        app("catalog", 640, &none),
        { "id": "d1", "kind": "domain", "label": "Sales", "x": 40, "y": 400,
          "width": 400, "height": 300 },
    ]));
    w.editor.eng = Engine::new(
        w.editor.eng.elements().to_vec(),
        serde_json::from_value(serde_json::json!([
            arrow("in", "orders", "billing"),
            arrow("to", "orders", "catalog"),
            arrow("from", "catalog", "billing"),
            // A domain never fades, nor its arrows.
            arrow("domain", "orders", "d1"),
        ]))
        .unwrap(),
        w.editor.eng.colors().clone(),
    );
    w.editor.set_viewing(true);
    w.frame(vec![], Modifiers::NONE);
    assert!(w.editor.perspective_faded_arrows(1000.0).is_empty());
    w.editor.set_perspective(Some("Security"));
    w.frame(vec![], Modifiers::NONE);
    let faded: Vec<ConnectionId> = w
        .editor
        .perspective_faded_arrows(1000.0)
        .into_iter()
        .collect();
    assert_eq!(faded, ["from".into(), "to".into()]);
}

#[test]
fn showing_a_scene_scrolls_its_stages_header_into_view() {
    use hiero_core::tags::{DiagramScene, DiagramTag};
    let mut w = Window::with(serde_json::json!([
        { "id": "s1", "kind": "section", "label": "Explore", "x": 40, "y": 40,
          "width": 400, "tags": ["e"] },
        { "id": "s2", "kind": "section", "label": "Travel", "x": 2600, "y": 40,
          "width": 400 },
        { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300 },
        { "id": "p1", "kind": "process", "label": "Pay", "x": 2700, "y": 300,
          "tags": ["t"] },
    ]));
    let tag = |id: &str| DiagramTag {
        id: id.into(),
        name: id.to_uppercase(),
    };
    let scene = |id: &str, tag: &str| DiagramScene {
        id: id.into(),
        name: id.into(),
        tags: vec![tag.into()],
    };
    w.editor.set_tags(
        &[tag("e"), tag("t")],
        &[scene("explore", "e"), scene("travel", "t")],
    );
    w.editor.set_viewing(true);
    w.time = Some(0.0);
    // Twice: the sidebar is narrower while viewing, and the canvas read is the last frame's.
    w.frame(vec![], Modifiers::NONE);
    w.frame(vec![], Modifiers::NONE);
    let canvas = w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
    let shown = |w: &Window, x: f64| {
        let at = w.editor.view().transform(canvas).pos(Point::new(x, 60.0));
        canvas.x_range().contains(at.x)
    };
    // Viewing opens on the last scene, whose header, the section over what it shows of
    // its tag, comes into view.
    assert!(shown(&w, 2600.0) && shown(&w, 3000.0));
    assert!(!shown(&w, 40.0));
    // The first's comes into view once the camera has framed what the scene adds.
    w.editor.go_to_scene(0, 0.0);
    w.frame(vec![], Modifiers::NONE);
    w.time = Some(1.0);
    w.frame(vec![], Modifiers::NONE);
    assert!(shown(&w, 40.0));
}

#[test]
fn playing_from_the_last_scene_fades_everything_then_starts_from_the_first() {
    let mut w = scene_window();
    let hidden = |w: &Window| {
        w.editor
            .tag_hidden()
            .into_iter()
            .map(|id| id.0)
            .collect::<Vec<_>>()
    };
    // Viewing opens on the last scene, which shows both tags.
    assert!(hidden(&w).is_empty());
    w.editor.toggle_play(0.0);
    w.frame(vec![], Modifiers::NONE);
    // Everything is faint, the elements in no tag too, as in no scene.
    assert_eq!(hidden(&w), ["b", "p", "s", "x"]);
    // Then the first scene comes in, and the others after it.
    w.time = Some(1.3);
    w.frame(vec![], Modifiers::NONE);
    assert_eq!(hidden(&w), ["p"]);
    w.time = Some(4.4);
    w.frame(vec![], Modifiers::NONE);
    assert_eq!(hidden(&w), ["b"]);
}

#[test]
fn the_camera_eases_back_to_the_users_zoom_once_the_last_scene_played_is_in() {
    let mut w = scene_window();
    let run = |w: &mut Window, from: f64, to: f64| {
        let mut t = from;
        while t < to {
            t += 0.1;
            w.time = Some(t);
            w.frame(vec![], Modifiers::NONE);
        }
    };
    let canvas = w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
    let before = w.editor.view().shown(canvas);
    // Paying, framed at 150%, then played on to the last, which shows all.
    w.editor.go_to_scene(1, 0.0);
    run(&mut w, 0.0, 4.0);
    assert!((w.editor.view().zoom - 1.5).abs() < 1e-6);
    w.editor.toggle_play(4.0);
    run(&mut w, 4.0, 12.0);
    // The camera framed all of it, then eased back to where the view was before it first
    // moved, at 100%, the zoom the user had, however it moved between the scenes.
    let view = w.editor.view();
    assert!((view.zoom - 1.0).abs() < 1e-3, "{view:?}");
    let after = view.shown(canvas);
    assert!(
        (after.x - before.x).abs() < 1.0 && (after.y - before.y).abs() < 1.0,
        "{before:?} {after:?}"
    );
}

/// Billing in the first scene and Paying in the second, with a server and an archive in no
/// tag, so in every scene, while viewing at time 0.
fn scene_window() -> Window {
    use hiero_core::tags::{DiagramScene, DiagramTag};
    let mut w = Window::with(serde_json::json!([
        { "id": "b", "kind": "application", "label": "Billing", "x": 400, "y": 0,
          "tags": ["bill"] },
        { "id": "s", "kind": "application", "label": "Server", "x": 400, "y": 300 },
        { "id": "p", "kind": "application", "label": "Paying", "x": 1400, "y": 900,
          "tags": ["pay"] },
        { "id": "x", "kind": "application", "label": "Archive", "x": 2600, "y": 1800 },
    ]));
    let tag = |id: &str| DiagramTag {
        id: id.into(),
        name: id.into(),
    };
    let scene = |id: &str, tags: &[&str]| DiagramScene {
        id: id.into(),
        name: id.into(),
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
    };
    w.editor.set_tags(
        &[tag("bill"), tag("pay")],
        &[
            scene("billing", &["bill"]),
            scene("paying", &["pay"]),
            scene("all", &["bill", "pay"]),
        ],
    );
    w.editor.set_viewing(true);
    w.editor.set_zoom_percent(100);
    w.time = Some(0.0);
    // Twice: the sidebar is narrower while viewing, and the canvas read is the last frame's.
    w.frame(vec![], Modifiers::NONE);
    w.frame(vec![], Modifiers::NONE);
    w
}

#[test]
fn stepping_on_frames_what_a_scene_adds_easing_there() {
    let mut w = scene_window();
    let canvas = w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
    let view_of = |w: &Window| w.editor.view();
    // The first scene is shown as it is.
    let first = view_of(&w);
    assert_eq!(first.zoom, 1.0);
    assert_eq!(w.editor.zoom_to_remember(), Some(100));
    // Paying shows the server too, which every scene shows: only Paying is framed, at
    // the most, 150%, in the middle of the view.
    w.editor.go_to_scene(1, 0.0);
    w.frame(vec![], Modifiers::NONE);
    w.time = Some(0.45);
    w.frame(vec![], Modifiers::NONE);
    let midway = view_of(&w).zoom;
    assert!(midway > 1.0 && midway < 1.5, "{midway}");
    w.time = Some(1.0);
    w.frame(vec![], Modifiers::NONE);
    let framed = view_of(&w);
    assert!((framed.zoom - 1.5).abs() < 1e-6, "{framed:?}");
    let paying = w.editor.eng.laid(&"p".into()).unwrap().rect.center();
    let at = framed.transform(canvas).pos(paying);
    assert!((at - canvas.center()).length() < 1.0, "{at:?} {canvas:?}");
    // The camera's zoom isn't kept as the user's own.
    assert_eq!(w.editor.zoom_to_remember(), None);
}

#[test]
fn scrolling_or_zooming_stops_the_camera() {
    let mut w = scene_window();
    w.editor.go_to_scene(2, 0.0);
    w.frame(vec![], Modifiers::NONE);
    w.time = Some(0.3);
    w.frame(vec![], Modifiers::NONE);
    // The toolbar zooms in a step, and the camera leaves it there.
    w.editor.zoom_by(1);
    let zoomed = w.editor.view().zoom;
    w.time = Some(0.6);
    w.frame(vec![], Modifiers::NONE);
    w.time = Some(1.0);
    w.frame(vec![], Modifiers::NONE);
    assert_eq!(w.editor.view().zoom, zoomed);
    assert!(w.editor.zoom_to_remember().is_some());
}

#[test]
fn a_perspective_badge_is_drawn_over_its_elements_outlines() {
    let mut w = Window::with(serde_json::json!([
        { "id": "a1", "kind": "application", "label": "CRM", "x": 500, "y": 300,
          "width": 300, "height": 200, "subDiagramId": "d2",
          "perspectives": [{ "name": "Security", "value": "High" }] },
    ]));
    w.editor
        .set_diagram_names([("d2".into(), "Inside".to_owned())].into());
    w.editor.set_perspective(Some("Security"));
    w.frame(vec![], Modifiers::NONE);
    // How many shapes as wide as the element cross its badge, drawn before the badge's
    // text and after it.
    let around = |w: &Window| {
        let text = w
            .shapes
            .iter()
            .position(|s| {
                // Not the value's field in the panel, at the window's left.
                matches!(s, egui::Shape::Text(t) if t.galley.text() == "High" && t.pos.x > 400.0)
            })
            .expect("the badge is drawn");
        // The badge is on the element's top edge, wherever the panel beside the canvas leaves it.
        let corner = w.shapes[text].visual_bounding_rect().center();
        let wide = |shapes: &[egui::Shape]| {
            let bounds = shapes.iter().map(egui::Shape::visual_bounding_rect);
            bounds
                .filter(|r| r.width() > 290.0 && r.width() < 400.0 && r.contains(corner))
                .count()
        };
        (wide(&w.shapes[..text]), wide(&w.shapes[text..]))
    };
    let (idle, _) = around(&w);
    // Pointed at, its lines are thickened.
    let inside = w.at(520.0, 450.0);
    w.frame(vec![Event::PointerMoved(inside)], Modifiers::NONE);
    w.frame(vec![], Modifiers::NONE);
    let (hovered, over) = around(&w);
    assert!(hovered > idle, "the hover outline is drawn: {hovered}");
    assert_eq!(over, 0, "nothing of it over the badge");
    // Selected too, it's outlined.
    w.click(inside, Modifiers::NONE);
    assert_eq!(w.selection(), ["a1"]);
    let (selected, over) = around(&w);
    assert!(selected > hovered, "the selection is drawn: {selected}");
    assert_eq!(over, 0, "nothing of it over the badge");
}

#[test]
fn a_perspective_badge_has_only_its_rounded_end_past_its_element() {
    let long = "Handles customers' personal data";
    let mut w = Window::with(serde_json::json!([
        { "id": "a1", "kind": "application", "label": "CRM", "x": 500, "y": 300,
          "width": 400, "height": 200, "perspectives": [{ "name": "Security", "value": long }] },
    ]));
    w.editor.set_perspective(Some("Security"));
    w.frame(vec![], Modifiers::NONE);
    let text = w
        .shapes
        .iter()
        .position(
            |s| matches!(s, egui::Shape::Text(t) if t.galley.text() == long && t.pos.x > 400.0),
        )
        .expect("the badge is drawn");
    let egui::Shape::Rect(badge) = &w.shapes[text - 1] else {
        panic!("the badge is behind its text");
    };
    let (badge, corner) = (badge.rect, w.at(900.0, 300.0));
    assert!((badge.center().y - corner.y).abs() < 0.5);
    assert!((badge.right() - corner.x - badge.height() / 2.0).abs() < 0.5);
    assert!(badge.width() > 100.0);
}
