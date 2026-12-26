use super::*;
use crate::drawio::to_drawio;
use hiero_core::export::svg::scene_to_svg;
use hiero_core::look::DiagramColors;
use hiero_core::scene::Node;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

#[test]
fn descriptions_are_drawn_at_0_85_times_their_names_size() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "p1", "kind": "process", "label": "Small Step", "description": "Tiny note",
          "fontSize": 10, "x": 40, "y": 40 },
        { "id": "a1", "kind": "application", "label": "Default App",
          "description": "Standard note", "x": 240, "y": 40 },
        { "id": "c1", "kind": "component", "label": "Big Comp", "description": "Large note",
          "fontSize": 24, "x": 480, "y": 40 },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE);
    let svg = scene_to_svg("Test", &scene(&e));
    // The size the text is drawn in: the last `<text` before it.
    let size_of = |text: &str| {
        let end = svg.find(&format!(">{text}<")).unwrap();
        let start = svg[..end].rfind("<text").unwrap();
        let tag = &svg[start..end];
        let at = tag.find("font-size=\"").unwrap() + "font-size=\"".len();
        tag[at..].split('"').next().unwrap().to_owned()
    };
    assert_eq!(size_of("Tiny note"), "9");
    assert_eq!(size_of("Standard note"), "14");
    assert_eq!(size_of("Large note"), "20");
    let xml = to_drawio(&e, "Test", None, None);
    for (text, size) in [("Tiny note", 9), ("Standard note", 14), ("Large note", 20)] {
        assert!(
            xml.contains(&format!("font-size: {size}px&quot;&gt;{text}")),
            "{text} in {size} px"
        );
    }
}

#[test]
fn relationships_between_entities_have_dots_for_their_cardinality() {
    use hiero_core::arrow_style::RelationEnd;
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "a", "kind": "entity", "label": "Customer", "x": 40, "y": 40 },
        { "id": "b", "kind": "entity", "label": "Order", "x": 400, "y": 40 },
        { "id": "c", "kind": "entity", "label": "Line", "x": 400, "y": 300 },
        { "id": "d", "kind": "entity", "label": "Product", "x": 40, "y": 300 },
        { "id": "p", "kind": "process", "label": "Bill", "x": 800, "y": 40 },
    ]))
    .unwrap();
    // A relationship drops what only other arrows have, such as a manual type or payload.
    let arrows = serde_json::from_value(serde_json::json!([
        { "id": "r1", "sourceId": "a", "targetId": "b", "mode": "manual", "payload": "file" },
        { "id": "r2", "sourceId": "b", "targetId": "c", "entityRelation": "one-to-many" },
        { "id": "r3", "sourceId": "c", "targetId": "d", "entityRelation": "many-to-many" },
        { "id": "k1", "sourceId": "p", "targetId": "b" },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, arrows, DiagramColors::default())
        .with_measure(&ESTIMATE);
    let drawn = drawn_arrows(&e, e.layout(), None);
    let look = |id: &str| &drawn.iter().find(|a| a.id.0 == id).unwrap().look;
    let dot = Some(RelationEnd::ManyDot);
    assert_eq!(look("r1").ends, Some((None, None)));
    assert!(!look("r1").dashed);
    assert!(look("r1").payload.is_none());
    assert_eq!(look("r2").ends, Some((None, dot)));
    assert_eq!(look("r3").ends, Some((dot, dot)));
    assert_eq!(
        look("k1").ends,
        None,
        "an arrow to an entity keeps its head"
    );

    let svg = scene_to_svg("Test", &scene(&e));
    assert_eq!(svg.matches(r#"r="5""#).count(), 3);
    let xml = to_drawio(&e, "Test", None, None);
    assert_eq!(xml.matches("endArrow=oval;endFill=1").count(), 2);
    assert_eq!(xml.matches("endSize=10").count(), 2);
    assert_eq!(
        xml.matches("startArrow=oval;startFill=1;startSize=10")
            .count(),
        1
    );
    assert!(xml.contains("endArrow=none;endFill=0"));
}

#[test]
fn an_entity_lists_its_attributes_only_while_the_diagram_shows_them() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "e1", "kind": "entity", "label": "Order", "x": 40, "y": 40,
          "attributes": [
              { "name": "id", "type": "uuid", "required": true },
              { "name": "note", "type": "string" },
          ] },
    ]))
    .unwrap();
    let mut e = Engine::<Conceptual>::new(elements, Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE);
    let hidden = e.layout()[0].rect;
    let svg = scene_to_svg("Test", &scene(&e));
    assert!(!svg.contains(">uuid<") && !svg.contains(": uuid"));
    let mut settings = e.settings().clone();
    settings.fields.insert(
        hiero_core::entity_attributes::SHOW_ENTITY_ATTRIBUTES.into(),
        serde_json::Value::Bool(true),
    );
    e.set_settings(settings);
    // It grows to fit them, on the grid, keeping its stored size.
    let shown = e.layout()[0].rect;
    assert!(shown.height > hidden.height, "{shown:?} over {hidden:?}");
    assert_eq!(shown.height % 20.0, 0.0);
    assert_eq!(e.elements()[0].height, None);
    let svg = scene_to_svg("Test", &scene(&e));
    // A required name bold, then its type; an optional one lighter, with a question mark.
    assert!(svg.contains(r#"font-weight="600">id</text>"#), "{svg}");
    assert!(svg.contains(">: uuid</text>"));
    assert!(svg.contains(">note</text>"));
    assert!(svg.contains(">?: string</text>"));
    assert!(svg.contains(r#"opacity="0.78""#));
    // The line under its name.
    assert!(svg.contains(r#"opacity="0.55""#));
    let xml = to_drawio(&e, "Test", None, None);
    assert!(xml.contains("&lt;b&gt;id&lt;/b&gt;: uuid"), "{xml}");
    assert!(xml.contains("opacity: 0.78&quot;&gt;note?: string"));
}

#[test]
fn draws_figures_regions_and_connectors() {
    let mut n = 0;
    let mut e = Engine::<Conceptual>::new(Vec::new(), Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE)
        .with_ids(move || {
            n += 1;
            format!("id{n}")
        });
    e.add_at_free_position(ConceptualKind::Domain);
    e.add_at_free_position(ConceptualKind::Actor);
    e.add_at_free_position(ConceptualKind::Application);
    let cid = e.add_connection(&"id2".into(), &"id3".into()).unwrap();
    let mut props = e.connection(&cid).unwrap().props.clone();
    props.connector = Some("API".into());
    props.payload = crate::model::ArrowPayload::File;
    e.set_connection_props(&cid, props);
    let svg = scene_to_svg("Test", &scene(&e));
    // What the arrow carries, a page, beside its start.
    let arrow = &drawn_arrows(&e, e.layout(), None)[0].look;
    let page = hiero_core::arrow_labels::payload_icon_placement(
        arrow.from,
        arrow.to,
        arrow.payload,
        false,
    )
    .unwrap();
    let (outline, _) =
        hiero_core::arrow_labels::payload_icon_paths(crate::model::ArrowPayload::File, page);
    assert!(svg.contains(&format!(r#"d="{outline}""#)));
    // The domain in the domain colour, bordered in a shade of it, with its name on top.
    let border = hiero_core::color::border_for("#f5f5f5");
    assert!(svg.contains(&format!(
        r##"fill="#f5f5f5" stroke="{border}" stroke-width="2""##
    )));
    // The application bordered in a shade of its fill.
    let border = hiero_core::color::border_for("#d0e6fb");
    assert!(svg.contains(&format!(r##"fill="#d0e6fb" stroke="{border}""##)));
    // The actor's figure.
    assert!(svg.contains(r#"<path d="M4 45 A20 20 0 0 1 44 45 Z"/>"#));
    // The connector box in the connectors colour.
    assert!(svg.contains(r##"rx="3" fill="#cfd4da""##));
    assert!(svg.contains(">API</text>"));
}

#[test]
fn an_arrows_text_and_transformation_move_along_its_line() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "j1", "kind": "job", "label": "Sync", "x": 0, "y": 0 },
        { "id": "j2", "kind": "job", "label": "Load", "x": 600, "y": 0 },
    ]))
    .unwrap();
    let connections = serde_json::from_value(serde_json::json!([
        { "id": "k1", "sourceId": "j1", "targetId": "j2", "label": "Sends",
          "transformation": "Map" },
    ]))
    .unwrap();
    let mut e = Engine::<Conceptual>::new(elements, connections, DiagramColors::default())
        .with_measure(&ESTIMATE);
    let look = |e: &Engine<Conceptual>| drawn_arrows(e, e.layout(), None)[0].look.clone();
    let before = look(&e);
    let k1 = hiero_core::model::ConnectionId::from("k1");
    // Its text starts beside the start, and stays moved even to the middle.
    e.set_label_position(&k1, LabelPart::Label, Some(50));
    e.set_label_position(&k1, LabelPart::Transformation, Some(20));
    let after = look(&e);
    assert_eq!(after.label_position, Some(50));
    let middle = after.point_at(50);
    assert_eq!(
        after.label_place().anchor,
        Point::new(middle.x, middle.y - 6.0)
    );
    let (_, rect) = after.transformation.clone().unwrap();
    assert_eq!(rect.center(), after.point_at(20));
    assert_ne!(rect, before.transformation.unwrap().1);
    // Its transformation put back on the middle is left out.
    e.set_label_position(&k1, LabelPart::Transformation, Some(50));
    let props = &e.connection(&k1).unwrap().props;
    assert_eq!(
        (props.label_position, props.transformation_position),
        (Some(50), None)
    );
}

#[test]
fn ends_arrows_on_the_cloud_with_connector_boxes_a_little_way_in() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 0 },
        { "id": "a1", "kind": "application", "label": "CRM", "x": 0, "y": 200, "cloudHosted": true },
        { "id": "a2", "kind": "application", "label": "ERP", "x": 0, "y": 400 },
        { "id": "j1", "kind": "job", "label": "Sync", "x": 400, "y": 230 },
    ]))
    .unwrap();
    let connections = serde_json::from_value(serde_json::json!([
        { "id": "c1", "sourceId": "u1", "targetId": "a1" },
        { "id": "c2", "sourceId": "a1", "targetId": "a2", "connector": "API" },
        { "id": "c3", "sourceId": "j1", "targetId": "a1", "connector": "REST" },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, connections, DiagramColors::default())
        .with_measure(&ESTIMATE);
    let arrows = drawn_arrows(&e, e.layout(), None);
    let arrow = |id: &str| arrows.iter().find(|a| a.id == id.into()).unwrap();
    let cloud = e.laid(&"a1".into()).unwrap().rect;
    assert_eq!(cloud, Rect::new(0.0, 200.0, 200.0, 100.0));

    // The cloud's top dips about 16% of its 98px drawn height below the box's top.
    let down = &arrow("c1").look;
    assert_eq!(down.to.x, down.from.x);
    assert!(down.to.y > 214.0 && down.to.y < 218.0, "{down:?}");
    // From the bottom of the cloud, which touches its box in the middle.
    let below = &arrow("c2").look;
    assert_eq!(below.from.x, below.to.x);
    assert!(below.from.y > 298.0 && below.from.y <= 300.0, "{below:?}");
    // A connector box on an arrow into the cloud overlaps it by 6px.
    let edge = cloud_edge_point(
        Rect::new(1.0, 201.0, 198.0, 98.0),
        Side::Right,
        Point::new(200.0, 250.0),
    );
    let into = arrow("c3");
    let (_, rect) = into.look.connector.clone().unwrap();
    assert!((rect.x - (edge.x - 6.0)).abs() < 0.5, "{rect:?} {edge:?}");
    assert_eq!(into.route.to.y, 250.0);
}

/// An actor and an external application left of an application holding a process, and a
/// component holding another, and a process in nothing, with `connections`.
#[test]
fn an_arrow_hops_over_another_it_crosses_on_the_canvas_and_in_svg() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "l", "kind": "application", "label": "Left", "x": 0, "y": 120 },
        { "id": "r", "kind": "application", "label": "Right", "x": 400, "y": 120 },
        { "id": "t", "kind": "application", "label": "Top", "x": 200, "y": 0 },
        { "id": "b", "kind": "application", "label": "Bottom", "x": 200, "y": 260 },
    ]))
    .unwrap();
    let connections = serde_json::from_value(serde_json::json!([
        { "id": "h", "sourceId": "l", "targetId": "r" },
        { "id": "v", "sourceId": "t", "targetId": "b" },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, connections, DiagramColors::default())
        .with_measure(&ESTIMATE);
    let svg = scene_to_svg("Crossings", &scene(&e));
    assert_eq!(svg.matches("A6 6 0 0 1").count(), 1, "{svg}");
}

fn connectors_on_the_way_in(connections: serde_json::Value) -> Engine<Conceptual> {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "u1", "kind": "actor", "label": "Rep", "x": 0, "y": 200 },
        { "id": "a0", "kind": "application", "label": "Portal", "x": 0, "y": 0 },
        { "id": "a1", "kind": "application", "label": "CRM", "x": 200, "y": 0, "width": 600, "height": 440 },
        { "id": "p1", "kind": "process", "label": "Quote", "x": 400, "y": 200, "parentId": "a1" },
        { "id": "k1", "kind": "component", "label": "Billing", "x": 560, "y": 100, "width": 220, "height": 240, "parentId": "a1" },
        { "id": "p2", "kind": "process", "label": "Invoice", "x": 620, "y": 220, "parentId": "k1" },
        { "id": "p3", "kind": "process", "label": "Refund", "x": 1000, "y": 200 },
    ]))
    .unwrap();
    Engine::<Conceptual>::new(
        elements,
        serde_json::from_value(connections).unwrap(),
        DiagramColors::default(),
    )
    .with_measure(&ESTIMATE)
}

/// Where `look` crosses the vertical line at `x`.
fn y_at(look: &ArrowLook, x: f64) -> f64 {
    look.from.y + (look.to.y - look.from.y) * (x - look.from.x) / (look.to.x - look.from.x)
}

#[test]
fn draws_only_some_arrows_where_all_of_them_route_them() {
    // Two arrows from the application leave its right side at evenly spread points.
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "a", "kind": "application", "label": "CRM", "x": 0, "y": 100 },
        { "id": "b", "kind": "application", "label": "Billing", "x": 600, "y": 0 },
        { "id": "c", "kind": "application", "label": "Payroll", "x": 600, "y": 300 },
    ]))
    .unwrap();
    let connections = serde_json::from_value(serde_json::json!([
        { "id": "ab", "sourceId": "a", "targetId": "b" },
        { "id": "ac", "sourceId": "a", "targetId": "c" },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, connections, DiagramColors::default())
        .with_measure(&ESTIMATE);
    let lines = |eng: &Engine<Conceptual>| -> Vec<Node> {
        scene_of(eng, e.layout(), None)
            .nodes
            .into_iter()
            .filter(|n| matches!(n, Node::Line { .. }))
            .collect()
    };
    let all = lines(&e);
    assert_eq!(all.len(), 2);
    // Drawing one, it's where it is with both, unlike with the other gone.
    let one = lines(
        &e.only(|_| true, true)
            .drawing_arrows(|c| c.id == "ab".into()),
    );
    assert_eq!(one, all[..1]);
    assert_ne!(lines(&e.only(|id| *id != "c".into(), true)), one);
    assert!(lines(&e.only(|_| true, true).drawing_arrows(|_| false)).is_empty());
}

#[test]
fn puts_an_actors_connector_to_a_process_where_the_arrow_crosses_into_its_holder() {
    let e = connectors_on_the_way_in(serde_json::json!([
        { "id": "c1", "sourceId": "u1", "targetId": "p1", "connector": "API" },
        { "id": "c2", "sourceId": "u1", "targetId": "p2", "connector": "API" },
    ]));
    let arrows = drawn_arrows(&e, e.layout(), None);
    let rect = |id: &str| e.laid(&id.into()).unwrap().rect;
    // Into the application for Quote, and into the nearest holder, the component, for
    // Invoice: against its left side, outside it, centred on the arrow.
    for (arrow, holder, process) in [("c1", "a1", "p1"), ("c2", "k1", "p2")] {
        let look = &arrows.iter().find(|a| a.id == arrow.into()).unwrap().look;
        let holder = rect(holder);
        let (_, api) = look.connector.clone().unwrap();
        assert!((api.right() - holder.x).abs() < 0.5, "{api:?} {holder:?}");
        let middle = api.y + api.height / 2.0;
        assert!(
            (middle - y_at(look, holder.x)).abs() < 0.5,
            "{api:?} {look:?}"
        );
        // The arrow runs on through it to the process.
        assert_eq!(look.to.x, rect(process).x);
        let along = look.connector_along.unwrap();
        assert!((look.from.x + (look.to.x - look.from.x) * along - holder.x).abs() < 0.5);
    }
}

#[test]
fn colours_palette_buttons_by_their_elements_borders_or_yellow_fills() {
    let e = Engine::<Conceptual>::new(vec![], vec![], DiagramColors::default());
    let colors = DiagramColors::default();
    let stripes: Vec<(&str, String)> = crate::model::PALETTE
        .iter()
        .map(|entry| {
            (
                entry.palette_label.unwrap_or(entry.label),
                palette_color(&e, entry),
            )
        })
        .collect();
    let of = |label: &str| stripes.iter().find(|(l, _)| *l == label).unwrap().1.clone();
    assert_eq!(of("Actor"), border_for(&colors.applications));
    assert_eq!(of("Application"), border_for(&colors.applications));
    assert_eq!(of("Component"), border_for(&colors.components));
    // A job in the processes' colour now, as a process.
    assert_eq!(of("Job"), of("Process"));
    assert_eq!(of("Process"), border_for(&colors.processes));
    // Sections and domains grey; the data yellow, its fill itself.
    assert_eq!(of("Section"), border_for(&colors.domains));
    assert_eq!(of("Domain"), border_for(&colors.domains));
    for data in ["Entity", "File", "Database", "Storage"] {
        assert_eq!(of(data), colors.data, "{data}");
    }
}

#[test]
fn draws_a_sections_lines_in_its_names_colour() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "s", "kind": "section", "label": "Stage", "x": 0, "y": 0 },
    ]))
    .unwrap();
    let colors = DiagramColors {
        section_names: "#aa3300".into(),
        ..DiagramColors::default()
    };
    let e = Engine::<Conceptual>::new(elements, vec![], colors).with_measure(&ESTIMATE);
    let svg = scene_to_svg("t", &scene(&e));
    assert!(svg.contains(r##"stroke="#aa3300""##), "{svg}");
    let xml = to_drawio(&e, "Test", None, None);
    assert!(xml.contains("strokeColor=#aa3300"), "{xml}");
}

#[test]
fn puts_an_applications_connector_to_a_process_in_another_at_its_edge() {
    let e = connectors_on_the_way_in(serde_json::json!([
        { "id": "c1", "sourceId": "a0", "targetId": "p1", "connector": "API" },
        { "id": "c2", "sourceId": "a0", "targetId": "p2", "connector": "REST" },
    ]));
    let arrows = drawn_arrows(&e, e.layout(), None);
    let rect = |id: &str| e.laid(&id.into()).unwrap().rect;
    for (arrow, holder, process) in [("c1", "a1", "p1"), ("c2", "k1", "p2")] {
        let look = &arrows.iter().find(|a| a.id == arrow.into()).unwrap().look;
        let holder = rect(holder);
        let (_, boxed) = look.connector.clone().unwrap();
        assert!(
            (boxed.right() - holder.x).abs() < 0.5,
            "{boxed:?} {holder:?}"
        );
        let middle = boxed.y + boxed.height / 2.0;
        assert!(
            (middle - y_at(look, holder.x)).abs() < 0.5,
            "{boxed:?} {look:?}"
        );
        assert_eq!(look.to.y, rect(process).y);
        assert!(look.connector_along.is_some());
    }
}

#[test]
fn keeps_the_connector_at_the_target_for_a_process_in_nothing_or_another_source() {
    let e = connectors_on_the_way_in(serde_json::json!([
        { "id": "c1", "sourceId": "u1", "targetId": "p3", "connector": "API" },
        { "id": "c2", "sourceId": "p3", "targetId": "p1", "connector": "REST" },
        { "id": "c3", "sourceId": "a1", "targetId": "p1", "connector": "Internal" },
    ]));
    let arrows = drawn_arrows(&e, e.layout(), None);
    let look = |id: &str| &arrows.iter().find(|a| a.id == id.into()).unwrap().look;
    let rect = |id: &str| e.laid(&id.into()).unwrap().rect;
    // Refund is in no application: the box is against it, and the arrow ends at the box.
    let (_, api) = look("c1").connector.clone().unwrap();
    assert_eq!(api.right(), rect("p3").x);
    assert_eq!(look("c1").to.x, api.x);
    assert_eq!(look("c1").connector_along, None);
    // From a process, not an actor: against the process it goes to.
    let (_, rest) = look("c2").connector.clone().unwrap();
    assert_eq!(rest.x, rect("p1").right());
    assert_eq!(look("c2").connector_along, None);
    // From the application holding the process: at the process, not its own edge.
    let (_, internal) = look("c3").connector.clone().unwrap();
    assert!(
        (internal.right() - rect("a1").x).abs() > 0.5,
        "{internal:?}"
    );
    assert_eq!(look("c3").connector_along, None);
}

#[test]
fn exports_the_connector_on_the_line_the_arrow_going_on_to_the_process() {
    let e = connectors_on_the_way_in(serde_json::json!([
        { "id": "c1", "sourceId": "u1", "targetId": "p1", "connector": "API" },
    ]));
    let arrows = drawn_arrows(&e, e.layout(), None);
    let (_, api) = arrows[0].look.connector.clone().unwrap();
    let svg = scene_to_svg("t", &scene(&e));
    assert!(
        svg.contains(&format!(r#"<rect x="{}" y="{}""#, api.x, api.y)),
        "{api:?}"
    );
    let xml = to_drawio(&e, "Test", None, None);
    let start = xml.find(r#"<mxCell id="c1-connector""#).unwrap();
    let cell = &xml[start..start + xml[start..].find("</mxCell>").unwrap()];
    // A child of the arrow, so it's drawn over it and moves with it.
    assert!(
        cell.contains(r#"parent="c1""#) && cell.contains(r#"value="API""#),
        "{cell}"
    );
    assert!(xml.contains(r#"source="u1" target="p1""#), "{xml}");
}

#[test]
fn draws_a_figure_down_to_the_end_of_its_name() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 0 },
        { "id": "u2", "kind": "actor", "label": "Customer Service Representative", "x": 400, "y": 0 },
        { "id": "a1", "kind": "application", "label": "Customer Relationship Management Suite", "x": 0, "y": 200 },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, vec![], DiagramColors::default())
        .with_measure(&ESTIMATE);
    let laid = |id: &str| e.laid(&id.into()).unwrap();

    // A name on one line fits in the area.
    assert_eq!(drawn_rect(&e, laid("u1")), laid("u1").rect);
    // One on two lines reaches below it, and so does what's drawn.
    let long = laid("u2");
    let drawn = drawn_rect(&e, long);
    assert!(drawn.height > long.rect.height);
    assert_eq!(
        drawn.bottom(),
        component_name_bottom(long.rect, &long.el.label, Shape::Actor, &ESTIMATE)
    );
    // An application's name wraps inside its box.
    assert_eq!(drawn_rect(&e, laid("a1")), laid("a1").rect);
}

#[test]
fn ends_arrows_from_below_a_figure_under_its_name() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 0 },
        { "id": "u2", "kind": "actor", "label": "Customer Service Representative", "x": 400, "y": 0 },
        { "id": "a1", "kind": "application", "label": "CRM", "x": 0, "y": 200 },
        { "id": "a2", "kind": "application", "label": "ERP", "x": 360, "y": 200 },
    ]))
    .unwrap();
    let connections = serde_json::from_value(serde_json::json!([
        { "id": "c1", "sourceId": "u1", "targetId": "a1" },
        { "id": "c2", "sourceId": "u2", "targetId": "a2" },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, connections, DiagramColors::default())
        .with_measure(&ESTIMATE);
    let arrows = drawn_arrows(&e, e.layout(), None);
    let arrow = |id: &str| &arrows.iter().find(|a| a.id == id.into()).unwrap().look;
    let actor = |id: &str| e.laid(&id.into()).unwrap().rect;

    // A name on one line fits in the area, so the arrow starts at its bottom.
    let short = actor("u1");
    assert_eq!(arrow("c1").from.y, short.y + short.height);
    // One on two lines reaches below it, so the arrow starts just under the name.
    let long = actor("u2");
    let name_bottom = component_name_bottom(
        long,
        "Customer Service Representative",
        Shape::Actor,
        &ESTIMATE,
    );
    assert!(name_bottom > long.y + long.height);
    assert_eq!(arrow("c2").from.y, name_bottom + NAME_CLEARANCE);
}

#[test]
fn arrows_touch_a_database_storage_or_file_but_stay_under_its_name() {
    // The database's figure is 342 to 378 across and 201 to 245 down, its middle at 360, 223;
    // the storage's 340 to 380 and 501 to 545; the file's 343 to 377 and 801 to 845.
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "db", "kind": "component", "label": "Orders DB", "componentType": "database", "x": 300, "y": 200 },
        { "id": "left-db", "kind": "application", "label": "API", "x": 40, "y": 200 },
        { "id": "right-db", "kind": "application", "label": "Sync", "x": 520, "y": 200 },
        { "id": "top-db", "kind": "application", "label": "Ingest", "x": 260, "y": 40 },
        { "id": "bot-db", "kind": "application", "label": "Reports", "x": 260, "y": 360 },
        { "id": "st", "kind": "component", "label": "Archive", "componentType": "storage", "x": 300, "y": 500 },
        { "id": "left-st", "kind": "application", "label": "Backup", "x": 40, "y": 500 },
        { "id": "fl", "kind": "file", "label": "Export", "x": 300, "y": 800 },
        { "id": "right-fl", "kind": "application", "label": "Batch", "x": 520, "y": 800 },
        { "id": "bot-fl", "kind": "application", "label": "Reader", "x": 260, "y": 960 },
    ]))
    .unwrap();
    let connections = serde_json::from_value(serde_json::json!([
        { "id": "db-left", "sourceId": "left-db", "targetId": "db" },
        { "id": "db-right", "sourceId": "right-db", "targetId": "db" },
        { "id": "db-top", "sourceId": "top-db", "targetId": "db" },
        { "id": "db-bot", "sourceId": "bot-db", "targetId": "db" },
        { "id": "st-left", "sourceId": "left-st", "targetId": "st" },
        { "id": "fl-right", "sourceId": "right-fl", "targetId": "fl" },
        { "id": "fl-bot", "sourceId": "bot-fl", "targetId": "fl" },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, connections, DiagramColors::default())
        .with_measure(&ESTIMATE);
    let arrows = drawn_arrows(&e, e.layout(), None);
    let to = |id: &str| arrows.iter().find(|a| a.id == id.into()).unwrap().look.to;
    // The cylinder's left, right, and top, in the figure's middle.
    assert_eq!(to("db-left"), Point::new(342.0, 223.0));
    assert_eq!(to("db-right"), Point::new(378.0, 223.0));
    assert_eq!(to("db-top"), Point::new(360.0, 201.0));
    // From below, at the bottom of its 80 px area, under its name.
    assert_eq!(to("db-bot"), Point::new(360.0, 280.0));
    assert_eq!(to("st-left"), Point::new(340.0, 523.0));
    assert_eq!(to("fl-right"), Point::new(377.0, 823.0));
    assert_eq!(to("fl-bot"), Point::new(360.0, 880.0));
    // draw.io attaches the arrow inside the database's cell, on the cylinder's edge.
    let xml = to_drawio(&e, "Conceptual", None, None);
    assert!(
        xml.contains("entryX=0;entryY=0;entryDx=42;entryDy=23;"),
        "{xml}"
    );
}

#[test]
fn fills_a_component_in_its_own_colour_with_text_that_reads_on_it() {
    let component = |colors| {
        let mut e = Engine::<Conceptual>::new(Vec::new(), Vec::new(), colors)
            .with_measure(&ESTIMATE)
            .with_ids(|| "c1".into());
        e.add_at_free_position(ConceptualKind::Component);
        let laid = e.laid(&"c1".into()).unwrap().clone();
        fill_of(&e, &laid)
    };
    // The default is light enough for dark text.
    let (fill, text) = component(DiagramColors::default());
    assert_eq!(fill.as_deref(), Some("#a1c6e9"));
    assert_eq!(text.as_deref(), Some(hiero_core::color::DARK_TEXT));
    // A dark one flips it to white.
    let dark = DiagramColors {
        components: "#0b3d91".into(),
        ..DiagramColors::default()
    };
    let (fill, text) = component(dark);
    assert_eq!(fill.as_deref(), Some("#0b3d91"));
    assert_eq!(text.as_deref(), Some(hiero_core::color::LIGHT_TEXT));
}

#[test]
fn draws_a_file_as_a_page_with_a_folded_corner_in_the_data_colour() {
    let mut e = Engine::<Conceptual>::new(Vec::new(), Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE)
        .with_ids(|| "f1".into());
    e.add_at_free_position(ConceptualKind::File);
    let svg = scene_to_svg("Test", &scene(&e));
    assert!(svg.contains(r##"fill="#ffe599""##));
    assert!(svg.contains(r#"<path d="M17 1 H41 V45 H7 V11 Z"/>"#));
    assert!(svg.contains(r#"<path d="M17 1 V11 H7 Z"/>"#));
    assert!(svg.contains(r#"<line x1="20" y1="9" x2="34" y2="9"/>"#));
    assert!(svg.contains(r#"<line x1="14" y1="37" x2="34" y2="37"/>"#));
    assert!(svg.contains(">File</text>"));
    let drawio = to_drawio(&e, "Test", None, None);
    assert!(drawio.contains("stencil(pZTdbsMgDIWfhvsEt812"));
}

#[test]
fn drawio_exports_with_a_stamp_have_a_legend_beside_the_drawing() {
    let mut e = Engine::<Conceptual>::new(Vec::new(), Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE)
        .with_ids(|| "a1".into());
    e.add_at_free_position(ConceptualKind::Application);
    let plain = to_drawio(&e, "Test", None, None);
    assert!(!plain.contains("legend"));
    let stamp = Stamp {
        generated: "4 Nov 2026".into(),
        version: "Version 3".into(),
    };
    let xml = to_drawio(&e, "Test", None, Some(stamp));
    assert!(xml.contains(r#"id="legend-title" value="Legend""#));
    // The two lines: solid for automated activity, dashed for manual.
    assert!(xml.contains(r#"value="Automated""#) && xml.contains(r#"value="Manual""#));
    assert_eq!(xml.matches(r#"edge="1" parent="1">"#).count(), 2);
    assert_eq!(xml.matches("dashPattern=4 2 4 2").count(), 1);
    // A swatch in each kind's colour.
    for (label, fill) in [
        ("Domain", "#f5f5f5"),
        ("Application", "#d0e6fb"),
        ("Component", "#a1c6e9"),
        ("Interface", "#cfd4da"),
        ("Entity", "#ffe599"),
        ("Process", "#1466b3"),
    ] {
        assert!(xml.contains(&format!(r#"value="{label}""#)), "{label}");
        let border = hiero_core::color::border_for(fill);
        assert!(
            xml.contains(&format!("fillColor={fill};strokeColor={border}")),
            "{fill}"
        );
    }
    // Two to a row: Interface beside Component, Entity beside Process on the bottom row.
    let row_of = |label: &str| {
        let geometry = &xml[xml.find(&format!(r#"value="{label}""#)).unwrap()..];
        let y = geometry.find(r#" y=""#).unwrap() + 4;
        geometry[y..]
            .split('"')
            .next()
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    assert_eq!(row_of("Component"), row_of("Interface"));
    assert_eq!(row_of("Entity"), row_of("Process"));
    assert!(row_of("Entity") > row_of("Interface"));
    assert!(xml.contains(r#"value="Generated 4 Nov 2026""#));
    assert!(xml.contains(r#"id="legend-version" value="Version 3""#));
    // To the right of the drawing, 40 away. Taller than the one application, it starts
    // level with its top, and the page grows to hold it.
    let num = |xml: &str, from: &str, key: &str| -> f64 {
        let xml = &xml[xml.find(from).unwrap()..];
        let at = xml.find(&format!(r#" {key}=""#)).unwrap() + key.len() + 3;
        xml[at..].split('"').next().unwrap().parse().unwrap()
    };
    let (w0, h0) = (
        num(&plain, "<mxGraphModel", "pageWidth"),
        num(&plain, "<mxGraphModel", "pageHeight"),
    );
    // The page is the drawing with a margin of `origin` all round.
    let origin = hiero_core::export::drawio::ORIGIN;
    let (drawn_w, drawn_h) = (w0 - origin * 2.0, h0 - origin * 2.0);
    let card = r#"id="legend" "#;
    assert_eq!(num(&xml, card, "x"), origin + drawn_w + 40.0);
    assert_eq!(num(&xml, card, "y"), origin);
    let height = num(&xml, card, "height");
    assert!(height > drawn_h);
    assert_eq!(num(&xml, "<mxGraphModel", "pageWidth"), w0 + 40.0 + 260.0);
    assert_eq!(
        num(&xml, "<mxGraphModel", "pageHeight"),
        height + origin * 2.0
    );
    // Its border is as wide as the diagram's lines.
    let border = |xml: &str| {
        let style = &xml[xml.find(card).unwrap()..];
        let at = style.find("strokeColor=#9ca3af;strokeWidth=").unwrap() + 32;
        style[at..].split('"').next().unwrap().to_owned()
    };
    assert_eq!(
        border(&xml),
        hiero_core::geometry::fmt_num(e.line_weight().width())
    );
    e.set_line_weight(hiero_core::model::LineWeight::Thin);
    let thin = to_drawio(
        &e,
        "Test",
        None,
        Some(Stamp {
            generated: "4 Nov 2026".into(),
            version: "Version 3".into(),
        }),
    );
    assert_eq!(border(&thin), "1");
}
