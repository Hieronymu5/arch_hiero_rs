//! A Structurizr workspace imported as diagrams, as the prototype's
//! `workspace-to-diagrams.spec.ts` checks it, against Structurizr's own test workspaces and
//! `travel.json`. Where the prototype writes a workspace in the DSL, it's written here as JSON.

use hiero_core::geometry::Rect;
use hiero_core::stored::StoredDiagram;
use hiero_registry::structurizr_import::{
    ImportOptions, ViewKind, WorkspaceImport, importable_views, workspace_to_diagrams,
};
use hiero_structurizr::{Workspace, read_workspace_json};
use serde_json::{Value, json};

mod choosing;
mod elements;
mod hierarchy;

const NOW: &str = "2026-11-26T09:00:00.000Z";

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/../hiero-structurizr/tests/fixtures/{name}",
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

fn names(result: &WorkspaceImport) -> Vec<String> {
    diagrams_of(result)
        .into_iter()
        .map(|d| d.meta.name.clone())
        .collect()
}

#[test]
fn makes_the_same_diagrams_from_the_travel_dsl_as_from_its_json() {
    use hiero_structurizr::dsl::parse_dsl;
    let travel: Value = serde_json::from_str(&fixture("dsl-corpus/travel.json")).unwrap();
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
