use super::*;
use crate::drawio::to_drawio;
use crate::model::PERSON_SIZE;
use hiero_core::export::svg::scene_to_svg;
use hiero_core::model::ConnectionId;
use hiero_core::model::NoColors;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

fn engine(elements: serde_json::Value, connections: serde_json::Value) -> Engine<C4> {
    Engine::<C4>::new(
        serde_json::from_value(elements).unwrap(),
        serde_json::from_value(connections).unwrap(),
        NoColors {},
    )
    .with_measure(&ESTIMATE)
}

#[test]
fn a_relationships_caption_moves_along_its_line() {
    let mut e = engine(
        serde_json::json!([
            { "id": "a", "kind": "system", "label": "A", "x": 0, "y": 0 },
            { "id": "b", "kind": "system", "label": "B", "x": 600, "y": 0 },
            { "id": "c", "kind": "system", "label": "C", "x": 0, "y": 400 },
        ]),
        serde_json::json!([
            { "id": "r1", "sourceId": "a", "targetId": "b", "description": "Calls" },
            { "id": "r2", "sourceId": "a", "targetId": "c" },
        ]),
    );
    let caption = |e: &Engine<C4>| {
        let a = &drawn_arrows(e, e.layout())[0];
        (a.look.caption_at(), a.look.from, a.look.to)
    };
    let (middle, from, to) = caption(&e);
    assert_eq!(middle.x, f64::midpoint(from.x, to.x));
    let r1 = ConnectionId::from("r1");
    e.set_label_position(&r1, LabelPart::Label, Some(25));
    assert!(
        e.announcement.ends_with(": label moved to 25%."),
        "{}",
        e.announcement
    );
    let (at, ..) = caption(&e);
    assert_eq!(at.x, from.x + (to.x - from.x) / 4.0);
    // Put back on the middle, it's left out; while dragged, it's drawn where it's dragged.
    e.set_label_position(&r1, LabelPart::Label, Some(50));
    assert_eq!(e.connection(&r1).unwrap().props.label_position, None);
    e.set_label_preview(Some((r1.clone(), LabelPart::Label, 75)));
    assert_eq!(caption(&e).0.x, from.x + (to.x - from.x) * 0.75);
    assert_eq!(e.connection(&r1).unwrap().props.label_position, None);
    // One with no caption has nothing to move.
    let r2 = ConnectionId::from("r2");
    e.set_label_position(&r2, LabelPart::Label, Some(25));
    assert_eq!(e.connection(&r2).unwrap().props.label_position, None);
}

#[test]
fn colours_elements_blue_green_orange_or_red() {
    let e = engine(
        serde_json::json!([
            { "id": "u", "kind": "person", "label": "Customer", "x": 40, "y": 0 },
            { "id": "v", "kind": "person", "label": "Clerk", "x": 400, "y": 0,
              "color": "green" },
            { "id": "a", "kind": "system", "label": "Banking", "x": 0, "y": 200,
              "description": "Lets customers bank online." },
            { "id": "b", "kind": "system", "label": "Mainframe", "x": 400, "y": 200,
              "color": "orange" },
            { "id": "c", "kind": "system", "label": "E-mail", "x": 800, "y": 200,
              "color": "red" },
            { "id": "d", "kind": "system", "label": "Ledger", "x": 1200, "y": 200,
              "color": "green" },
            { "id": "x", "kind": "boundary", "label": "Shop", "x": 0, "y": 600,
              "color": "red" },
        ]),
        serde_json::json!([
            { "id": "r1", "sourceId": "u", "targetId": "a", "description": "Views balances using" },
        ]),
    );
    let svg = scene_to_svg("Test", &scene(&e));
    for (fill, border) in [
        ("#dae8fc", "#2d5f9e"),
        ("#d5e8d4", "#356b24"),
        ("#ffe6cc", "#b46504"),
        ("#f8cecc", "#9c3530"),
    ] {
        assert!(
            svg.contains(&format!(r#"fill="{fill}" stroke="{border}""#)),
            "{fill}"
        );
    }
    assert!(svg.contains(">[Software System]</text>"));
    assert!(svg.contains(">Lets customers bank online.</text>"));
    // People's heads, in their colour, in a white circle centred on their box's top edge.
    assert!(svg.contains(r##"<circle cx="160" cy="0" r="30" fill="#ffffff""##));
    assert!(svg.contains(r##"<circle cx="160" cy="-4" r="10" fill="#dae8fc""##));
    assert!(svg.contains(r##"<circle cx="520" cy="-4" r="10" fill="#d5e8d4""##));
    // A boundary is only a line, in its colour.
    assert!(svg.contains(r##"fill="none" stroke="#9c3530""##));
    // The relationship is dashed and in the arrow colour, with its description on its middle.
    assert!(svg.contains(r##"stroke="#333333" stroke-width="2" stroke-dasharray="8 4""##));
    assert!(svg.contains(">Views balances using</text>"));
    // On a white box that hides the line under it, drawn before the text.
    let text = svg.find(">Views balances using</text>").unwrap();
    let before = &svg[..text];
    let box_at = before.rfind("<rect ").unwrap();
    assert!(before[box_at..].contains(r##"fill="#ffffff""##));
    assert!(!before[box_at..].contains("stroke="));
}

#[test]
fn zoomed_out_draws_compact_without_changing_the_setting() {
    let mut e = engine(
        serde_json::json!([
            { "id": "a", "kind": "container", "label": "API", "x": 0, "y": 0 },
            { "id": "d", "kind": "container", "label": "Accounts", "x": 400, "y": 0,
              "containerType": "database", "description": "Holds accounts." },
        ]),
        serde_json::json!([
            { "id": "r", "sourceId": "a", "targetId": "d", "description": "Reads from",
              "technology": "SQL" },
        ]),
    );
    let caption_size = |e: &Engine<C4>| {
        drawn_arrows(e, e.layout())[0]
            .look
            .caption
            .as_ref()
            .unwrap()
            .scale
    };
    assert!(!is_compact(&e));
    assert!(scene_to_svg("Test", &scene(&e)).contains(">Holds accounts.</text>"));
    assert!((caption_size(&e) - 1.0).abs() < 1e-9);

    // Zoomed out, it's drawn compact, though the setting is off, and isn't a change.
    let changes = e.changes();
    e.set_zoomed_out(true);
    assert!(is_compact(&e));
    assert_eq!(e.changes(), changes);
    assert!(!e.settings().flag("compact"));
    let svg = scene_to_svg("Test", &scene(&e));
    assert!(!svg.contains(">Holds accounts.</text>"));
    assert!(svg.contains(">Accounts</text>"));
    assert!((caption_size(&e) - COMPACT_SCALE).abs() < 1e-9);

    // Zoomed back in, it's drawn as the setting says.
    e.set_zoomed_out(false);
    assert!(scene_to_svg("Test", &scene(&e)).contains(">Holds accounts.</text>"));
}

#[test]
fn containers_are_drawn_in_their_types_shape() {
    let e = engine(
        serde_json::json!([
            { "id": "w", "kind": "container", "label": "UI", "x": 0, "y": 0,
              "containerType": "web-application", "technology": "Angular" },
            { "id": "s", "kind": "container", "label": "Orders API", "x": 0, "y": 400,
              "containerType": "service" },
            { "id": "q", "kind": "container", "label": "Queue X", "x": 400, "y": 420,
              "containerType": "queue" },
            { "id": "p", "kind": "container", "label": "Plain", "x": 800, "y": 0 },
        ]),
        serde_json::json!([
            { "id": "r", "sourceId": "w", "targetId": "s", "description": "Calls",
              "technology": "JSON/HTTPS" },
            { "id": "r2", "sourceId": "s", "targetId": "q" },
        ]),
    );
    let svg = scene_to_svg("Test", &scene(&e));
    assert!(svg.contains(">[Container: Angular]</text>"));
    assert!(svg.contains(">[JSON/HTTPS]</text>"));
    // The service's hexagon, 200 wide.
    assert!(
        svg.contains(r#"<path d="M0 480L50 400H150L200 480L150 560H50Z""#),
        "{svg}"
    );
    // The plain container is a rounded box.
    assert!(svg.contains(r#"<rect x="800" y="0" width="240" height="160" rx="8""#));
    let arrows = drawn_arrows(&e, e.layout());
    // Down the middle from the website to the service's top.
    assert_eq!(arrows[0].look.to.y, 400.0);
    // Out of the service's right point, level with its middle, into the queue's open end.
    assert_eq!(arrows[1].look.from, Point::new(200.0, 480.0));
    assert_eq!(arrows[1].look.to, Point::new(400.0, 480.0));
}

#[test]
fn exports_boundaries_as_drawio_containers_with_their_elements_inside() {
    let e = engine(
        serde_json::json!([
            { "id": "s", "kind": "boundary", "label": "Banking", "x": 0, "y": 0 },
            { "id": "k", "kind": "boundary", "label": "API", "x": 20, "y": 40,
              "parentId": "s", "boundaryType": "container" },
            { "id": "c", "kind": "component", "label": "Sign In", "x": 40, "y": 80,
              "parentId": "k", "technology": "Spring MVC" },
            { "id": "d", "kind": "container", "label": "Accounts", "x": 1000, "y": 80,
              "containerType": "database" },
        ]),
        serde_json::json!([
            { "id": "r", "sourceId": "c", "targetId": "d", "description": "Reads from",
              "technology": "SQL" },
        ]),
    );
    let xml = to_drawio(&e, "Test", None);
    assert!(xml.contains(r#"id="s" value="&lt;b&gt;Banking&lt;/b&gt;"#));
    assert!(xml.contains("[Software System]"));
    assert!(xml.contains(r#"parent="s""#));
    assert!(xml.contains(r#"parent="k""#));
    assert!(xml.contains("id=\"c-tab-0\""));
    assert!(xml.contains("shape=cylinder3"));
    // The relationship's text on its middle, the technology smaller under it.
    assert!(xml.contains(
        r#"value="Reads from&lt;br&gt;&lt;span style=&quot;font-size: 11px&quot;&gt;[SQL]&lt;/span&gt;""#
    ));
    assert!(xml.contains("dashed=1"));
}

#[test]
fn people_show_their_type_and_description_and_arrows_leave_their_box() {
    let e = engine(
        serde_json::json!([
            { "id": "u", "kind": "person", "label": "Customer", "x": 0, "y": 0,
              "description": "Banks online." },
            { "id": "v", "kind": "person", "label": "Clerk", "x": 400, "y": 0,
              "typeName": "Bank Staff" },
            { "id": "a", "kind": "system", "label": "Banking", "x": 0, "y": 400,
              "typeName": "Core System" },
        ]),
        serde_json::json!([
            { "id": "r", "sourceId": "u", "targetId": "a" },
        ]),
    );
    let person = e.laid(&"u".into()).unwrap();
    assert_eq!(person.rect.size(), PERSON_SIZE);
    let svg = scene_to_svg("Test", &scene(&e));
    assert!(svg.contains(r#"font-size="11" font-weight="400">[Person]</text>"#));
    assert!(svg.contains(">[Bank Staff]</text>"));
    assert!(svg.contains(">[Core System]</text>"));
    assert!(svg.contains(r#"font-size="13" font-weight="400">Banks online.</text>"#));
    // The arrow down from the customer starts on the bottom of their box.
    let from = drawn_arrows(&e, e.layout())[0].look.from;
    assert_eq!(from.y, person.rect.bottom());
}
