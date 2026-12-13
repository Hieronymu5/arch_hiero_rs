//! What C4 diagram files carry from Structurizr, with the prototype's messages (its
//! `diagram-file-check.spec.ts`): views, dynamic steps, model details, and elements' own
//! kinds, boundaries, shapes, and looks. Each comes back unchanged through a file and the
//! store.

use hiero_core::file::{diagram_file_json, diagram_to_zip};
use hiero_registry::{diagram_from_file, read_diagram_file};
use hiero_store::Store;
use serde_json::{Value, json};

fn file(diagram: Value) -> Value {
    json!({"format": "arch-hiero-diagram", "version": 1, "diagram": diagram})
}

fn refused(diagram: Value) -> String {
    match diagram_from_file(&file(diagram.clone())) {
        Ok(_) => panic!("accepted: {diagram:#}"),
        Err(e) => e.0,
    }
}

fn accepted(diagram: Value) {
    if let Err(e) = diagram_from_file(&file(diagram)) {
        panic!("{}", e.0);
    }
}

/// `diagram` with `changes` merged into its top level.
fn with(mut diagram: Value, changes: Value) -> Value {
    for (k, v) in changes.as_object().unwrap() {
        if v.is_null() {
            diagram.as_object_mut().unwrap().remove(k);
        } else {
            diagram[k] = v.clone();
        }
    }
    diagram
}

/// `diagram` with `changes` merged into the element `id`.
fn element(mut diagram: Value, id: &str, changes: Value) -> Value {
    let elements = diagram["elements"].as_array_mut().unwrap();
    let e = elements.iter_mut().find(|e| e["id"] == id).unwrap();
    for (k, v) in changes.as_object().unwrap() {
        e[k] = v.clone();
    }
    diagram
}

fn shop() -> Value {
    json!({
        "id": "c",
        "name": "Shop",
        "type": "c4",
        "elements": [{"id": "s", "kind": "system", "label": "Shop", "x": 40, "y": 40}],
        "connections": [],
        "structurizrView": {
            "key": "shop_context-1",
            "scopeId": "s",
            "automaticLayout": {"rankDirection": "LeftRight", "rankSeparation": 120, "nodeSeparation": 0}
        },
        "createdAt": "2026-11-05T10:00:00.000Z",
        "updatedAt": "2026-11-05T10:00:00.000Z"
    })
}

fn view(settings: Value) -> Value {
    with(shop(), json!({"structurizrView": settings}))
}

#[test]
fn a_view_takes_a_key_an_environment_a_scope_and_an_automatic_layout() {
    accepted(shop());
    accepted(view(json!({"environment": "Live"})));
    assert_eq!(
        refused(view(json!({"key": "Shop context"}))),
        "The diagram, its Structurizr view: A view key can only have letters, digits, hyphens and underscores."
    );
    assert_eq!(
        refused(view(json!({"scopeId": "nope"}))),
        "The diagram, its Structurizr view: The scope nope isn’t in the diagram."
    );
    assert_eq!(
        refused(view(json!({"automaticLayout": {"rankDirection": "Down"}}))),
        "The diagram, its Structurizr view, its automatic layout: “rankDirection” must be one of: TopBottom, BottomTop, LeftRight, RightLeft."
    );
    assert_eq!(
        refused(view(
            json!({"automaticLayout": {"rankDirection": "TopBottom", "rankSeparation": 2.5}})
        )),
        "The diagram, its Structurizr view, its automatic layout: “rankSeparation” must be a whole number from 0 to 2000."
    );
    // Only on C4 diagrams, and left out when empty.
    assert_eq!(
        refused(view(json!({}))),
        "The diagram: “structurizrView” must be left out when it’s empty or the default."
    );
    let flowchart = with(
        shop(),
        json!({"type": "flowchart", "elements": [], "structurizrView": {"key": "a"}}),
    );
    assert_eq!(
        refused(flowchart),
        "The diagram: “structurizrView” isn’t a field a diagram has."
    );
    // Compact is true, or left out.
    accepted(with(shop(), json!({"compact": true})));
    assert_eq!(
        refused(with(shop(), json!({"compact": false}))),
        "The diagram: “compact” must be left out when it’s empty or the default."
    );
}

#[test]
fn only_a_dynamic_diagrams_relationships_have_an_order_answers_and_repeats() {
    let steps = with(
        shop(),
        json!({
            "structurizrView": null,
            "elements": [
                {"id": "s", "kind": "system", "label": "Shop", "x": 40, "y": 40},
                {"id": "p", "kind": "person", "label": "Customer", "x": 400, "y": 40}
            ],
            "connections": [
                {"id": "a", "sourceId": "p", "targetId": "s", "order": "1"},
                {"id": "b", "sourceId": "p", "targetId": "s", "order": "2"},
                {"id": "c", "sourceId": "s", "targetId": "p", "order": "3", "kind": "return"}
            ]
        }),
    );
    accepted(with(steps.clone(), json!({"subtype": "dynamic"})));
    assert_eq!(
        refused(steps.clone()),
        "The relationship from “Customer” to “Shop”: Only a dynamic diagram’s relationships have an order."
    );
    assert_eq!(
        refused(with(
            steps,
            json!({
                "subtype": "dynamic",
                "connections": [{"id": "a", "sourceId": "p", "targetId": "s", "order": "1 a"}]
            })
        )),
        "The relationship from “Customer” to “Shop”: An order can only have letters, digits, dots, hyphens and underscores."
    );
}

fn details() -> Value {
    json!({
        "modelId": "voyago.booking",
        "labels": ["Microservice", "JVM"],
        "url": "https://voyago.example/services/booking",
        "properties": {"owner": "Team Booking", "tier": "1"},
        "perspectives": [
            {"name": "Security", "description": "Holds PSP tokens.", "value": "High"},
            {"name": "Ownership", "url": "https://voyago.example/owners/booking"}
        ]
    })
}

fn containers() -> Value {
    let mut booking = json!({"id": "s", "kind": "container", "label": "Booking", "parentId": "b", "x": 80, "y": 100});
    let mut relationship =
        json!({"id": "r", "sourceId": "s", "targetId": "d", "description": "Reads"});
    for (k, v) in details().as_object().unwrap() {
        booking[k] = v.clone();
        relationship[k] = v.clone();
    }
    json!({
        "id": "c",
        "name": "Containers",
        "type": "c4",
        "subtype": "container",
        "elements": [
            {"id": "b", "kind": "boundary", "label": "Booking Platform", "modelId": "voyago", "x": 40, "y": 40},
            booking,
            {"id": "d", "kind": "container", "label": "Bookings", "parentId": "b", "x": 400, "y": 100}
        ],
        "connections": [relationship],
        "createdAt": "2026-11-25T10:00:00.000Z",
        "updatedAt": "2026-11-25T10:00:00.000Z"
    })
}

fn booking(changes: Value) -> Value {
    element(containers(), "s", changes)
}

#[test]
fn model_details_are_on_every_element_and_relationship() {
    accepted(containers());
    let flowchart = json!({
        "id": "f", "name": "F", "type": "flowchart",
        "elements": [{"id": "p", "kind": "process", "label": "Ship", "modelId": "ship", "x": 0, "y": 0}],
        "connections": [],
        "createdAt": "2026-11-25T10:00:00.000Z", "updatedAt": "2026-11-25T10:00:00.000Z"
    });
    assert_eq!(
        refused(flowchart),
        "“Ship”: “modelId” isn’t a field a Process has."
    );
    for (field, empty) in [
        ("modelId", json!(" ")),
        ("labels", json!([])),
        ("url", json!("")),
        ("properties", json!({})),
        ("perspectives", json!([])),
    ] {
        assert_eq!(
            refused(booking(json!({ field: empty }))),
            format!("“Booking”: “{field}” must be left out when it’s empty or the default.")
        );
    }
}

#[test]
fn structurizr_tags_urls_properties_and_perspectives_follow_its_rules() {
    // A C4 element's perspectives keep to Structurizr's: no badge colour or border.
    assert_eq!(
        refused(booking(
            json!({"perspectives": [{"name": "Security", "color": "red"}]})
        )),
        "“Booking” perspective 1: “color” isn’t a field a perspective has."
    );
    assert_eq!(
        refused(booking(json!({"labels": ["JVM", "JVM"]}))),
        "“Booking”: The Structurizr tag “JVM” is there twice."
    );
    assert_eq!(
        refused(booking(json!({"labels": ["Java, Spring"]}))),
        "“Booking”: A Structurizr tag can’t have a comma in it."
    );
    assert_eq!(
        refused(booking(json!({"labels": ["x".repeat(101)]}))),
        "“Booking”: A Structurizr tag must be 100 characters or fewer."
    );
    let mut relationship = containers();
    relationship["connections"][0]["labels"] = json!(["Async", " "]);
    assert_eq!(
        refused(relationship),
        "The relationship from “Booking” to “Bookings”: “labels” must be a list of text."
    );
    for url in [
        "javascript:alert(1)",
        "ftp://files",
        "voyago.example",
        "https://",
    ] {
        assert_eq!(
            refused(booking(json!({ "url": url }))),
            "“Booking”: A URL must start with http:// or https://.",
            "{url}"
        );
    }
    assert_eq!(
        refused(booking(
            json!({"perspectives": [{"name": "Cost", "url": "data:text/html,x"}]})
        )),
        "“Booking” perspective 1: A URL must start with http:// or https://."
    );
    accepted(booking(json!({"url": "HTTP://VOYAGO.EXAMPLE"})));
    assert_eq!(
        refused(booking(json!({"properties": {" ": "x"}}))),
        "“Booking”: A property’s name must not be blank."
    );
    assert_eq!(
        refused(booking(json!({"properties": {"tier": 1}}))),
        "“Booking”: The property “tier” must be text."
    );
    assert_eq!(
        refused(booking(json!({"properties": {"tier": " "}}))),
        "“Booking”: The property “tier” must be left out when it’s empty."
    );
    assert_eq!(
        refused(booking(json!({"properties": ["tier"]}))),
        "“Booking”: “properties” must be an object."
    );
    assert_eq!(
        refused(booking(
            json!({"perspectives": [{"name": "Cost"}, {"name": "Cost", "value": "Low"}]})
        )),
        "“Booking”: The perspective “Cost” is there twice."
    );
    assert_eq!(
        refused(booking(json!({"perspectives": [{"value": "High"}]}))),
        "“Booking” perspective 1: Enter the perspective’s name."
    );
    assert_eq!(
        refused(booking(
            json!({"perspectives": [{"name": "Cost", "colour": "red"}]})
        )),
        "“Booking” perspective 1: “colour” isn’t a field a perspective has."
    );
    assert_eq!(
        refused(booking(
            json!({"perspectives": [{"name": "Cost", "value": ""}]})
        )),
        "“Booking” perspective 1: “value” must be left out when it’s empty or the default."
    );
}

fn deployment() -> Value {
    json!({
        "id": "d",
        "name": "Live",
        "type": "c4",
        "subtype": "deployment",
        "elements": [
            {
                "id": "n", "kind": "boundary", "boundaryType": "deployment-node",
                "technology": "Amazon EKS", "instanceCount": "3-12", "label": "Cluster",
                "x": 20, "y": 20, "width": 600, "height": 400
            },
            {"id": "g", "kind": "boundary", "boundaryType": "group", "label": "Partners", "x": 700, "y": 20},
            {"id": "p", "kind": "element", "typeName": "Policy", "label": "Travel policy", "x": 700, "y": 500},
            {
                "id": "lb", "kind": "infrastructure-node", "technology": "AWS ALB",
                "label": "Load balancer", "parentId": "n", "x": 40, "y": 40
            },
            {
                "id": "bot", "kind": "container", "c4Shape": "robot", "fillColor": "#08427b",
                "strokeColor": "#444444", "fontColor": "#ffffff", "borderStyle": "dotted",
                "opacity": 60, "label": "Assistant", "parentId": "n", "x": 320, "y": 40
            }
        ],
        "connections": [{"id": "r", "sourceId": "bot", "targetId": "lb"}],
        "createdAt": "2026-11-26T10:00:00.000Z",
        "updatedAt": "2026-11-26T10:00:00.000Z"
    })
}

#[test]
fn elements_from_structurizr_take_their_kinds_boundaries_shapes_and_colours() {
    accepted(deployment());
    assert_eq!(
        refused(element(deployment(), "g", json!({"technology": "AWS"}))),
        "“Partners”: “technology” isn’t a field a Boundary has."
    );
    assert!(
        refused(element(deployment(), "n", json!({"instanceCount": "lots"})))
            .starts_with("“Cluster”: Enter a whole number")
    );
    assert_eq!(
        refused(element(deployment(), "g", json!({"c4Shape": "robot"}))),
        "“Partners”: A boundary has no shape of its own: “c4Shape” isn’t a field a boundary has."
    );
    assert!(
        refused(element(deployment(), "bot", json!({"c4Shape": "octagon"}))).starts_with(
            "“Assistant”: “c4Shape” must be one of: box, square, person, browser, folder, terminal, bucket"
        )
    );
    assert_eq!(
        refused(element(
            deployment(),
            "bot",
            json!({"fillColor": "#08427B"})
        )),
        "“Assistant”: “fillColor” must be a color such as #1168bd, in lower case."
    );
    assert_eq!(
        refused(element(deployment(), "bot", json!({"opacity": 100}))),
        "“Assistant”: “opacity” must be left out when it’s empty or the default."
    );
    for opacity in [json!(101), json!(12.5), json!(-1)] {
        assert_eq!(
            refused(element(deployment(), "bot", json!({ "opacity": opacity }))),
            "“Assistant”: “opacity” must be a whole number from 0 to 100."
        );
    }
    assert_eq!(
        refused(element(
            deployment(),
            "bot",
            json!({"borderStyle": "solid"})
        )),
        "“Assistant”: “borderStyle” must be left out when it’s empty or the default."
    );
}

#[test]
fn an_icon_is_an_images_base64_data_uri_small_enough_to_keep() {
    let icon = "data:image/png;base64,iVBORw0KGgo=";
    accepted(element(deployment(), "bot", json!({ "icon": icon })));
    accepted(element(deployment(), "n", json!({ "icon": icon })));
    for bad in [
        json!("https://icons.example/bot.png"),
        json!("data:text/html;base64,PGI+"),
        json!(42),
    ] {
        assert_eq!(
            refused(element(deployment(), "bot", json!({ "icon": bad }))),
            "“Assistant”: “icon” must be a PNG, JPEG, GIF, WebP, or SVG image as a Base64 data URI."
        );
    }
    let big = format!("data:image/png;base64,{}", "A".repeat(60_000));
    assert_eq!(
        refused(element(deployment(), "bot", json!({ "icon": big }))),
        "“Assistant”: “icon” can be at most 60000 characters."
    );
}

/// The file `diagram` makes, read and written again, as JSON.
fn round_trip(diagram: Value) -> Value {
    let read = diagram_from_file(&file(diagram)).unwrap();
    let back = read_diagram_file(&diagram_to_zip(&read)).unwrap();
    assert_eq!(back, read);
    serde_json::from_str::<Value>(&diagram_file_json(&back)).unwrap()["diagram"].clone()
}

#[test]
fn everything_from_structurizr_comes_back_through_a_file_and_the_store() {
    let all = with(
        element(
            deployment(),
            "bot",
            json!({"icon": "data:image/png;base64,iVBORw0KGgo=", "modelId": "voyago.bot", "labels": ["AI"]}),
        ),
        json!({"compact": true, "structurizrView": {"key": "Live", "environment": "Live"}}),
    );
    let written = round_trip(all.clone());
    for key in [
        "compact",
        "structurizrView",
        "subtype",
        "elements",
        "connections",
    ] {
        assert_eq!(written[key], all[key], "{key}");
    }
    // The store keeps them too: the diagram's own fields, and its elements' and arrows'.
    let diagram = diagram_from_file(&file(all)).unwrap();
    let mut store = Store::open_in_memory().unwrap();
    let id = store.create(&diagram).unwrap().diagram.meta.id;
    let stored = store.get(&id).unwrap().unwrap().diagram;
    assert_eq!(stored.fields, diagram.fields);
    assert_eq!(stored.content, diagram.content);
    // And a version.
    store.save_version(&id, None).unwrap();
    let version = store
        .get_version(&id, 2)
        .unwrap()
        .or(store.get_version(&id, 1).unwrap());
    assert_eq!(version.unwrap().fields, diagram.fields);
}

#[test]
fn a_c4_diagram_edited_keeps_what_it_has_from_structurizr() {
    // Opening it in its engine and saving it, as the editor does, drops nothing.
    let diagram = diagram_from_file(&file(containers())).unwrap();
    let ops = hiero_registry::ops(diagram.meta.diagram_type);
    let outcome = ops.apply(&diagram, &[]).unwrap();
    assert_eq!(outcome.content, diagram.content);
}

/// Every shape an element can have of its own, with looks, an icon, compact mode's text, a
/// group, a deployment node, and asynchronous and ordered relationships.
fn gallery(subtype: &str, compact: bool) -> Value {
    let shapes = [
        "box",
        "square",
        "person",
        "browser",
        "folder",
        "terminal",
        "bucket",
        "cylinder",
        "pipe",
        "hexagon",
        "component",
        "ellipse",
        "circle",
        "diamond",
        "robot",
        "window",
        "shell",
        "mobile-portrait",
        "mobile-landscape",
    ];
    let mut elements: Vec<Value> = shapes
        .iter()
        .enumerate()
        .map(|(i, shape)| {
            let (col, row) = ((i % 5) as f64, (i / 5) as f64);
            json!({
                "id": shape, "kind": "container", "label": shape, "c4Shape": shape,
                "description": "Drawn in its own shape.",
                "x": 60.0 + col * 320.0, "y": 60.0 + row * 340.0
            })
        })
        .collect();
    elements[0]["fillColor"] = json!("#08427b");
    elements[0]["fontColor"] = json!("#ffffff");
    elements[1]["borderStyle"] = json!("dotted");
    elements[1]["opacity"] = json!(60);
    elements[2]["icon"] = json!(
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
    );
    elements[3]["icon"] = elements[2]["icon"].clone();
    elements.push(json!({
        "id": "g", "kind": "boundary", "boundaryType": "group", "label": "Partners",
        "x": 1640, "y": 40, "width": 400, "height": 300
    }));
    elements.push(json!({
        "id": "n", "kind": "boundary", "boundaryType": "deployment-node", "label": "Cluster",
        "technology": "Amazon EKS", "instanceCount": 3, "x": 1640, "y": 400, "width": 400,
        "height": 300
    }));
    let mut diagram = json!({
        "id": "gallery", "name": "Gallery", "type": "c4", "subtype": subtype,
        "canvasWidth": 2600, "canvasHeight": 1800,
        "elements": elements,
        "connections": [
            {"id": "a", "sourceId": "box", "targetId": "ellipse", "description": "Calls", "kind": "async"},
            {"id": "b", "sourceId": "diamond", "targetId": "circle", "description": "Reads", "order": "2"}
        ],
        "createdAt": "2026-11-30T10:00:00.000Z", "updatedAt": "2026-11-30T10:00:00.000Z"
    });
    if compact {
        diagram["compact"] = json!(true);
    }
    diagram
}

#[test]
fn c4_elements_are_drawn_in_their_own_shapes_and_looks() {
    let diagram = diagram_from_file(&file(gallery("dynamic", false))).unwrap();
    let svg = hiero_registry::ops(diagram.meta.diagram_type)
        .to_svg(&diagram, None)
        .unwrap();
    if let Ok(path) = std::env::var("ARCH_HIERO_SVG_OUT") {
        std::fs::write(path, &svg).unwrap();
    }
    // The icons, a see-through element, a dotted border, and the async relationship's dots.
    assert_eq!(svg.matches("<image").count(), 2);
    assert!(svg.contains(r#"opacity="0.6""#));
    assert!(
        svg.contains(r#"stroke-dasharray="1.5 3""#),
        "a dotted border"
    );
    assert!(
        svg.contains(r#"stroke-dasharray="2 5""#),
        "an async relationship"
    );
    // A dynamic diagram's step shows its order; a group shows no type, and a deployment node
    // its technology and count.
    assert!(svg.contains(">2: Reads<"));
    assert!(svg.contains("[Deployment Node: Amazon EKS] ×3"));
    assert!(!svg.contains("[]"));
    // Compact mode leaves descriptions out, and draws names larger.
    let compact = diagram_from_file(&file(gallery("dynamic", true))).unwrap();
    let small = hiero_registry::ops(compact.meta.diagram_type)
        .to_svg(&compact, None)
        .unwrap();
    assert!(svg.contains("Drawn in its own"));
    assert!(!small.contains("Drawn in its own"));
    assert!(small.contains(r#"font-size="22""#));
    // Not dynamic, the order isn't shown, and a relationship can't have one.
    let mut static_view = gallery("container", false);
    static_view["connections"][1]
        .as_object_mut()
        .unwrap()
        .remove("order");
    let plain = diagram_from_file(&file(static_view)).unwrap();
    let svg = hiero_registry::ops(plain.meta.diagram_type)
        .to_svg(&plain, None)
        .unwrap();
    assert!(svg.contains(">Reads<"));
    // The draw.io file has them too.
    let drawio = hiero_registry::ops(diagram.meta.diagram_type)
        .to_drawio(&diagram, None)
        .unwrap();
    for style in [
        "shape=rhombus;perimeter=rhombusPerimeter",
        "shape=ellipse;perimeter=ellipsePerimeter",
        "shape=image",
        "dashPattern=1 2",
        "opacity=60",
    ] {
        assert!(drawio.contains(style), "{style}");
    }
}
