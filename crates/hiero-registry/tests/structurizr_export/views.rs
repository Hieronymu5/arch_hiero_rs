//! The view a diagram becomes: its key and scope, deployment nodes, and dynamic steps.

use super::*;

#[test]
fn makes_deployment_nodes_of_their_boundaries_with_instances_of_whats_in_them() {
    let shop = shop_files();
    let containers = shop.sub_diagrams[0].diagram.clone();
    let deployment = diagram(
        "dep",
        "Deployment View: Shop - Live",
        json!({
            "subtype": "deployment",
            "elements": [
                element("n", "boundary", "Cloud", json!({"boundaryType": "deployment-node", "technology": "AWS", "instanceCount": "2-4", "width": 800, "height": 400})),
                element("w", "container", "Web", json!({"parentId": "n", "x": 20, "y": 40})),
                element("d", "container", "Orders", json!({"parentId": "n", "x": 320, "y": 40})),
                element("g", "boundary", "Team", json!({"boundaryType": "group", "y": 600, "width": 400, "height": 300})),
                element("x", "person", "Auditor", json!({"parentId": "g", "x": 20, "y": 640})),
            ],
            "connections": [arrow("w", "d", "Saves orders in")],
        }),
    );
    let result = diagrams_to_workspace(&files(containers, vec![("cnt", deployment)]), false);
    let w = as_written(&result.workspace);
    let node = &w["model"]["deploymentNodes"][0];
    assert_eq!(
        (
            &node["name"],
            &node["environment"],
            &node["technology"],
            &node["instances"]
        ),
        (
            &json!("Cloud"),
            &json!("Live"),
            &json!("AWS"),
            &json!("2..4")
        )
    );
    let instances = node["containerInstances"].as_array().unwrap();
    // The arrow between instances is a copy of the one between the containers.
    let saves = &instances[0]["relationships"][0];
    assert_eq!(saves["destinationId"], instances[1]["id"]);
    assert_eq!(
        saves["linkedRelationshipId"],
        w["model"]["softwareSystems"][0]["containers"][0]["relationships"][0]["id"]
    );
    let auditor = w["model"]["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Auditor")
        .unwrap();
    assert_eq!(auditor["group"], "Team");
    assert_eq!(
        result.report,
        [
            // Exported on its own, nothing says which system the containers are in.
            "Containers drawn outside a system were put in a system named after their diagram: Shop containers.",
            "Elements a Structurizr view of their diagram’s kind can’t show were left out of it: Auditor (Deployment View: Shop - Live).",
        ]
    );
    // Structurizr reads it back with the instances' relationship.
    let back = serde_json::to_value(
        parse_dsl(&write_dsl(&result.workspace).dsl, None, &BTreeMap::new())
            .unwrap()
            .workspace,
    )
    .unwrap();
    assert_eq!(
        back["views"]["deploymentViews"][0]["relationships"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn exports_a_diagrams_own_view_key_scope_environment_and_automatic_layout() {
    let own = diagram(
        "o",
        "Shop and payments",
        json!({
            "elements": [element("a", "system", "Shop", json!({})), element("b", "system", "Payments", json!({"x": 400}))],
            "connections": [arrow("a", "b", "Pays with")],
            "structurizrView": {"key": "payments-context", "scopeId": "b", "automaticLayout": {"rankDirection": "LeftRight", "rankSeparation": 120}},
        }),
    );
    let nodes = diagram(
        "d",
        "Hosting",
        json!({
            "subtype": "deployment",
            "elements": [
                element("n", "boundary", "Server", json!({"boundaryType": "deployment-node", "width": 400, "height": 300})),
                element("w", "system", "Shop", json!({"parentId": "n", "x": 20, "y": 40})),
            ],
            "structurizrView": {"environment": "Production"},
        }),
    );
    let w = as_written(&diagrams_to_workspace(&files(own, vec![("o", nodes)]), false).workspace);
    let context = &w["views"]["systemContextViews"][0];
    let payments = w["model"]["softwareSystems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Payments")
        .unwrap();
    assert_eq!(context["key"], "payments-context");
    assert_eq!(context["softwareSystemId"], payments["id"]);
    assert_eq!(context["automaticLayout"]["rankDirection"], "LeftRight");
    assert_eq!(
        context["automaticLayout"]["rankSeparation"].as_f64(),
        Some(120.0)
    );
    assert_eq!(
        context["automaticLayout"]["nodeSeparation"].as_f64(),
        Some(300.0)
    );
    assert_eq!(
        w["views"]["deploymentViews"][0]["environment"],
        "Production"
    );
    assert_eq!(
        w["model"]["deploymentNodes"][0]["environment"],
        "Production"
    );
}

#[test]
fn exports_a_dynamic_diagram_as_a_dynamic_view_and_back() {
    let flow = diagram(
        "f",
        "Checkout",
        json!({
            "subtype": "dynamic",
            "elements": [
                element("b", "boundary", "Shop", json!({"width": 900, "height": 400})),
                element("w", "container", "Web", json!({"parentId": "b", "x": 20, "y": 40})),
                element("d", "container", "Orders", json!({"parentId": "b", "containerType": "database", "x": 320, "y": 40})),
                element("u", "person", "Customer", json!({"y": 600})),
            ],
            "connections": [
                {"id": "s3", "sourceId": "w", "targetId": "d", "description": "Saves the order", "order": "2"},
                {"id": "s1", "sourceId": "u", "targetId": "w", "description": "Checks out", "order": "1"},
                {"id": "s4", "sourceId": "w", "targetId": "u", "description": "Shows the receipt", "order": "3", "kind": "return"},
                {"id": "s5", "sourceId": "u", "targetId": "w", "description": "Leaves", "order": "10"},
            ],
        }),
    );
    let workspace = diagrams_to_workspace(&files(flow, vec![]), false).workspace;
    let w = as_written(&workspace);
    let view = &w["views"]["dynamicViews"][0];
    let shop = w["model"]["softwareSystems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Shop")
        .unwrap();
    assert_eq!(view["elementId"], shop["id"]);
    let steps: Vec<(Value, bool)> = view["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["order"].clone(), r["response"] == true))
        .collect();
    assert_eq!(
        steps,
        [
            (json!("1"), false),
            (json!("2"), false),
            (json!("3"), true),
            (json!("10"), false)
        ]
    );
    // The answer is on the relationship it answers.
    assert_eq!(
        view["relationships"][2]["id"],
        view["relationships"][0]["id"]
    );
    let back = workspace_to_diagrams(
        &workspace,
        ImportOptions {
            layout_from_json: false,
            dynamic_as_c4: true,
            ..ImportOptions::new(NOW.into())
        },
    )
    .unwrap()
    .files
    .diagram;
    assert_eq!(back.subtype.as_deref(), Some("dynamic"));
    let back_steps: Vec<String> = back
        .content
        .connections
        .iter()
        .map(|c| {
            let c = c.to_json();
            format!(
                "{} {} {}",
                c["order"].as_str().unwrap(),
                c["description"].as_str().unwrap(),
                c["kind"].as_str().unwrap_or_default()
            )
        })
        .collect();
    assert_eq!(
        back_steps,
        [
            "1 Checks out ",
            "2 Saves the order ",
            "3 Shows the receipt return",
            "10 Leaves "
        ]
    );
}

#[test]
fn doesnt_repeat_an_instances_inherited_perspectives_but_keeps_its_own() {
    let containers = diagram(
        "cnt",
        "Shop containers",
        json!({"elements": [element("web", "container", "Web", json!({"perspectives": [
            {"name": "Security", "description": "HTTPS", "value": "High"},
            {"name": "Availability", "description": "Multi-AZ", "value": "99.9%"},
        ]}))]}),
    );
    let deployment = diagram(
        "dep",
        "Deployment View: Shop - Live",
        json!({
            "subtype": "deployment",
            "elements": [
                element("n", "boundary", "Cloud", json!({
                    "boundaryType": "deployment-node", "width": 600, "height": 400,
                    "perspectives": [{"name": "Security", "description": "VPC", "value": "Isolated"}],
                })),
                element("w", "container", "Web", json!({"parentId": "n", "x": 20, "y": 40, "perspectives": [
                    {"name": "Security", "description": "Prod WAF", "value": "Critical"},
                    {"name": "Availability", "description": "Multi-AZ", "value": "99.9%"},
                ]})),
            ],
        }),
    );
    let result = diagrams_to_workspace(&files(containers, vec![("cnt", deployment)]), false);
    let w = as_written(&result.workspace);
    let node = &w["model"]["deploymentNodes"][0];
    assert_eq!(
        node["perspectives"],
        json!([{"name": "Security", "description": "VPC", "value": "Isolated"}])
    );
    assert_eq!(
        node["containerInstances"][0]["perspectives"],
        json!([{"name": "Security", "description": "Prod WAF", "value": "Critical"}])
    );
}
