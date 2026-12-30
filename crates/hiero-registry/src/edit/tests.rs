use super::*;
use crate::{new_diagram, ops};
use hiero_core::geometry::Rect;
use hiero_core::model::DiagramTypeId;
use serde_json::json;
use std::collections::BTreeMap;

mod arrows;

fn parse(value: Value) -> Vec<EditOp> {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_sequence_diagrams_messages_are_put_in_tags_and_its_participants_are_not() {
    let mut diagram = new_diagram(DiagramTypeId::Sequence, "Sign in", None);
    diagram.tags = vec![hiero_core::tags::DiagramTag {
        id: "one".into(),
        name: "Step 1".into(),
    }];
    let edits = parse(json!([
        {"op": "add_element", "ref": "user", "kind": "actor", "label": "User"},
        {"op": "add_element", "ref": "app", "kind": "application", "label": "App"},
        {"op": "add_connection", "ref": "m", "source_id": "user", "target_id": "app",
         "tags": ["step 1"]}
    ]));
    let sequence = ops(DiagramTypeId::Sequence);
    let outcome = sequence.apply(&diagram, &edits).unwrap();
    let message = &outcome.content.connections[0];
    assert_eq!(hiero_core::tags::connection_tags(message), ["one"]);
    // An empty list takes it out of them all.
    diagram.content = outcome.content.clone();
    let id = message.id.0.clone();
    let untag = parse(json!([{"op": "update_connection", "id": id, "tags": []}]));
    let outcome = sequence.apply(&diagram, &untag).unwrap();
    assert!(hiero_core::tags::connection_tags(&outcome.content.connections[0]).is_empty());
    let user = diagram.content.elements[0].id.0.clone();
    let refused = sequence
        .apply(
            &diagram,
            &parse(json!([{"op": "update_element", "id": user, "tags": ["one"]}])),
        )
        .unwrap_err();
    assert!(
        refused.message.contains("participants aren't in tags"),
        "{refused}"
    );
    // Elsewhere, elements are in tags, and arrows aren't.
    let mut conceptual = new_diagram(DiagramTypeId::Conceptual, "C", None);
    conceptual.tags.clone_from(&diagram.tags);
    let refused = ops(DiagramTypeId::Conceptual)
        .apply(
            &conceptual,
            &parse(json!([
                {"op": "add_element", "ref": "a", "kind": "actor"},
                {"op": "add_element", "ref": "b", "kind": "application"},
                {"op": "add_connection", "source_id": "a", "target_id": "b", "tags": ["one"]}
            ])),
        )
        .unwrap_err();
    assert_eq!(refused.index, 2);
}

#[test]
fn agents_give_c4_elements_looks_and_details_by_the_files_rules() {
    let mut diagram = new_diagram(DiagramTypeId::C4, "Shop", None);
    let c4 = ops(DiagramTypeId::C4);
    let outcome = c4
        .apply(
            &diagram,
            &parse(json!([
                {"op": "add_element", "ref": "bot", "kind": "container", "label": "Bot",
                 "props": {"c4Shape": "robot", "fillColor": "#08427b", "opacity": 60,
                           "labels": ["AI"], "url": "https://shop.example"}},
                {"op": "add_element", "ref": "db", "kind": "container", "label": "Orders"},
                {"op": "add_connection", "source_id": "bot", "target_id": "db",
                 "props": {"kind": "async"}}
            ])),
        )
        .unwrap();
    let bot = &outcome.content.elements[0];
    assert_eq!(bot.props["c4Shape"], json!("robot"));
    assert_eq!(outcome.content.connections[0].props["kind"], json!("async"));
    diagram.content = outcome.content.clone();
    let bot = bot.id.0.clone();
    for (props, message) in [
        (
            json!({"fillColor": "#08427B"}),
            "must be a color such as #1168bd, in lower case",
        ),
        (
            json!({"url": "javascript:alert(1)"}),
            "A URL must start with http:// or https://.",
        ),
        (json!({"labels": ["Java, Spring"]}), "can’t have a comma"),
    ] {
        let refused = c4
            .apply(
                &diagram,
                &parse(json!([{"op": "update_element", "id": bot, "props": props}])),
            )
            .unwrap_err();
        assert!(refused.message.contains(message), "{refused}");
    }
    // Only a dynamic diagram's relationships have an order, and repeat.
    let arrow = diagram.content.connections[0].id.0.clone();
    let refused = c4
        .apply(
            &diagram,
            &parse(json!([{"op": "update_connection", "id": arrow, "props": {"order": "1"}}])),
        )
        .unwrap_err();
    assert!(
        refused.message.contains("Only a dynamic diagram"),
        "{refused}"
    );
    diagram.set_subtype("dynamic");
    let ids: Vec<String> = diagram
        .content
        .elements
        .iter()
        .map(|e| e.id.0.clone())
        .collect();
    let outcome = c4
        .apply(
            &diagram,
            &parse(json!([
                {"op": "add_connection", "source_id": ids[0], "target_id": ids[1]},
                {"op": "add_connection", "source_id": ids[0], "target_id": ids[1]}
            ])),
        )
        .unwrap();
    let orders: Vec<Option<&Value>> = outcome
        .content
        .connections
        .iter()
        .map(|c| c.props.get("order"))
        .collect();
    assert_eq!(orders, [None, Some(&json!("1")), Some(&json!("2"))]);
}

#[test]
fn agents_make_physical_overlays_which_hold_nothing() {
    let diagram = new_diagram(DiagramTypeId::Physical, "Cloud", None);
    let refused = ops(DiagramTypeId::Physical)
        .apply(
            &diagram,
            &parse(json!([
                {"op": "add_element", "ref": "vpc", "kind": "zone", "label": "VPC",
                 "x": 1000, "y": 40, "props": {"overlay": true}},
                {"op": "add_element", "kind": "server", "label": "Web", "parent_id": "vpc"}
            ])),
        )
        .unwrap_err();
    assert_eq!(refused.index, 1);
    assert!(
        refused.message.contains("it's an overlay"),
        "{}",
        refused.message
    );
}

#[test]
fn agents_build_a_physical_diagram_with_the_rules() {
    let diagram = new_diagram(DiagramTypeId::Physical, "Infra", None);
    let zone = diagram.content.elements[2].id.0.clone();
    let edits = parse(json!([
        {"op": "add_element", "ref": "web", "kind": "server", "label": "Web", "parent_id": zone,
         "props": {"serverType": "container", "instanceCount": 3}},
        {"op": "add_element", "ref": "db", "kind": "database", "label": "Orders", "parent_id": zone,
         "props": {"databaseType": "postgresql", "instanceCount": "2 - 4"}},
        {"op": "add_connection", "source_id": "web", "target_id": "db"}
    ]));
    let outcome = ops(DiagramTypeId::Physical)
        .apply(&diagram, &edits)
        .unwrap();
    assert_eq!(outcome.content.elements.len(), 7);
    let arrow = &outcome.content.connections[0];
    assert_eq!(arrow.props["protocol"], json!("TCP"));
    assert_eq!(arrow.props["port"], json!("5432"));
    let web = outcome
        .content
        .elements
        .iter()
        .find(|e| e.label == "Web")
        .unwrap();
    assert_eq!(
        web.parent_id.as_ref().map(|p| p.0.as_str()),
        Some(zone.as_str())
    );
    assert_eq!(web.props["instanceCount"], json!(3));
    // A range is stored in its one spelling.
    let orders = outcome
        .content
        .elements
        .iter()
        .find(|e| e.label == "Orders");
    assert_eq!(orders.unwrap().props["instanceCount"], json!("2-4"));

    // Changing the database's type moves the arrow on its port, and says so.
    let orders = orders.unwrap().id.0.clone();
    let mut diagram = diagram.clone();
    diagram.content = outcome.content.clone();
    let edits = parse(json!([
        {"op": "update_element", "id": orders, "props": {"databaseType": "mysql"}}
    ]));
    let outcome = ops(DiagramTypeId::Physical)
        .apply(&diagram, &edits)
        .unwrap();
    let arrow = &outcome.content.connections[0];
    assert_eq!(arrow.props["port"], json!("3306"));
    assert_eq!(
        outcome.messages,
        [format!(
            "Updated “Orders”, and with it Arrow from Web to Orders ({}).",
            arrow.id
        )]
    );
}

#[test]
fn agents_put_a_database_in_a_component_but_not_a_plain_component() {
    let diagram = new_diagram(DiagramTypeId::Conceptual, "Shop", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "billing", "kind": "component", "label": "Billing"},
        {"op": "add_element", "ref": "db", "kind": "component", "label": "Ledger",
         "parent_id": "billing", "props": {"componentType": "database"}}
    ]));
    let outcome = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &edits)
        .unwrap();
    let named = |name: &str| {
        outcome
            .content
            .elements
            .iter()
            .find(|e| e.label == name)
            .unwrap()
            .clone()
    };
    assert_eq!(named("Ledger").parent_id, Some(named("Billing").id));
    let mut diagram = diagram.clone();
    diagram.content = outcome.content.clone();
    let edits = parse(json!([
        {"op": "add_element", "kind": "component", "label": "Inner",
         "parent_id": named("Billing").id.0}
    ]));
    let error = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &edits)
        .unwrap_err();
    assert_eq!(
        error.message,
        "“Inner” can't go inside “Billing”: A component can hold another component only as \
         a database or storage."
    );
}

#[test]
fn invalid_edits_reject_the_whole_batch_with_a_reason() {
    let diagram = new_diagram(DiagramTypeId::Physical, "Infra", None);
    let zone = diagram.content.elements[2].id.0.clone();
    let edits = parse(json!([
        {"op": "add_element", "kind": "server", "parent_id": zone},
        {"op": "add_element", "kind": "firewall", "parent_id": zone}
    ]));
    let error = ops(DiagramTypeId::Physical)
        .apply(&diagram, &edits)
        .unwrap_err();
    assert_eq!(error.index, 1);
    assert_eq!(error.message, "a firewall can't go inside “Perimeter”");
    let bad_kind = parse(json!([{"op": "add_element", "kind": "spaceship"}]));
    let error = ops(DiagramTypeId::Physical)
        .apply(&diagram, &bad_kind)
        .unwrap_err();
    assert!(
        error
            .message
            .starts_with("“spaceship” isn't a kind of element here")
    );
}

#[test]
fn elements_open_diagrams_and_stop() {
    let diagram = new_diagram(DiagramTypeId::Conceptual, "C", None);
    let opens = |outcome: &EditOutcome| {
        outcome.content.elements[0]
            .props
            .get("subDiagramId")
            .cloned()
    };
    let edits = parse(json!([
        {"op": "add_element", "ref": "a", "kind": "actor", "label": "Customer"},
        {"op": "update_element", "id": "a", "sub_diagram_id": "detail"}
    ]));
    let t = ops(DiagramTypeId::Conceptual);
    let linked = t.apply(&diagram, &edits).unwrap();
    assert_eq!(opens(&linked), Some(json!("detail")));
    let mut next = diagram.clone();
    next.content = linked.content;
    let id = next.content.elements[0].id.0.clone();
    let cleared = t
        .apply(
            &next,
            &parse(json!([{"op": "update_element", "id": id, "sub_diagram_id": ""}])),
        )
        .unwrap();
    assert_eq!(opens(&cleared), None);
    let own = parse(json!([
        {"op": "update_element", "id": id, "sub_diagram_id": next.meta.id.0}
    ]));
    assert_eq!(
        t.apply(&next, &own).unwrap_err().message,
        "an element can't open the diagram it's in"
    );
}

#[test]
fn elements_go_wherever_they_are_moved() {
    let diagram = new_diagram(DiagramTypeId::Conceptual, "C", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "a", "kind": "actor", "label": "Customer"},
        {"op": "move_element", "id": "a", "x": 4000, "y": -300}
    ]));
    let t = ops(DiagramTypeId::Conceptual);
    let e = &t.apply(&diagram, &edits).unwrap().content.elements[0];
    assert_eq!((e.x, e.y), (4000.0, -300.0));
}

#[test]
fn agents_give_entities_attributes_and_take_them_away() {
    let diagram = new_diagram(DiagramTypeId::Conceptual, "C", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "order", "kind": "entity", "label": "Order",
         "props": {"attributes": [{"name": "id", "type": "uuid", "required": true},
                                  {"name": "note"}]}}
    ]));
    let outcome = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &edits)
        .unwrap();
    let order = &outcome.content.elements[0];
    assert_eq!(
        order.props.get("attributes"),
        Some(&json!([{"name": "id", "type": "uuid", "required": true}, {"name": "note"}]))
    );
    let mut after = diagram.clone();
    after.content = outcome.content.clone();
    let cleared = parse(json!([
        {"op": "update_element", "id": order.id.0, "props": {"attributes": []}}
    ]));
    let outcome = ops(DiagramTypeId::Conceptual)
        .apply(&after, &cleared)
        .unwrap();
    assert_eq!(outcome.content.elements[0].props.get("attributes"), None);
    let nameless = parse(json!([
        {"op": "add_element", "kind": "entity", "label": "Line",
         "props": {"attributes": [{"name": " ", "type": "uuid"}]}}
    ]));
    let error = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &nameless)
        .unwrap_err();
    assert!(
        error.message.contains("Enter a name for every attribute."),
        "{}",
        error.message
    );
    let application = parse(json!([
        {"op": "add_element", "kind": "application", "label": "CRM",
         "props": {"attributes": [{"name": "id"}]}}
    ]));
    let error = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &application)
        .unwrap_err();
    assert!(
        error.message.contains("Only an entity has attributes."),
        "{}",
        error.message
    );
}

#[test]
fn agents_give_elements_perspectives_and_take_them_away() {
    let mut diagram = new_diagram(DiagramTypeId::Conceptual, "App View", None);
    let conceptual = ops(DiagramTypeId::Conceptual);
    let layer =
        json!([{"name": "Layer", "value": "UI", "color": "blue", "description": "Web app"}]);
    let added = conceptual
        .apply(
            &diagram,
            &parse(json!([
                {"op": "add_element", "kind": "application", "label": "Shop",
                 "props": {"perspectives": layer}}
            ])),
        )
        .unwrap();
    let shop = &added.content.elements[0];
    assert_eq!(shop.props.get("perspectives"), Some(&layer));
    diagram.content = added.content.clone();
    let update = |perspectives: Value| {
        conceptual.apply(
            &diagram,
            &parse(json!([
                {"op": "update_element", "id": shop.id.0, "props": {"perspectives": perspectives}}
            ])),
        )
    };
    let cleared = update(json!([])).unwrap();
    assert_eq!(cleared.content.elements[0].props.get("perspectives"), None);
    for wrong in [
        json!([{"name": " "}]),
        json!([{"name": "Layer", "color": "pink"}]),
    ] {
        assert!(update(wrong.clone()).is_err(), "{wrong}");
    }
}

#[test]
fn deployed_components_land_in_layers() {
    let diagram = new_diagram(DiagramTypeId::DeployedComponent, "D", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "web", "kind": "layer", "label": "Web"},
        {"op": "add_element", "kind": "component", "label": "Portal", "parent_id": "web",
         "description": "Serves pages\nCaches", "props": {"protocols": ["HTTPS"], "techStack": ["aws"]}},
        {"op": "add_connection", "source_id": "web", "target_id": "web"}
    ]));
    let error = ops(DiagramTypeId::DeployedComponent)
        .apply(&diagram, &edits)
        .unwrap_err();
    assert_eq!(error.message, "Deployed Component diagrams have no arrows");
    let outcome = ops(DiagramTypeId::DeployedComponent)
        .apply(&diagram, &edits[..2])
        .unwrap();
    let portal = outcome
        .content
        .elements
        .iter()
        .find(|e| e.label == "Portal")
        .unwrap();
    assert_eq!(
        portal.parent_id.as_ref().map(|p| p.0.clone()),
        Some(outcome.created["web"].clone())
    );
}

#[test]
fn unknown_technologies_are_refused() {
    let diagram = new_diagram(DiagramTypeId::DeployedComponent, "D", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "web", "kind": "layer", "label": "Web"},
        {"op": "add_element", "kind": "component", "label": "Portal", "parent_id": "web",
         "props": {"techStack": ["springboot", "spring-boot"]}}
    ]));
    let error = ops(DiagramTypeId::DeployedComponent)
        .apply(&diagram, &edits)
        .unwrap_err();
    assert_eq!(error.index, 1);
    assert_eq!(error.message, "“spring-boot” isn't a known technology.");
    let tech = &ops(DiagramTypeId::DeployedComponent).prop_values()["techStack"];
    assert!(
        tech.iter()
            .any(|t| t.id == "springboot" && t.group == "Frameworks")
    );
    assert!(ops(DiagramTypeId::Conceptual).prop_values().is_empty());
}

#[test]
fn agents_lay_a_c4_diagram_out_again() {
    let diagram = new_diagram(DiagramTypeId::C4, "C", None);
    // Everything piled up in one corner, a boundary holding two containers.
    let edits = parse(json!([
        {"op": "add_element", "ref": "user", "kind": "person", "label": "User", "x": 40, "y": 40},
        {"op": "add_element", "ref": "shop", "kind": "boundary", "label": "Shop", "x": 600, "y": 40},
        {"op": "add_element", "ref": "web", "kind": "container", "label": "Web", "parent_id": "shop"},
        {"op": "add_element", "ref": "db", "kind": "container", "label": "Db", "parent_id": "shop"},
        {"op": "add_element", "ref": "mail", "kind": "system", "label": "Mail", "x": 40, "y": 40},
        {"op": "add_connection", "source_id": "user", "target_id": "web"},
        {"op": "add_connection", "source_id": "web", "target_id": "db"},
        {"op": "add_connection", "source_id": "web", "target_id": "mail"},
        {"op": "lay_out"}
    ]));
    let outcome = ops(DiagramTypeId::C4).apply(&diagram, &edits).unwrap();
    assert_eq!(outcome.messages.last().unwrap(), "Diagram laid out again.");
    let mut laid = diagram.clone();
    laid.content = outcome.content;
    let rects: BTreeMap<String, Rect> = ops(DiagramTypeId::C4)
        .layout(&laid)
        .unwrap()
        .into_iter()
        .map(|(id, rect)| {
            let label = laid
                .content
                .elements
                .iter()
                .find(|e| e.id == id)
                .unwrap()
                .label
                .clone();
            (label, rect)
        })
        .collect();
    // The person comes before what it uses, above or to its left, whichever was tidier,
    // and the boundary holds its containers.
    let (user, shop) = (rects["User"], rects["Shop"]);
    assert!(user.bottom() <= shop.y || user.right() <= shop.x);
    for inside in ["Web", "Db"] {
        let (r, b) = (rects[inside], rects["Shop"]);
        assert!(r.x >= b.x && r.right() <= b.right() && r.bottom() <= b.bottom());
    }
    // Nothing that isn't in a boundary overlaps.
    let loose = ["User", "Shop", "Mail"];
    for (i, a) in loose.iter().enumerate() {
        for b in &loose[i + 1..] {
            assert!(!rects[*a].overlaps(&rects[*b]), "{a} overlaps {b}");
        }
    }
    // Again, it's already laid out; and other types can't be.
    let again = ops(DiagramTypeId::C4)
        .apply(&laid, &parse(json!([{"op": "lay_out"}])))
        .unwrap();
    assert_eq!(again.messages, ["The diagram is already laid out."]);
    let conceptual = new_diagram(DiagramTypeId::Conceptual, "D", None);
    let error = ops(DiagramTypeId::Conceptual)
        .apply(&conceptual, &parse(json!([{"op": "lay_out"}])))
        .unwrap_err();
    assert!(error.message.contains("can't be laid out again"));
}
