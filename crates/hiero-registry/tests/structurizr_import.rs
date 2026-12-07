//! A Structurizr workspace imported as diagrams, as the prototype's
//! `workspace-to-diagrams.spec.ts` checks it, against Structurizr's own test workspaces and
//! `travel.json`. Where the prototype writes a workspace in the DSL, it's written here as JSON.

use hiero_core::geometry::Rect;
use hiero_core::stored::StoredDiagram;
use hiero_core::structurizr::{Workspace, read_workspace_json};
use hiero_registry::structurizr_import::{
    ImportOptions, ViewKind, WorkspaceImport, importable_views, workspace_to_diagrams,
};
use serde_json::{Value, json};

const NOW: &str = "2026-11-26T09:00:00.000Z";

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/../hiero-core/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Options with diagram ids d1, d2, and so on.
fn numbered<'a>() -> ImportOptions<'a> {
    let mut n = 0;
    ImportOptions {
        new_id: Some(Box::new(move |_: &str, _: &str| {
            n += 1;
            format!("d{n}")
        })),
        ..ImportOptions::new(NOW.into())
    }
}

/// The workspace in `text` imported, with diagram ids d1, d2, and so on.
fn imported(text: &str, from_json: bool) -> WorkspaceImport {
    let read = read_workspace_json(text).unwrap();
    workspace_to_diagrams(
        &read.workspace,
        ImportOptions {
            layout_from_json: from_json,
            ignored: read.ignored,
            ..numbered()
        },
    )
    .unwrap()
}

fn travel() -> WorkspaceImport {
    imported(&fixture("travel.json"), true)
}

/// Every diagram an import made, the top one first.
fn diagrams_of(result: &WorkspaceImport) -> Vec<&StoredDiagram> {
    std::iter::once(&result.files.diagram)
        .chain(result.files.sub_diagrams.iter().map(|s| &s.diagram))
        .collect()
}

fn named<'a>(result: &'a WorkspaceImport, name: &str) -> &'a StoredDiagram {
    diagrams_of(result)
        .into_iter()
        .find(|d| d.meta.name == name)
        .unwrap_or_else(|| panic!("No diagram called {name}."))
}

/// An element by its name, as its file's JSON.
fn element(diagram: &StoredDiagram, label: &str) -> Value {
    diagram
        .content
        .elements
        .iter()
        .find(|e| e.label == label)
        .unwrap_or_else(|| panic!("No element called {label} on {}.", diagram.meta.name))
        .to_json()
}

fn connections(diagram: &StoredDiagram) -> Vec<Value> {
    diagram
        .content
        .connections
        .iter()
        .map(hiero_core::stored::StoredConnection::to_json)
        .collect()
}

/// Whether `value` has each of `expected`'s fields, with its value.
#[track_caller]
fn assert_has(value: &Value, expected: &Value) {
    for (key, want) in expected.as_object().unwrap() {
        assert_eq!(value.get(key), Some(want), "{key} of {value}");
    }
}

const CONTEXT: &str = "System Context View: Voyago Booking Platform";
const CONTAINERS: &str = "Container View: Voyago Booking Platform (Containers)";
const BOOKING: &str =
    "Component View: Voyago Booking Platform - Booking Service (BookingComponents)";
const LIVE: &str = "Deployment View: Voyago Booking Platform - Live";

#[test]
fn makes_structurizrs_workspaces_into_diagrams_the_import_accepts_each_after_its_parent() {
    let names = [
        "travel.json",
        "structurizr/big-bank-plc.json",
        "structurizr/amazon-web-services.json",
        "structurizr/groups.json",
        "structurizr/spring-petclinic.json",
        "structurizr/extend.json",
        "structurizr/legacy-31.json",
        "structurizr/legacy-36141.json",
        "structurizr/legacy-39459.json",
        "structurizr/views-without-order.json",
    ];
    for name in names {
        for from_json in [true, false] {
            // Each diagram is read as an imported file is, so made at all means accepted.
            let result = imported(&fixture(name), from_json);
            let mut seen = vec![result.files.diagram.meta.id.clone()];
            for sub in &result.files.sub_diagrams {
                assert!(
                    seen.contains(&sub.parent),
                    "{name}: {}",
                    sub.diagram.meta.name
                );
                seen.push(sub.diagram.meta.id.clone());
            }
        }
    }
}

#[test]
fn puts_each_view_under_the_one_it_details_as_the_c4_models_levels_go() {
    let travel = travel();
    let name_of = |id: &hiero_core::model::DiagramId| {
        diagrams_of(&travel)
            .into_iter()
            .find(|d| d.meta.id == *id)
            .map(|d| d.meta.name.clone())
            .unwrap()
    };
    assert_eq!(
        travel.files.diagram.meta.name,
        "Voyago: the system landscape"
    );
    let tree: Vec<(String, String)> = travel
        .files
        .sub_diagrams
        .iter()
        .map(|s| (s.diagram.meta.name.clone(), name_of(&s.parent)))
        .collect();
    let landscape = "Voyago: the system landscape";
    let expected = [
        (CONTEXT, landscape),
        ("System Context View: Voyago Rewards", landscape),
        ("Dynamic View", landscape),
        ("Deployment View: Live", landscape),
        ("Deployment View: Staging", landscape),
        ("Policy, contracts and regulation", landscape),
        (CONTAINERS, CONTEXT),
        (
            "Container View: Voyago Booking Platform (BookingNeighbourhood)",
            CONTEXT,
        ),
        (
            "Container View: Voyago Rewards",
            "System Context View: Voyago Rewards",
        ),
        (BOOKING, CONTAINERS),
        (
            "Component View: Voyago Booking Platform - Payment Service",
            CONTAINERS,
        ),
        (
            "Component View: Voyago Booking Platform - Booking Service (SupplierAdapters)",
            CONTAINERS,
        ),
        ("Book a trip", CONTAINERS),
        ("Dynamic View: Voyago Booking Platform", CONTAINERS),
        (
            "Deployment View: Voyago Booking Platform - Development",
            CONTAINERS,
        ),
        (LIVE, CONTAINERS),
        (
            "Dynamic View: Voyago Booking Platform - Booking Service",
            BOOKING,
        ),
    ];
    assert_eq!(
        tree,
        expected
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn links_each_system_and_container_to_the_diagram_that_details_it() {
    let travel = travel();
    let landscape = &travel.files.diagram;
    let context = named(&travel, CONTEXT);
    let containers = named(&travel, CONTAINERS);
    let id = |d: &StoredDiagram| json!(d.meta.id.0);
    assert_eq!(
        element(landscape, "Voyago Booking Platform")["subDiagramId"],
        id(context)
    );
    assert_eq!(
        element(context, "Voyago Booking Platform")["subDiagramId"],
        id(containers)
    );
    assert_eq!(
        element(containers, "Booking Service")["subDiagramId"],
        id(named(&travel, BOOKING))
    );
    assert_eq!(
        element(context, "Voyago Rewards")["subDiagramId"],
        id(named(&travel, "System Context View: Voyago Rewards"))
    );
    assert_eq!(element(context, "Traveller").get("subDiagramId"), None);
}

#[test]
fn makes_a_workspaces_only_view_the_top_when_it_has_no_landscape_view() {
    let result = imported(&fixture("structurizr/amazon-web-services.json"), true);
    assert_eq!(result.files.diagram.subtype.as_deref(), Some("deployment"));
    assert!(result.files.sub_diagrams.is_empty());
}

/// Two systems, each with a context view, the second the default when `default` is set.
fn two_systems(default: bool) -> Workspace {
    let configuration = if default {
        json!({"defaultView": "B"})
    } else {
        json!({})
    };
    let text = json!({
        "name": "Two",
        "model": {"softwareSystems": [
            {"id": "1", "name": "A", "relationships": [{"id": "3", "sourceId": "1", "destinationId": "2", "description": "Uses"}]},
            {"id": "2", "name": "B"}
        ]},
        "views": {
            "systemContextViews": [
                {"key": "A", "order": 1, "name": "System Context View: A", "softwareSystemId": "1", "elements": [{"id": "1"}, {"id": "2"}], "relationships": [{"id": "3"}]},
                {"key": "B", "order": 2, "name": "System Context View: B", "softwareSystemId": "2", "elements": [{"id": "1"}, {"id": "2"}], "relationships": [{"id": "3"}]}
            ],
            "configuration": configuration
        }
    });
    read_workspace_json(&text.to_string()).unwrap().workspace
}

#[test]
fn makes_a_landscape_of_the_whole_model_for_the_top_when_several_views_need_one() {
    let result = workspace_to_diagrams(&two_systems(false), numbered()).unwrap();
    let top = &result.files.diagram;
    assert_eq!(top.meta.name, "Two: the system landscape");
    let under: Vec<(String, String)> = result
        .files
        .sub_diagrams
        .iter()
        .map(|s| (s.diagram.meta.name.clone(), s.parent.0.clone()))
        .collect();
    assert_eq!(
        under,
        [
            ("System Context View: A".to_owned(), top.meta.id.0.clone()),
            ("System Context View: B".to_owned(), top.meta.id.0.clone())
        ]
    );
}

#[test]
fn makes_the_default_view_the_top_when_theres_no_landscape_view() {
    let result = workspace_to_diagrams(&two_systems(true), numbered()).unwrap();
    assert_eq!(result.files.diagram.meta.name, "System Context View: B");
}

#[test]
fn refuses_a_workspace_with_nothing_in_it() {
    let empty = read_workspace_json(r#"{"model": {}, "views": {}}"#)
        .unwrap()
        .workspace;
    assert_eq!(
        workspace_to_diagrams(&empty, numbered()).unwrap_err(),
        "The workspace has nothing in it to import."
    );
}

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
fn keeps_each_views_key_scope_environment_and_automatic_layout() {
    let travel = travel();
    let containers = named(&travel, CONTAINERS);
    let platform = containers
        .content
        .elements
        .iter()
        .find(|e| e.kind == "boundary" && e.label == "Voyago Booking Platform")
        .unwrap();
    assert_eq!(
        containers.fields["structurizrView"],
        json!({
            "key": "Containers",
            "scopeId": platform.id.0,
            "automaticLayout": {"rankDirection": "TopBottom", "rankSeparation": 200, "nodeSeparation": 100}
        })
    );
    let live = &named(&travel, LIVE).fields["structurizrView"];
    assert_has(
        live,
        &json!({"key": "LiveDeployment", "environment": "Live"}),
    );
}

#[test]
fn leaves_out_what_c4_diagrams_cant_draw_and_says_so() {
    let workspace = read_workspace_json(
        &json!({
            "model": {"softwareSystems": [
                {"id": "1", "name": "A", "relationships": [
                    {"id": "10", "sourceId": "1", "destinationId": "2", "description": "Calls"},
                    {"id": "11", "sourceId": "1", "destinationId": "2", "description": "Also calls"},
                    {"id": "12", "sourceId": "1", "destinationId": "1", "description": "Calls itself"}
                ]},
                {"id": "2", "name": "B"}
            ]},
            "views": {"systemLandscapeViews": [{
                "key": "All",
                "elements": [{"id": "1"}, {"id": "2"}],
                "relationships": [{"id": "10"}, {"id": "11"}, {"id": "12"}]
            }]}
        })
        .to_string(),
    )
    .unwrap()
    .workspace;
    let result = workspace_to_diagrams(&workspace, numbered()).unwrap();
    let descriptions: Vec<Value> = connections(&result.files.diagram)
        .iter()
        .map(|c| c["description"].clone())
        .collect();
    assert_eq!(descriptions, [json!("Calls")]);
    assert_eq!(
        result.report,
        [
            "Where two elements had more than one relationship the same way, only the first was kept: All.",
            "Relationships from an element to itself were left out: All."
        ]
    );
}

#[test]
fn makes_a_views_animation_steps_tags_and_a_scene_for_each() {
    let travel = travel();
    let context = named(&travel, CONTEXT);
    let tags: Vec<&str> = context.tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(tags, ["Step 1", "Step 2", "Step 3", "Step 4", "Step 5"]);
    let sizes: Vec<usize> = context.scenes.iter().map(|s| s.tags.len()).collect();
    assert_eq!(sizes, [1, 2, 3, 4, 5]);
    assert_eq!(
        element(context, "Voyago Booking Platform")["tags"],
        json!(["step-1"])
    );
    assert_eq!(
        element(context, "Global Distribution System")["tags"],
        json!(["step-3"])
    );
}

#[test]
fn makes_a_filtered_view_a_scene_on_the_view_it_filters() {
    let travel = travel();
    let landscape = &travel.files.diagram;
    let scenes: Vec<&str> = landscape.scenes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        scenes,
        [
            "LandscapeToday",
            "The landscape with planned systems",
            "Everything"
        ]
    );
    let today = json!(landscape.scenes[0].tags[0]);
    let tags_of = |label: &str| {
        element(landscape, label)["tags"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    assert!(tags_of("Voyago Booking Platform").contains(&today));
    assert!(!tags_of("Carbon Offset Service").contains(&today));
}

#[test]
fn makes_a_dynamic_view_a_sequence_diagram_its_steps_in_order_answers_as_returns() {
    let travel = travel();
    let trip = named(&travel, "Book a trip");
    assert_eq!(trip.meta.diagram_type.as_str(), "sequence");
    let participants: Vec<(String, String)> = trip
        .content
        .elements
        .iter()
        .map(|e| (e.label.clone(), e.kind.clone()))
        .collect();
    let expected = [
        ("Traveller", "actor"),
        ("Web Application", "application"),
        ("Search Service", "application"),
        ("Global Distribution System", "application"),
        ("Booking Service", "application"),
        ("Payment Service", "application"),
        ("Payment Service Provider", "application"),
        ("Event Bus", "application"),
        ("Notification Service", "application"),
        ("E-mail & SMS Gateway", "application"),
    ];
    assert_eq!(
        participants,
        expected
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect::<Vec<_>>()
    );
    let messages = connections(trip);
    let labels: Vec<&str> = messages
        .iter()
        .map(|m| m["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        labels,
        [
            "Searches for a trip",
            "Requests availability",
            "Gets flight fares",
            "Chooses an offer and pays",
            "Books the offer",
            "Authorises the payment",
            "Captures the payment",
            "Publishes BookingConfirmed",
            "Triggers the confirmation",
            "Sends the confirmation e-mail",
            "Returns the booking reference"
        ]
    );
    let last = messages.last().unwrap();
    assert_eq!(last["kind"], "return");
    let source = trip
        .content
        .elements
        .iter()
        .find(|e| json!(e.id.0) == last["sourceId"])
        .unwrap();
    assert_eq!(source.label, "Booking Service");
    let xs: Vec<f64> = trip.content.elements.iter().map(|e| e.x).collect();
    let mut sorted = xs.clone();
    sorted.sort_by(f64::total_cmp);
    assert_eq!(xs, sorted);
}

#[test]
fn keeps_elements_laid_out_automatically_apart_from_one_another() {
    let travel = travel();
    for diagram in diagrams_of(&travel)
        .into_iter()
        .filter(|d| d.meta.diagram_type.as_str() == "c4")
    {
        let size = |e: &hiero_core::stored::StoredElement| {
            (e.width.unwrap_or(200.0), e.height.unwrap_or(120.0))
        };
        let siblings = |parent: Option<&hiero_core::model::ElementId>| -> Vec<Rect> {
            diagram
                .content
                .elements
                .iter()
                .filter(|e| e.parent_id.as_ref() == parent)
                .map(|e| {
                    let (w, h) = size(e);
                    Rect::new(e.x, e.y, w, h)
                })
                .collect()
        };
        let groups = std::iter::once(None).chain(
            diagram
                .content
                .elements
                .iter()
                .filter(|e| e.kind == "boundary")
                .map(|e| Some(&e.id)),
        );
        for group in groups {
            let rects = siblings(group);
            for (i, a) in rects.iter().enumerate() {
                for b in &rects[i + 1..] {
                    assert!(!a.overlaps(b), "{}: {a:?} and {b:?}", diagram.meta.name);
                }
            }
        }
    }
}

#[test]
fn places_elements_where_the_workspace_did_scaled_unless_the_view_lays_itself_out() {
    let text = fixture("structurizr/legacy-36141.json");
    let workspace = read_workspace_json(&text).unwrap().workspace;
    let view = &workspace
        .views
        .as_ref()
        .unwrap()
        .container_views
        .as_ref()
        .unwrap()[0];
    let name = view
        .view
        .view
        .title
        .clone()
        .or_else(|| view.view.view.name.clone())
        .unwrap_or_else(|| view.view.view.key.clone());
    let positioned = |from_json: bool| -> Vec<(String, f64, f64)> {
        let result = imported(&text, from_json);
        named(&result, &name)
            .content
            .elements
            .iter()
            .map(|e| (e.id.0.clone(), e.x, e.y))
            .collect()
    };
    let json_placed = positioned(true);
    let at = |id: &str| json_placed.iter().find(|(e, _, _)| e == id).cloned();
    let both: Vec<_> = view
        .view
        .elements
        .iter()
        .flatten()
        .filter(|e| at(&format!("e-{}", e.id)).is_some())
        .take(2)
        .collect();
    let (a, b) = (both[0], both[1]);
    let (_, ax, ay) = at(&format!("e-{}", a.id)).unwrap();
    let (_, bx, by) = at(&format!("e-{}", b.id)).unwrap();
    let (wx, wy) = (b.x.unwrap() - a.x.unwrap(), b.y.unwrap() - a.y.unwrap());
    assert_eq!((bx - ax).signum(), wx.signum());
    assert_eq!((by - ay).signum(), wy.signum());
    assert!((bx - ax).abs() < wx.abs());
    assert_ne!(positioned(false), json_placed);
}

#[test]
fn reports_what_wasnt_imported_or_was_imported_differently() {
    assert_eq!(
        travel().report,
        [
            "Text longer than ArchHiero keeps was shortened (6 times).",
            "Icons on the web weren’t fetched: https://static.structurizr.com/icons/robot.png.",
            "Parallel steps in dynamic views are shown one after another: AvailabilitySearch.",
            "Health checks aren’t imported: LiveDeployment, LiveMultiCloud.",
            "Image views aren’t imported: AnalyticsPipeline, EventFlow, SupplierMap.",
            "Themes weren’t applied, as their icons weren’t fetched: amazon-web-services-2025.07, microsoft-azure-2025.11, google-cloud-platform-2025.09, kubernetes."
        ]
    );
    assert!(
        imported(&fixture("structurizr/legacy-31.json"), true)
            .report
            .contains(&"Documentation and decision records aren’t imported.".to_owned())
    );
}

// The import's choices, on a small shop: the prototype writes it in the DSL.

fn shop() -> Workspace {
    let text = json!({
        "name": "Shop",
        "model": {
            "people": [{"id": "1", "name": "User", "tags": "Element,Person", "relationships": [
                {"id": "5", "sourceId": "1", "destinationId": "3", "description": "Browses", "tags": "Relationship"},
                {"id": "8", "sourceId": "1", "destinationId": "2", "description": "Browses", "tags": "Relationship", "linkedRelationshipId": "5"}
            ]}],
            "softwareSystems": [{"id": "2", "name": "Shop", "tags": "Element,Software System", "containers": [
                {"id": "3", "name": "Web", "tags": "Element,Container,Front", "relationships": [
                    {"id": "6", "sourceId": "3", "destinationId": "4", "description": "Calls", "tags": "Relationship"}
                ]},
                {"id": "4", "name": "API", "tags": "Element,Container,Back", "relationships": [
                    {"id": "7", "sourceId": "4", "destinationId": "9", "description": "Reads from", "tags": "Relationship"}
                ]},
                {"id": "9", "name": "Database", "tags": "Element,Container,Back"}
            ]}]
        },
        "views": {
            "systemLandscapeViews": [{"key": "Landscape", "order": 1, "name": "System Landscape View",
                "elements": [{"id": "1"}, {"id": "2"}], "relationships": [{"id": "8"}]}],
            "containerViews": [{"key": "Containers", "order": 2, "name": "Container View: Shop", "softwareSystemId": "2",
                "elements": [{"id": "1"}, {"id": "3"}, {"id": "4"}, {"id": "9"}],
                "relationships": [{"id": "5"}, {"id": "6"}, {"id": "7"}]}],
            "filteredViews": [{"key": "BackEnd", "order": 3, "name": "Filtered: Container View: Shop",
                "baseViewKey": "Containers", "mode": "Include", "tags": ["Back"], "description": "Only the back end"}],
            "dynamicViews": [{"key": "Checkout", "order": 4, "name": "Dynamic View: Shop", "elementId": "2",
                "elements": [{"id": "1"}, {"id": "3"}, {"id": "4"}, {"id": "9"}],
                "relationships": [
                    {"id": "5", "order": "1", "description": "Opens the basket"},
                    {"id": "6", "order": "2", "description": "Submits the order"},
                    {"id": "7", "order": "3", "description": "Saves the order"},
                    {"id": "5", "order": "4", "description": "Shows the receipt", "response": true}
                ]}]
        }
    });
    read_workspace_json(&text.to_string()).unwrap().workspace
}

fn run(change: impl FnOnce(&mut ImportOptions<'static>)) -> WorkspaceImport {
    let mut options = ImportOptions {
        layout_from_json: false,
        ..numbered()
    };
    change(&mut options);
    workspace_to_diagrams(&shop(), options).unwrap()
}

fn names(result: &WorkspaceImport) -> Vec<String> {
    diagrams_of(result)
        .into_iter()
        .map(|d| d.meta.name.clone())
        .collect()
}

#[test]
fn lists_the_views_to_choose_from_in_the_workspaces_order() {
    let views: Vec<(String, String, ViewKind)> = importable_views(&shop())
        .into_iter()
        .map(|v| (v.key, v.name, v.kind))
        .collect();
    let expected = [
        ("Landscape", "System Landscape View", ViewKind::Landscape),
        ("Containers", "Container View: Shop", ViewKind::Container),
        (
            "BackEnd",
            "Filtered: Container View: Shop",
            ViewKind::Filtered,
        ),
        ("Checkout", "Dynamic View: Shop", ViewKind::Dynamic),
    ];
    assert_eq!(
        views,
        expected
            .iter()
            .map(|(k, n, kind)| ((*k).to_owned(), (*n).to_owned(), *kind))
            .collect::<Vec<_>>()
    );
}

#[test]
fn imports_only_the_views_chosen_the_first_at_the_top_when_no_landscape_is() {
    let checkout = run(|o| o.views = Some(vec!["Checkout".into()]));
    assert_eq!(names(&checkout), ["Dynamic View: Shop"]);
    // With none chosen, a landscape of the whole model is made.
    let none = run(|o| o.views = Some(vec![]));
    assert_eq!(names(&none), ["Shop: the system landscape"]);
}

#[test]
fn makes_each_views_diagram_id_from_its_key_and_type() {
    let result =
        run(|o| o.new_id = Some(Box::new(|key: &str, kind: &str| format!("{kind}:{key}"))));
    let ids: Vec<String> = diagrams_of(&result)
        .into_iter()
        .map(|d| d.meta.id.0.clone())
        .collect();
    assert_eq!(ids, ["c4:Landscape", "c4:Containers", "sequence:Checkout"]);
}

#[test]
fn makes_a_filtered_view_a_diagram_of_its_own_under_its_base_when_asked() {
    let result = run(|o| {
        o.filtered_as_diagrams = true;
        o.new_id = Some(Box::new(|key: &str, _: &str| key.to_owned()));
    });
    let filtered = result
        .files
        .sub_diagrams
        .iter()
        .find(|s| s.diagram.meta.name == "Filtered: Container View: Shop")
        .unwrap();
    assert_eq!(filtered.parent.0, "Containers");
    assert_eq!(
        filtered.diagram.meta.description.as_deref(),
        Some("Only the back end")
    );
    let labels: Vec<&str> = filtered
        .diagram
        .content
        .elements
        .iter()
        .filter(|e| e.kind != "boundary")
        .map(|e| e.label.as_str())
        .collect();
    assert_eq!(labels, ["API", "Database"]);
    let descriptions: Vec<Value> = connections(&filtered.diagram)
        .iter()
        .map(|c| c["description"].clone())
        .collect();
    assert_eq!(descriptions, [json!("Reads from")]);
    // And no scenes on the base.
    assert!(named(&result, "Container View: Shop").scenes.is_empty());
}

#[test]
fn keeps_filtered_views_as_scenes_on_their_base_by_default() {
    let result = run(|_| {});
    let scenes: Vec<String> = named(&result, "Container View: Shop")
        .scenes
        .iter()
        .map(|s| s.name.clone())
        .collect();
    assert_eq!(scenes, ["BackEnd", "Everything"]);
}

#[test]
fn draws_a_dynamic_view_as_a_dynamic_c4_diagram_a_step_each_when_asked() {
    let result = run(|o| o.dynamic_as_c4 = true);
    let checkout = named(&result, "Dynamic View: Shop");
    assert_eq!(checkout.meta.diagram_type.as_str(), "c4");
    assert_eq!(checkout.subtype.as_deref(), Some("dynamic"));
    let name = |id: &Value| {
        checkout
            .content
            .elements
            .iter()
            .find(|e| json!(e.id.0) == *id)
            .unwrap()
            .label
            .clone()
    };
    let steps: Vec<String> = connections(checkout)
        .iter()
        .map(|c| {
            format!(
                "{} {}->{} {} {}",
                c["order"].as_str().unwrap(),
                name(&c["sourceId"]),
                name(&c["targetId"]),
                c["description"].as_str().unwrap(),
                c["kind"].as_str().unwrap_or_default()
            )
        })
        .collect();
    assert_eq!(
        steps,
        [
            "1 User->Web Opens the basket ",
            "2 Web->API Submits the order ",
            "3 API->Database Saves the order ",
            // The answer runs back along the relationship it answers.
            "4 Web->User Shows the receipt return"
        ]
    );
}

#[test]
fn makes_the_same_diagrams_from_the_travel_dsl_as_from_its_json() {
    use hiero_core::structurizr::dsl::parse_dsl;
    let corpus: Vec<Value> = serde_json::from_str(&fixture("dsl-corpus.json")).unwrap();
    let travel = corpus.iter().find(|c| c["name"] == "travel").unwrap();
    let diagrams = |workspace: &Workspace| {
        workspace_to_diagrams(
            workspace,
            ImportOptions {
                layout_from_json: false,
                ..numbered()
            },
        )
        .unwrap()
    };
    let from_dsl = parse_dsl(
        travel["dsl"].as_str().unwrap(),
        travel["path"].as_str(),
        &std::collections::BTreeMap::new(),
    )
    .unwrap()
    .workspace;
    let from_json = read_workspace_json(&travel["json"].to_string())
        .unwrap()
        .workspace;
    let (a, b) = (diagrams(&from_dsl), diagrams(&from_json));
    assert!(a.files.sub_diagrams.len() > 10);
    assert_eq!(a, b);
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
