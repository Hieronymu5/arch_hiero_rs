//! Arrows agents add, move, and change.

use super::*;

#[test]
fn agents_move_an_arrows_ends_along_borders_and_back() {
    let mut diagram = new_diagram(DiagramTypeId::C4, "Context", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "user", "kind": "person", "label": "User"},
        {"op": "add_element", "ref": "app", "kind": "system", "label": "App"},
        {"op": "add_connection", "ref": "uses", "source_id": "user", "target_id": "app",
         "props": {"targetAnchor": {"side": "top", "offset": 0.5}}}
    ]));
    let c4 = ops(DiagramTypeId::C4);
    let outcome = c4.apply(&diagram, &edits).unwrap();
    let arrow = &outcome.content.connections[0];
    assert_eq!(
        arrow.props.get("targetAnchor"),
        Some(&json!({"side": "top", "offset": 0.5}))
    );
    diagram.content = outcome.content.clone();
    let id = arrow.id.0.clone();
    let cleared = parse(json!([
        {"op": "update_connection", "id": id, "props": {"targetAnchor": null}}
    ]));
    let outcome = c4.apply(&diagram, &cleared).unwrap();
    assert!(
        outcome.content.connections[0]
            .props
            .get("targetAnchor")
            .is_none()
    );
    let wrong = parse(json!([
        {"op": "update_connection", "id": id,
         "props": {"sourceAnchor": {"side": "middle", "offset": 0.5}}}
    ]));
    let error = c4.apply(&diagram, &wrong).unwrap_err();
    assert!(
        error
            .message
            .contains("expected one of `top`, `right`, `bottom`, `left`"),
        "{}",
        error.message
    );
}

#[test]
fn agents_move_an_arrows_ends_onto_other_elements() {
    let mut diagram = new_diagram(DiagramTypeId::C4, "Shop", None);
    let c4 = ops(DiagramTypeId::C4);
    let outcome = c4
        .apply(
            &diagram,
            &parse(json!([
                {"op": "add_element", "ref": "web", "kind": "container", "label": "Web"},
                {"op": "add_element", "ref": "api", "kind": "container", "label": "API"},
                {"op": "add_element", "ref": "db", "kind": "container", "label": "Orders"},
                {"op": "add_connection", "ref": "r", "source_id": "web", "target_id": "api",
                 "props": {"description": "Calls"}},
                {"op": "reconnect_connection", "id": "r", "target_id": "db"}
            ])),
        )
        .unwrap();
    let ids: HashMap<&str, &str> = outcome
        .content
        .elements
        .iter()
        .map(|e| (e.label.as_str(), e.id.0.as_str()))
        .collect();
    let arrow = &outcome.content.connections[0];
    assert_eq!(arrow.target_id.0, ids["Orders"]);
    assert_eq!(arrow.props["description"], json!("Calls"));
    assert!(outcome.messages.last().unwrap().ends_with("reconnected."));
    diagram.content = outcome.content.clone();
    let refused = c4
        .apply(
            &diagram,
            &parse(json!([{"op": "reconnect_connection", "id": arrow.id.0,
                "source_id": ids["Orders"]}])),
        )
        .unwrap_err();
    assert!(
        refused.message.contains("can't be moved onto “Orders”"),
        "{refused}"
    );
    let refused = c4
        .apply(
            &diagram,
            &parse(json!([{"op": "reconnect_connection", "id": arrow.id.0}])),
        )
        .unwrap_err();
    assert!(
        refused.message.contains("give a source_id or target_id"),
        "{refused}"
    );
}

#[test]
fn agents_draw_an_archimate_relationship_onto_another() {
    let diagram = new_diagram(DiagramTypeId::Archimate, "Orders", None);
    let archimate = ops(DiagramTypeId::Archimate);
    let outcome = archimate
        .apply(
            &diagram,
            &parse(json!([
                {"op": "add_element", "ref": "a", "kind": "process", "label": "Take"},
                {"op": "add_element", "ref": "b", "kind": "process", "label": "Ship"},
                {"op": "add_element", "ref": "d", "kind": "business-object", "label": "Order"},
                {"op": "add_connection", "ref": "f", "source_id": "a", "target_id": "b",
                 "props": {"relationType": "flow"}},
                {"op": "add_connection", "source_id": "d", "target_id": "f",
                 "props": {"targetMultiplicity": "1"}}
            ])),
        )
        .unwrap();
    let [flow, on] = &outcome.content.connections[..] else {
        panic!("{:?}", outcome.content.connections)
    };
    assert_eq!(on.target_id.0, flow.id.0);
    assert_eq!(on.props["targetMultiplicity"], json!("1"));
    let refused = archimate
        .apply(
            &diagram,
            &parse(json!([{"op": "add_connection", "source_id": "x", "target_id": "y"}])),
        )
        .unwrap_err();
    assert!(
        refused.message.contains("no element or relationship"),
        "{refused}"
    );
}

#[test]
fn added_arrows_are_described_with_their_given_protocol() {
    let diagram = new_diagram(DiagramTypeId::Physical, "Infra", None);
    let zone = diagram.content.elements[2].id.0.clone();
    let edits = parse(json!([
        {"op": "add_element", "ref": "proxy", "kind": "server", "label": "Proxy", "parent_id": zone},
        {"op": "add_element", "ref": "api", "kind": "server", "label": "API", "parent_id": zone},
        {"op": "add_connection", "source_id": "proxy", "target_id": "api",
         "props": {"protocol": "HTTP", "port": "8080"}}
    ]));
    let outcome = ops(DiagramTypeId::Physical)
        .apply(&diagram, &edits)
        .unwrap();
    let arrow = &outcome.content.connections[0];
    assert!(
        outcome.messages[2].starts_with("Arrow from Proxy to API added, over HTTP:8080. ("),
        "{}",
        outcome.messages[2]
    );
    assert_eq!(arrow.props["port"], json!("8080"));
}

#[test]
fn conceptual_arrows_respect_connects_to() {
    let diagram = new_diagram(DiagramTypeId::Conceptual, "C", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "a", "kind": "actor", "label": "Customer"},
        {"op": "add_element", "ref": "p", "kind": "process", "label": "Billing"},
        {"op": "add_element", "ref": "i", "kind": "entity", "label": "Invoice"},
        {"op": "add_connection", "source_id": "a", "target_id": "p"},
        {"op": "add_connection", "source_id": "p", "target_id": "a"},
        {"op": "add_connection", "source_id": "i", "target_id": "a"}
    ]));
    let error = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &edits)
        .unwrap_err();
    assert_eq!(
        error.message,
        "an arrow can't go from “Invoice” to “Customer”"
    );
}

#[test]
fn applications_point_to_a_domain_but_not_their_own() {
    let diagram = new_diagram(DiagramTypeId::Conceptual, "C", None);
    let ok = parse(json!([
        {"op": "add_element", "ref": "sales", "kind": "domain", "label": "Sales"},
        {"op": "add_element", "ref": "finance", "kind": "domain", "label": "Finance",
         "x": 800, "y": 0},
        {"op": "add_element", "ref": "crm", "kind": "application", "label": "CRM",
         "parent_id": "sales"},
        {"op": "add_connection", "source_id": "crm", "target_id": "finance"}
    ]));
    let outcome = ops(DiagramTypeId::Conceptual).apply(&diagram, &ok).unwrap();
    assert_eq!(outcome.content.connections.len(), 1);
    let own = parse(json!([
        {"op": "add_element", "ref": "sales", "kind": "domain", "label": "Sales"},
        {"op": "add_element", "ref": "crm", "kind": "application", "label": "CRM",
         "parent_id": "sales"},
        {"op": "add_connection", "source_id": "crm", "target_id": "sales"}
    ]));
    let error = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &own)
        .unwrap_err();
    assert_eq!(error.message, "an arrow can't go from “CRM” to “Sales”");
}

#[test]
fn agents_set_and_clear_what_an_arrow_carries() {
    let diagram = new_diagram(DiagramTypeId::Conceptual, "C", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "crm", "kind": "application", "label": "CRM"},
        {"op": "add_element", "ref": "erp", "kind": "application", "label": "ERP"},
        {"op": "add_element", "ref": "bi", "kind": "application", "label": "BI"},
        {"op": "add_connection", "ref": "mail", "source_id": "crm", "target_id": "erp",
         "props": {"payload": "email"}},
        {"op": "add_connection", "ref": "plain", "source_id": "crm", "target_id": "bi",
         "props": {"payload": "file"}},
        {"op": "update_connection", "id": "plain", "props": {"payload": "none"}}
    ]));
    let outcome = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &edits)
        .unwrap();
    let payloads: Vec<_> = outcome
        .content
        .connections
        .iter()
        .map(|c| c.props.get("payload").and_then(Value::as_str))
        .collect();
    // None is the default, so it's left out.
    assert_eq!(payloads, [Some("email"), None]);
    let bad = parse(json!([
        {"op": "add_element", "ref": "crm", "kind": "application", "label": "CRM"},
        {"op": "add_element", "ref": "erp", "kind": "application", "label": "ERP"},
        {"op": "add_connection", "source_id": "crm", "target_id": "erp",
         "props": {"payload": "fax"}}
    ]));
    assert!(
        ops(DiagramTypeId::Conceptual)
            .apply(&diagram, &bad)
            .is_err()
    );
}

#[test]
fn agents_relate_entities_with_a_cardinality_only_they_have() {
    let diagram = new_diagram(DiagramTypeId::Conceptual, "C", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "customer", "kind": "entity", "label": "Customer"},
        {"op": "add_element", "ref": "order", "kind": "entity", "label": "Order"},
        {"op": "add_connection", "source_id": "customer", "target_id": "order",
         "props": {"entityRelation": "one-to-many"}}
    ]));
    let outcome = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &edits)
        .unwrap();
    assert_eq!(
        outcome.content.connections[0].props.get("entityRelation"),
        Some(&json!("one-to-many"))
    );
    let bad = parse(json!([
        {"op": "add_element", "ref": "crm", "kind": "application", "label": "CRM"},
        {"op": "add_element", "ref": "erp", "kind": "application", "label": "ERP"},
        {"op": "add_connection", "source_id": "crm", "target_id": "erp",
         "props": {"entityRelation": "many-to-many"}}
    ]));
    let error = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &bad)
        .unwrap_err();
    assert!(
        error
            .message
            .contains("Only a relationship between two entities can have an entityRelation."),
        "{}",
        error.message
    );
}

#[test]
fn a_persons_arrows_start_manual() {
    let diagram = new_diagram(DiagramTypeId::Conceptual, "C", None);
    let edits = parse(json!([
        {"op": "add_element", "ref": "clerk", "kind": "actor", "label": "Clerk"},
        {"op": "add_element", "ref": "bot", "kind": "actor", "label": "Bot",
         "props": {"agent": true}},
        {"op": "add_element", "ref": "crm", "kind": "application", "label": "CRM"},
        {"op": "add_connection", "source_id": "clerk", "target_id": "crm"},
        {"op": "add_connection", "source_id": "bot", "target_id": "crm"},
        {"op": "add_connection", "source_id": "crm", "target_id": "clerk"},
        {"op": "add_connection", "source_id": "clerk", "target_id": "bot",
         "props": {"mode": "automated"}}
    ]));
    let outcome = ops(DiagramTypeId::Conceptual)
        .apply(&diagram, &edits)
        .unwrap();
    let modes: Vec<_> = outcome
        .content
        .connections
        .iter()
        .map(|c| c.props.get("mode").and_then(Value::as_str))
        .collect();
    assert_eq!(modes, [Some("manual"), None, None, None]);
    assert!(outcome.messages[3].contains("added, as manual."));
    assert!(!outcome.messages[6].contains("as manual"));
}
