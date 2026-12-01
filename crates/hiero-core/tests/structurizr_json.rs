//! Reading and writing Structurizr's `workspace.json`, as the prototype's
//! `workspace-json.spec.ts` checks it, against Structurizr's own test workspaces (see
//! `fixtures/structurizr/README.md`).

use hiero_core::structurizr::workspace::{Model, Person, ViewConfiguration};
use hiero_core::structurizr::{Workspace, read_workspace_json, write_workspace_json};
use serde_json::{Value, json};

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

const STRUCTURIZR_FIXTURES: [&str; 9] = [
    "big-bank-plc",
    "amazon-web-services",
    "groups",
    "spring-petclinic",
    "extend",
    "legacy-31",
    "legacy-36141",
    "legacy-39459",
    "views-without-order",
];

/// A small workspace with one of each kind of reference, to break one at a time.
fn shop() -> Value {
    json!({
        "name": "Shop",
        "model": {
            "people": [{
                "id": "1", "name": "Customer", "tags": "Element,Person",
                "relationships": [{"id": "10", "sourceId": "1", "destinationId": "2", "description": "Buys"}]
            }],
            "softwareSystems": [{
                "id": "2", "name": "Shop",
                "containers": [{
                    "id": "3", "name": "Web", "technology": "Angular",
                    "components": [{"id": "4", "name": "Cart"}]
                }]
            }],
            "deploymentNodes": [{
                "id": "5", "name": "Server", "environment": "Live",
                "containerInstances": [{"id": "6", "containerId": "3", "environment": "Live"}]
            }]
        },
        "views": {
            "systemLandscapeViews": [
                {"key": "Landscape", "elements": [{"id": "1", "x": 0, "y": 0}], "relationships": [{"id": "10"}]}
            ],
            "containerViews": [{"key": "Containers", "softwareSystemId": "2", "elements": [{"id": "3"}]}],
            "componentViews": [{"key": "Components", "containerId": "3", "elements": [{"id": "4"}]}],
            "filteredViews": [{"key": "Filtered", "baseViewKey": "Landscape", "mode": "Exclude", "tags": []}],
            "configuration": {"defaultView": "Landscape"}
        }
    })
}

/// `shop()` with the value at `pointer` set to `value`, or removed when it's `null`, as text.
fn shop_with(pointer: &str, value: Value) -> String {
    let mut workspace = shop();
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    let parent = workspace.pointer_mut(parent).unwrap();
    match parent {
        Value::Object(map) if value.is_null() => {
            map.remove(key);
        }
        Value::Object(map) => {
            map.insert(key.to_owned(), value);
        }
        Value::Array(items) => items[key.parse::<usize>().unwrap()] = value,
        _ => panic!("{pointer} isn't in an object or list"),
    }
    workspace.to_string()
}

fn refused(text: &str) -> String {
    read_workspace_json(text).unwrap_err().0
}

#[test]
fn writes_travel_dsls_workspace_exactly_as_structurizr_did_leaving_nothing_out() {
    let text = fixture("travel.json");
    let read = read_workspace_json(&text).unwrap();
    assert_eq!(read.ignored, Vec::<String>::new());
    let written: Value = serde_json::from_str(&write_workspace_json(&read.workspace)).unwrap();
    let original: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(written, original);
}

#[test]
fn reads_structurizrs_workspaces_and_reads_what_it_writes_back_the_same() {
    for name in STRUCTURIZR_FIXTURES {
        let first = read_workspace_json(&fixture(&format!("structurizr/{name}.json")))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let again = read_workspace_json(&write_workspace_json(&first.workspace)).unwrap();
        assert_eq!(again.workspace, first.workspace, "{name}");
        assert_eq!(again.ignored, Vec::<String>::new(), "{name}");
    }
}

#[test]
fn lists_the_fields_older_versions_wrote_that_structurizr_has_since_dropped() {
    let ignored = read_workspace_json(&fixture("structurizr/big-bank-plc.json"))
        .unwrap()
        .ignored;
    for field in [
        "views.containerViews[].automaticLayout.implementation",
        "views.containerViews[].automaticLayout.applied",
        "views.configuration.branding",
    ] {
        assert!(ignored.iter().any(|i| i == field), "{field} in {ignored:?}");
    }
    let ignored = read_workspace_json(&fixture("structurizr/legacy-36141.json"))
        .unwrap()
        .ignored;
    for field in [
        "revision",
        "model.people[].defaultTags",
        "model.softwareSystems[].containers[].components[].size",
    ] {
        assert!(ignored.iter().any(|i| i == field), "{field} in {ignored:?}");
    }
}

#[test]
fn reads_a_number_where_text_belongs_as_text() {
    let read = read_workspace_json(&fixture("structurizr/legacy-36141.json")).unwrap();
    let nodes = read.workspace.model.unwrap().deployment_nodes.unwrap();
    assert_eq!(nodes[0].instances.as_deref(), Some("1"));
    let numbered = read_workspace_json(&shop_with("/model/people/0/id", json!(1))).unwrap();
    let people = numbered.workspace.model.unwrap().people.unwrap();
    assert_eq!(people[0].element.item.id, "1");
}

#[test]
fn reads_null_as_left_out_and_properties_numbers_and_booleans_as_text() {
    let mut workspace = shop();
    let person = workspace.pointer_mut("/model/people/0").unwrap();
    person["description"] = Value::Null;
    person["url"] = Value::Null;
    person["properties"] = json!({"tier": 1, "vip": true, "gone": null});
    let read = read_workspace_json(&workspace.to_string()).unwrap();
    let person = &read.workspace.model.unwrap().people.unwrap()[0];
    assert_eq!(person.element.description, None);
    assert_eq!(person.element.item.url, None);
    let properties = person.element.item.properties.clone().unwrap();
    assert_eq!(
        properties.into_iter().collect::<Vec<_>>(),
        [("tier".into(), "1".into()), ("vip".into(), "true".into())]
    );
}

#[test]
fn leaves_out_a_value_from_a_newer_version_saying_what_it_was() {
    let text = shop_with(
        "/views/configuration/styles",
        json!({"elements": [{"tag": "Element", "shape": "Octagon", "background": "#ffffff"}]}),
    );
    let read = read_workspace_json(&text).unwrap();
    let written: Value = serde_json::to_value(&read.workspace).unwrap();
    assert_eq!(
        written["views"]["configuration"]["styles"]["elements"],
        json!([{"tag": "Element", "background": "#ffffff"}])
    );
    assert_eq!(
        read.ignored,
        ["views.configuration.styles.elements[].shape = \"Octagon\""]
    );
}

#[test]
fn reads_a_file_that_starts_with_a_byte_order_mark() {
    let plain = read_workspace_json(&shop().to_string()).unwrap();
    let marked = read_workspace_json(&format!("\u{feff}{}", shop())).unwrap();
    assert_eq!(marked, plain);
}

#[test]
fn writes_each_objects_keys_in_alphabetical_order_indented_by_two_spaces() {
    let workspace = Workspace {
        name: Some("Shop".into()),
        model: Some(Model {
            people: Some(Vec::<Person>::new()),
            ..Model::default()
        }),
        id: Some(1.0),
        ..Workspace::default()
    };
    assert_eq!(
        write_workspace_json(&workspace),
        "{\n  \"id\": 1,\n  \"model\": {\n    \"people\": []\n  },\n  \"name\": \"Shop\"\n}\n"
    );
}

#[test]
fn refuses_what_isnt_a_workspace() {
    assert_eq!(refused("{ \"name\": "), "The file isn’t valid JSON.");
    assert!(refused("[]").starts_with("The file isn’t a Structurizr workspace"));
    assert_eq!(
        refused(r#"{"format": "archhiero-diagram", "version": 1, "diagram": {}}"#),
        "The file isn’t a Structurizr workspace: it has no model and no views."
    );
}

#[test]
fn says_where_something_is_missing_or_the_wrong_type() {
    assert_eq!(
        refused(&shop_with("/model/people/0/name", Value::Null)),
        "model.people[0].name is missing."
    );
    assert_eq!(
        refused(&shop_with(
            "/model/softwareSystems/0/containers/0/technology",
            json!(["Angular"])
        )),
        "model.softwareSystems[0].containers[0].technology must be text."
    );
    assert_eq!(
        refused(&shop_with(
            "/views/systemLandscapeViews/0/elements/0/x",
            json!("0")
        )),
        "views.systemLandscapeViews[0].elements[0].x must be a number."
    );
    assert_eq!(
        refused(&shop_with("/model/people", json!({}))),
        "model.people must be a list."
    );
}

#[test]
fn refuses_an_id_used_twice() {
    assert_eq!(
        refused(&shop_with("/model/softwareSystems/0/id", json!("1"))),
        "model.softwareSystems[0]: the id \"1\" is already used by model.people[0]."
    );
    assert!(
        refused(&shop_with("/model/people/0/relationships/0/id", json!("4")))
            .ends_with("the id \"4\" is already used by model.people[0].relationships[0].")
    );
}

#[test]
fn refuses_a_relationship_to_or_from_an_element_that_isnt_there() {
    assert_eq!(
        refused(&shop_with(
            "/model/people/0/relationships/0/destinationId",
            json!("99")
        )),
        "model.people[0].relationships[0].destinationId: \"99\" isn’t an element."
    );
    assert_eq!(
        refused(&shop_with(
            "/model/people/0/relationships/0/linkedRelationshipId",
            json!("1")
        )),
        "model.people[0].relationships[0].linkedRelationshipId: \"1\" isn’t a relationship."
    );
}

#[test]
fn refuses_an_instance_of_something_that_isnt_a_container_or_system() {
    assert_eq!(
        refused(&shop_with(
            "/model/deploymentNodes/0/containerInstances/0/containerId",
            json!("2")
        )),
        "model.deploymentNodes[0].containerInstances[0].containerId: \"2\" isn’t a container."
    );
}

#[test]
fn refuses_a_view_of_or_showing_something_that_isnt_there() {
    assert_eq!(
        refused(&shop_with(
            "/views/componentViews/0/containerId",
            json!("2")
        )),
        "views.componentViews[0].containerId: \"2\" isn’t a container."
    );
    assert_eq!(
        refused(&shop_with(
            "/views/containerViews/0/elements/0/id",
            json!("10")
        )),
        "views.containerViews[0].elements[0].id: \"10\" isn’t an element."
    );
    assert_eq!(
        refused(&shop_with(
            "/views/systemLandscapeViews/0/animations",
            json!([{"order": 1, "relationships": ["1"]}])
        )),
        "views.systemLandscapeViews[0].animations[0].relationships[0]: \"1\" isn’t a relationship."
    );
}

#[test]
fn refuses_two_views_with_one_key_and_a_filtered_view_of_a_view_that_isnt_static() {
    assert_eq!(
        refused(&shop_with(
            "/views/componentViews/0/key",
            json!("Landscape")
        )),
        "views.componentViews[0]: the key \"Landscape\" is already used by views.systemLandscapeViews[0]."
    );
    assert!(
        refused(&shop_with(
            "/views/filteredViews/0/baseViewKey",
            json!("Nowhere")
        ))
        .starts_with(
            "views.filteredViews[0].baseViewKey: \"Nowhere\" isn’t the key of a system landscape"
        )
    );
}

#[test]
fn keeps_every_field_it_reads_such_as_an_instances_name() {
    let text = shop_with(
        "/model/deploymentNodes/0/containerInstances/0/name",
        json!("Web 1"),
    );
    let read = read_workspace_json(&text).unwrap();
    let again: Value = serde_json::from_str(&write_workspace_json(&read.workspace)).unwrap();
    assert_eq!(
        again["model"]["deploymentNodes"][0]["containerInstances"][0]["name"],
        "Web 1"
    );
}

#[test]
fn leaves_out_a_default_view_that_isnt_there() {
    let read = read_workspace_json(&shop_with(
        "/views/configuration/defaultView",
        json!("Gone"),
    ))
    .unwrap();
    let configuration = read.workspace.views.unwrap().configuration.unwrap();
    assert_eq!(configuration, ViewConfiguration::default());
    assert_eq!(read.ignored, ["views.configuration.defaultView = \"Gone\""]);
}
