//! Importing only the views chosen, and as what.

use super::*;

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
