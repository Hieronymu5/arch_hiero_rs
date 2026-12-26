//! What each element and relationship keeps, and how it's drawn.

use super::*;

#[test]
fn draws_a_boundary_round_the_system_in_scope_holding_its_containers() {
    let travel = travel();
    let containers = named(&travel, CONTAINERS);
    let boundary = element(containers, "Voyago Booking Platform");
    assert_has(&boundary, &json!({"kind": "boundary", "modelId": "voyago"}));
    assert_eq!(
        element(containers, "Web Application")["parentId"],
        boundary["id"]
    );
    assert_eq!(
        element(containers, "Global Distribution System")["parentId"],
        element(containers, "Partners")["id"]
    );
    assert_has(
        &element(named(&travel, BOOKING), "Booking Service"),
        &json!({"kind": "boundary", "boundaryType": "container"}),
    );
}

#[test]
fn keeps_what_each_element_is_its_text_and_its_model_details() {
    let travel = travel();
    let containers = named(&travel, CONTAINERS);
    assert_has(
        &element(containers, "Payment Service"),
        &json!({
            "kind": "container",
            "containerType": "service",
            "technology": "Java 21, Spring Boot 3",
            "modelId": "voyago.payments",
            "labels": ["Microservice", "JVM"],
            "url": "https://voyago.example/services/payments",
            "perspectives": [{
                "name": "Security",
                "description": "In PCI DSS scope; holds tokens, never card numbers.",
                "value": "High"
            }]
        }),
    );
    let traveller = element(containers, "Traveller");
    assert_has(
        &traveller,
        &json!({"kind": "person", "typeName": "Person", "modelId": "traveller", "properties": {"segment": "Consumer"}}),
    );
    assert_eq!(
        traveller["perspectives"],
        json!([
            {
                "name": "Accessibility",
                "description": "Must be able to book with a screen reader.",
                "value": "WCAG 2.2 AA",
                "url": "https://voyago.example/accessibility"
            },
            {"name": "Privacy", "description": "Holds passport and payment details.", "value": "High"}
        ])
    );
}

#[test]
fn gives_elements_the_shapes_and_colors_their_styles_nearest_give_them() {
    let travel = travel();
    let containers = named(&travel, CONTAINERS);
    let field = |label: &str, key: &str| element(containers, label).get(key).cloned();
    assert_eq!(
        field("Booking Database", "containerType"),
        Some(json!("database"))
    );
    assert_eq!(field("Event Bus", "containerType"), Some(json!("queue")));
    assert_eq!(
        field("Travel Documents Store", "containerType"),
        Some(json!("store"))
    );
    assert_eq!(
        field("Web Application", "containerType"),
        Some(json!("web-application"))
    );
    assert_eq!(
        field("Global Distribution System", "color"),
        Some(json!("red"))
    );
    assert_eq!(
        field("Corporate Travel Policy", "color"),
        Some(json!("orange"))
    );
    assert_eq!(field("Voyago Rewards", "color"), None);
}

#[test]
fn draws_custom_elements_as_elements_their_metadata_as_their_type() {
    let travel = travel();
    let compliance = named(&travel, "Policy, contracts and regulation");
    assert_has(
        &element(compliance, "Package Travel Directive"),
        &json!({"kind": "element", "typeName": "Regulation", "c4Shape": "circle", "width": 180, "height": 180}),
    );
}

#[test]
fn draws_groups_as_boundaries_round_whats_in_them_nested_by_the_separator() {
    let travel = travel();
    let containers = named(&travel, CONTAINERS);
    let platform = element(containers, "Voyago Booking Platform");
    let booking_domain = element(containers, "Booking domain");
    assert_has(
        &booking_domain,
        &json!({"kind": "boundary", "boundaryType": "group", "parentId": platform["id"]}),
    );
    assert_eq!(
        element(containers, "Booking Service")["parentId"],
        booking_domain["id"]
    );
    let landscape = &travel.files.diagram;
    let voyago = element(landscape, "Voyago");
    let digital = element(landscape, "Digital");
    assert_eq!(digital["parentId"], voyago["id"]);
    assert_eq!(
        element(landscape, "Voyago Booking Platform")["parentId"],
        digital["id"]
    );
}

#[test]
fn gives_elements_their_styles_colors_borders_opacity_and_shapes() {
    let travel = travel();
    let containers = named(&travel, CONTAINERS);
    assert_has(
        &element(containers, "Traveller"),
        &json!({"fillColor": "#08427b", "fontColor": "#ffffff", "strokeColor": "#444444"}),
    );
    assert_eq!(element(containers, "Trip Assistant")["c4Shape"], "robot");
    assert_has(
        &element(containers, "Mobile App"),
        &json!({"c4Shape": "mobile-portrait", "width": 160, "height": 260}),
    );
    assert_eq!(
        element(containers, "Airport Kiosk App")["c4Shape"],
        "mobile-landscape"
    );
    assert_has(
        &element(&travel.files.diagram, "Carbon Offset Service"),
        &json!({"borderStyle": "dashed", "opacity": 60}),
    );
}

#[test]
fn draws_a_deployment_views_nodes_as_boundaries_round_whats_deployed_on_them() {
    let travel = travel();
    let live = named(&travel, LIVE);
    assert_eq!(live.subtype.as_deref(), Some("deployment"));
    let aws = element(live, "Amazon Web Services");
    assert_has(
        &aws,
        &json!({"kind": "boundary", "boundaryType": "deployment-node"}),
    );
    assert_eq!(element(live, "eu-west-1")["parentId"], aws["id"]);
    let all: Vec<Value> = live
        .content
        .elements
        .iter()
        .map(hiero_core::stored::StoredElement::to_json)
        .collect();
    let pods = all
        .iter()
        .find(|e| e["label"] == "booking" && e["instanceCount"] == "3-12")
        .expect("the booking pods");
    assert_eq!(pods["technology"], "Kubernetes Deployment");
    let instance = all
        .iter()
        .find(|e| e["label"] == "Booking Service" && e["parentId"] == pods["id"])
        .expect("the booking service on them");
    assert_has(
        instance,
        &json!({"kind": "container", "containerType": "service"}),
    );
    assert_has(
        &element(live, "Route 53"),
        &json!({"kind": "infrastructure-node", "technology": "Amazon Route 53", "parentId": aws["id"]}),
    );
}

#[test]
fn keeps_relationships_tags_their_kind_and_their_text() {
    let travel = travel();
    let containers = named(&travel, CONTAINERS);
    let all = connections(containers);
    // Tags people give relationships, such as Synchronous.
    assert!(all.iter().any(|c| {
        c["labels"]
            .as_array()
            .is_some_and(|l| l.contains(&json!("Synchronous")))
    }));
    // Asynchronous ones as their kind, not as tags.
    let bus = element(containers, "Event Bus");
    let triggers = all
        .iter()
        .find(|c| c["sourceId"] == bus["id"] && c["description"] == "Triggers")
        .expect("the bus triggers");
    assert_eq!(triggers["kind"], "async");
    let labels = triggers["labels"].as_array().cloned().unwrap_or_default();
    assert!(!labels.contains(&json!("Asynchronous")) && !labels.contains(&json!("Synchronous")));
    let web = element(containers, "Web Application");
    let booking = element(containers, "Booking Service");
    let books = all
        .iter()
        .find(|c| c["sourceId"] == web["id"] && c["targetId"] == booking["id"])
        .expect("web to booking");
    assert_has(
        books,
        &json!({"description": "Books trips through", "technology": "JSON/HTTPS"}),
    );
}

#[test]
fn keeps_node_perspectives_and_gives_instances_those_of_what_theyre_instances_of() {
    let workspace = json!({
        "name": "Shop",
        "model": {
            "softwareSystems": [
                {"id": "sys", "name": "Shop", "containers": [{
                    "id": "api", "name": "API",
                    "perspectives": [
                        {"name": "Security", "description": "JWT auth", "value": "High"},
                        {"name": "Availability", "description": "Clustered", "value": "99.9%"},
                    ],
                }]},
                {"id": "pay", "name": "Payments",
                 "perspectives": [{"name": "Compliance", "description": "PCI DSS", "value": "Scope"}]},
            ],
            "deploymentNodes": [{
                "id": "cloud", "name": "Cloud", "environment": "Live",
                "perspectives": [{"name": "Security", "description": "Isolated VPC", "value": "VPC"}],
                "infrastructureNodes": [{
                    "id": "lb", "name": "Load Balancer", "environment": "Live",
                    "perspectives": [{"name": "Security", "description": "TLS 1.3", "value": "Edge"}],
                }],
                "containerInstances": [{
                    "id": "api-live", "containerId": "api", "environment": "Live", "instanceId": 1,
                    "perspectives": [{"name": "Security", "description": "Prod WAF", "value": "Critical"}],
                }],
                "softwareSystemInstances": [{
                    "id": "pay-live", "softwareSystemId": "pay", "environment": "Live", "instanceId": 1,
                }],
            }],
        },
        "views": {"deploymentViews": [{
            "key": "Live", "environment": "Live",
            "elements": [{"id": "cloud"}, {"id": "lb"}, {"id": "api-live"}, {"id": "pay-live"}],
            "relationships": [],
        }]},
    });
    let result = imported(&workspace.to_string(), false);
    let live = &result.files.diagram;
    let perspectives = |label: &str| element(live, label)["perspectives"].clone();
    assert_eq!(
        perspectives("Cloud"),
        json!([{"name": "Security", "description": "Isolated VPC", "value": "VPC"}])
    );
    assert_eq!(
        perspectives("Load Balancer"),
        json!([{"name": "Security", "description": "TLS 1.3", "value": "Edge"}])
    );
    // The instance's own Security wins over the container's; Availability is the container's.
    assert_eq!(
        perspectives("API"),
        json!([
            {"name": "Security", "description": "Prod WAF", "value": "Critical"},
            {"name": "Availability", "description": "Clustered", "value": "99.9%"},
        ])
    );
    // A system's instance has the system's.
    assert_eq!(
        perspectives("Payments"),
        json!([{"name": "Compliance", "description": "PCI DSS", "value": "Scope"}])
    );
}

/// A perspective in a workspace keeps to Structurizr's: a badge colour or dashed border, which
/// only conceptual, high level, and physical elements have, is left out.
#[test]
fn leaves_out_a_perspectives_badge_colour_and_border() {
    let workspace = json!({
        "name": "Shop",
        "model": {"softwareSystems": [{
            "id": "sys", "name": "Shop",
            "perspectives": [{"name": "Security", "value": "High", "color": "red",
                              "dashed": true}],
        }]},
        "views": {"systemLandscapeViews": [{
            "key": "Landscape", "elements": [{"id": "sys"}], "relationships": [],
        }]},
    });
    let result = imported(&workspace.to_string(), false);
    assert_eq!(
        element(&result.files.diagram, "Shop")["perspectives"],
        json!([{"name": "Security", "value": "High"}])
    );
}
