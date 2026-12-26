use super::*;
use crate::drawio::{FlexArrow, to_drawio};
use hiero_core::export::drawio::person_shape;
use hiero_core::export::svg::scene_to_svg;
use hiero_core::model::NoColors;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

fn engine(elements: serde_json::Value, connections: serde_json::Value) -> Engine<HighLevel> {
    Engine::<HighLevel>::new(
        serde_json::from_value(elements).unwrap(),
        serde_json::from_value(connections).unwrap(),
        NoColors {},
    )
    .with_measure(&ESTIMATE)
}

fn landscape() -> Engine<HighLevel> {
    engine(
        serde_json::json!([
            { "id": "g", "kind": "group", "label": "Business", "x": 0, "y": 0,
              "width": 400, "height": 200, "color": "green", "fontSize": 24 },
            { "id": "a", "kind": "block", "label": "CRM", "x": 20, "y": 60,
              "parentId": "g" },
            { "id": "e", "kind": "group", "label": "Security", "x": 600, "y": 0,
              "width": 200, "height": 200, "dashed": true },
            { "id": "b", "kind": "block", "label": "Billing", "x": 0, "y": 400,
              "color": "yellow", "fontSize": 20 },
        ]),
        serde_json::json!([
            { "id": "r1", "sourceId": "g", "targetId": "e", "twoWay": true },
            { "id": "r2", "sourceId": "b", "targetId": "g" },
        ]),
    )
}

#[test]
fn names_sit_at_the_top_of_a_group_that_holds_something_and_in_the_middle_otherwise() {
    let e = landscape();
    let laid = |id: &str| e.laid(&id.into()).unwrap().clone();
    let (group, empty, app) = (laid("g"), laid("e"), laid("b"));
    assert_eq!(name_place(&group), NamePlace::Top);
    assert_eq!(name_place(&empty), NamePlace::Middle);
    assert_eq!(name_place(&app), NamePlace::Middle);
    // A 24 px name has a 60 px header, its 30 px line in the middle of it.
    assert_eq!(group.header, 60.0);
    let text = element_text(&group, &ESTIMATE);
    assert_eq!((text.name, text.top), (vec!["Business".into()], 15.0));
    // The empty group's name is in its middle: 200 high, one 20 px line.
    assert_eq!(element_text(&empty, &ESTIMATE).top, 90.0);
    let svg = scene_to_svg("Test", &scene(&e));
    assert!(svg.contains(r#"font-size="24" font-weight="700">Business</text>"#));
    // Every name is bold.
    assert!(svg.contains(r#"font-size="20" font-weight="700">Billing</text>"#));
    assert!(svg.contains(r#"font-size="14" font-weight="700">CRM</text>"#));
}

#[test]
fn an_application_has_its_description_under_its_name_in_a_smaller_regular_font() {
    assert_eq!(description_size(14.0), 12.0);
    assert_eq!(description_size(8.0), 8.0);
    let e = engine(
        serde_json::json!([
            { "id": "a", "kind": "block", "label": "CRM", "x": 0, "y": 0,
              "description": "Leads\nAccounts" },
            { "id": "b", "kind": "block", "label": "Billing", "x": 0, "y": 200,
              "height": 40, "description": "Doesn't fit" },
        ]),
        serde_json::json!([]),
    );
    let laid = |id: &str| e.laid(&id.into()).unwrap().clone();
    // An 18 px name line, a 2 px gap, and two 15 px lines, in the middle of 80 px.
    let text = element_text(&laid("a"), &ESTIMATE);
    assert_eq!(text.name, ["CRM"]);
    assert_eq!(text.description, ["Leads", "Accounts"]);
    assert_eq!(text.top, 15.0);
    // A box with room for only its name leaves the description out.
    assert!(element_text(&laid("b"), &ESTIMATE).description.is_empty());
    let svg = scene_to_svg("Test", &scene(&e));
    assert!(svg.contains(r#"font-size="14" font-weight="700">CRM</text>"#));
    assert!(svg.contains(r#"font-size="12" font-weight="400">Leads</text>"#));
    assert!(svg.contains(r#"font-size="12" font-weight="400">Accounts</text>"#));
    let xml = to_drawio(&e, "Test", None);
    assert!(xml.contains(
        r#"value="&lt;b&gt;CRM&lt;/b&gt;&lt;br&gt;&lt;span style=&quot;font-size: 12px&quot;&gt;Leads&lt;br&gt;Accounts&lt;/span&gt;""#
    ));
    assert!(xml.contains("fontSize=14;fontStyle=0;"));
}

#[test]
fn actors_are_three_people_with_their_name_and_description_under_them() {
    let e = engine(
        serde_json::json!([
            { "id": "p", "kind": "actors", "label": "Technical Team", "x": 40, "y": 40,
              "description": "Builds and runs it", "color": "grey" },
        ]),
        serde_json::json!([]),
    );
    let laid = e.laid(&"p".into()).unwrap().clone();
    assert_eq!(laid.rect, Rect::new(40.0, 40.0, 160.0, 120.0));
    assert_eq!(name_place(&laid), NamePlace::Under);
    // Under the 56 px figures, 4 px down, and 6 px below them.
    let text = element_text(&laid, &ESTIMATE);
    assert_eq!(text.top, 40.0 + 4.0 + 56.0 + 6.0);
    assert_eq!(text.name, ["Technical Team"]);
    assert_eq!(text.description, ["Builds and runs it"]);
    assert_eq!(actors_at(laid.rect), Point::new(80.0, 44.0));
    let svg = scene_to_svg("Test", &scene(&e));
    // Three heads, filled and outlined in grey, and no box.
    assert_eq!(svg.matches("<circle").count(), 3);
    assert!(svg.contains(r##"<g transform="translate(80 44)" fill="#f5f5f5" stroke="#666666""##));
    assert!(!svg.contains(r#"rx="8""#));
    assert!(svg.contains(r#"font-size="14" font-weight="700">Technical Team</text>"#));
    assert!(svg.contains(r#"font-size="12" font-weight="400">Builds and runs it</text>"#));
    let xml = to_drawio(&e, "Test", None);
    // A borderless container for the text, holding the three figures.
    assert!(xml.contains("fillColor=none;strokeColor=none;"));
    assert!(xml.contains("spacingTop=66;"));
    for i in 1..=3 {
        assert!(xml.contains(&format!(r#"id="p-person-{i}""#)));
    }
    assert_eq!(xml.matches(r#"parent="p""#).count(), 3);
    // Each a person in their own box, undistorted: the back ones 32 px apart, and the front
    // one lower, between them.
    assert!(xml.contains(r#"x="40" y="4" width="48" height="46""#));
    assert!(xml.contains(r#"x="72" y="4" width="48" height="46""#));
    assert!(xml.contains(r#"x="56" y="14" width="48" height="46""#));
    assert!(xml.contains(&format!("shape={}", person_shape())));
    // Actors have no border to dash.
    let mut with = e.element(&"p".into()).unwrap().props.clone();
    with.dashed = true;
    assert!(!crate::rules::kept(HighLevelKind::Actors, with).dashed);
}

#[test]
fn draws_each_element_in_its_colour_and_border() {
    let e = landscape();
    let svg = scene_to_svg("Test", &scene(&e));
    // Green, yellow, the block's usual blue, and the empty group's usual grey, which is
    // dashed.
    for (fill, border) in [
        ("#d5e8d4", "#356b24"),
        ("#fff2cc", "#9a7210"),
        ("#dae8fc", "#2d5f9e"),
        ("#f5f5f5", "#666666"),
    ] {
        assert!(
            svg.contains(&format!(r#"fill="{fill}" stroke="{border}""#)),
            "{fill}"
        );
    }
    assert!(svg.contains(r##"stroke="#666666" stroke-width="1.5" stroke-dasharray="8 4""##));
}

#[test]
fn arrows_are_wide_and_leave_a_gap_at_each_end() {
    let e = landscape();
    let arrows = drawn_arrows(&e, e.layout());
    // Straight across from the group's right to the empty group's left, both 200 high.
    let a = &arrows[0];
    assert_eq!(a.from, Point::new(406.0, 100.0));
    assert_eq!(a.to, Point::new(594.0, 100.0));
    assert!(a.two_way);
    let outline = arrow_outline(a.from, a.to, true);
    assert_eq!(outline.len(), 10);
    assert!(outline.contains(&Point::new(406.0, 100.0)));
    assert!(outline.contains(&Point::new(594.0, 100.0)));
    assert!(outline.contains(&Point::new(576.0, 82.0)));
    // A one-way arrow's tail is as wide as its shaft.
    let one = arrow_outline(Point::new(0.0, 0.0), Point::new(100.0, 0.0), false);
    assert_eq!(
        one,
        [
            Point::new(0.0, 8.0),
            Point::new(82.0, 8.0),
            Point::new(82.0, 18.0),
            Point::new(100.0, 0.0),
            Point::new(82.0, -18.0),
            Point::new(82.0, -8.0),
            Point::new(0.0, -8.0),
        ]
    );
}

#[test]
fn drawio_arrows_leave_the_scenes_shaft_between_two_heads() {
    // As far apart as the enterprise sample's layers: 40 px, too short for the end gaps.
    let arrow = DrawnArrow {
        id: "c".into(),
        source_id: "a".into(),
        target_id: "b".into(),
        from: Point::new(0.0, 0.0),
        to: Point::new(0.0, 40.0),
        two_way: true,
    };
    for stroke in [1.0, 1.5, 2.0] {
        let shape = FlexArrow::new(&arrow, stroke);
        // How far draw.io's head reaches in from the end, and how wide it draws things.
        let reach = stroke / 2.0 + shape.head_size * 3.0 + stroke;
        assert!((reach - HEAD_LENGTH).abs() < 0.01, "{stroke}: {reach}");
        let shaft = shape.width + (stroke - 1.0).max(0.0);
        assert!((shaft - SHAFT_WIDTH).abs() < 0.01);
        assert!((shaft + shape.head_width + stroke - HEAD_WIDTH).abs() < 0.01);
    }
    // Shorter still, the heads shrink to half each, as in the scene, rather than overlap.
    let short = DrawnArrow {
        to: Point::new(0.0, 24.0),
        ..arrow
    };
    let shape = FlexArrow::new(&short, 1.5);
    assert!((0.75 + shape.head_size * 3.0 + 1.5 - 12.0).abs() < 0.01);
}

#[test]
fn a_groups_description_sits_under_its_name_in_a_taller_header() {
    let group_with = |description: &str| {
        let e = engine(
            serde_json::json!([
                { "id": "g", "kind": "group", "label": "Business", "x": 0, "y": 0,
                  "width": 400, "height": 200, "description": description },
                { "id": "a", "kind": "block", "label": "CRM", "x": 20, "y": 60,
                  "parentId": "g" },
            ]),
            serde_json::json!([]),
        );
        let group = e.laid(&"g".into()).unwrap().clone();
        (e, group)
    };
    // A 20 px line for the 16 px name, 2 px, three 18 px lines of 14 px under it, and
    // 8 px above and below: 92, so 100 on the grid, the 76 px of text in its middle.
    // Blank lines are left out.
    let (e, group) = group_with("Sales & marketing\n\nSupport\nBack office");
    assert_eq!(group.header, 100.0);
    let text = element_text(&group, &ESTIMATE);
    assert_eq!(
        text.description,
        ["Sales & marketing", "Support", "Back office"]
    );
    assert_eq!((text.small.size, text.top), (14.0, 12.0));
    let xml = to_drawio(&e, "Test", None);
    assert!(xml.contains(
        "&lt;b&gt;Business&lt;/b&gt;&lt;br&gt;&lt;span style=&quot;font-size: 14px&quot;&gt;Sales &amp;amp; marketing&lt;br&gt;Support&lt;br&gt;Back office&lt;/span&gt;"
    ), "{xml}");
    assert!(xml.contains("spacingTop=12"), "{xml}");
    // Longer text wraps across the 380 px inside the group, to three lines in a smaller
    // font, which draw.io gets too; nothing is cut.
    let (e, group) = group_with(&"word ".repeat(40));
    let text = element_text(&group, &ESTIMATE);
    assert_eq!(text.description.len(), 3);
    assert!(text.small.size < 14.0);
    assert_eq!(text.small.line_height, line_height(text.small.size));
    assert_eq!(text.description.join(" ").split(' ').count(), 40);
    assert!(!text.description.concat().contains('…'));
    let xml = to_drawio(&e, "Test", None);
    assert!(xml.contains(&format!("font-size: {}px", fmt_num(text.small.size))));
}

#[test]
fn an_empty_groups_description_shrinks_to_fit_rather_than_being_cut() {
    let e = engine(
        serde_json::json!([
            { "id": "e", "kind": "group", "label": "Security", "x": 0, "y": 0,
              "width": 200, "height": 120, "description": "word ".repeat(40) },
        ]),
        serde_json::json!([]),
    );
    let group = e.laid(&"e".into()).unwrap().clone();
    assert_eq!(name_place(&group), NamePlace::Middle);
    let text = element_text(&group, &ESTIMATE);
    assert!(text.small.size < 14.0, "{text:?}");
    assert_eq!(text.description.join(" ").split(' ').count(), 40);
    assert!(!text.description.concat().contains('…'));
    // It fits the room under the name: 120 px less 8 px above and below.
    assert!(text.height(name_style(&group)) <= 104.0, "{text:?}");
    let xml = to_drawio(&e, "Test", None);
    assert!(xml.contains(&format!("font-size: {}px", fmt_num(text.small.size))));
}

#[test]
fn exports_groups_as_drawio_containers_and_arrows_as_attached_wide_arrows() {
    let e = landscape();
    let xml = to_drawio(&e, "Test", None);
    assert!(xml.contains(r#"id="a" value="&lt;b&gt;CRM&lt;/b&gt;""#));
    assert!(xml.contains(r#"parent="g""#));
    assert!(xml.contains("container=1"));
    assert!(xml.contains(r#"id="g" value="&lt;b&gt;Business&lt;/b&gt;""#));
    assert!(xml.contains("fontSize=24;fontStyle=0;"));
    assert!(xml.contains("verticalAlign=top;spacing=0;spacingTop=15"));
    // The empty group's name is in its middle, and its border dashed.
    let empty = xml.find(r#"id="e""#).unwrap();
    let line = &xml[empty..xml[empty..].find('\n').unwrap() + empty];
    assert!(line.contains("verticalAlign=middle"));
    assert!(line.contains("dashed=1;dashPattern=8 4"));
    assert!(xml.contains("shape=flexArrow"));
    assert!(xml.contains(r#"source="g" target="e""#));
    assert!(xml.contains("startArrow=block"));
    assert!(xml.contains("startArrow=none"));
    // The arrow leaves the group 6 px off its right side, half way down.
    assert!(xml.contains("exitX=0;exitY=0;exitDx=406;exitDy=100"));
}
