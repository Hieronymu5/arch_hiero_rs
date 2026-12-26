//! Which diagram each view goes under and links to, and which is the top.

use super::*;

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
