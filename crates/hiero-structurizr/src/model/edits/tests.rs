use super::super::{from_stored, to_stored};
use super::*;
use crate::workspace::InteractionStyle;

fn shop() -> Workspace {
    serde_json::from_value(json!({
        "name": "Shop",
        "model": {
            "people": [{"id": "1", "name": "User", "tags": "Element,Person"}],
            "softwareSystems": [{"id": "2", "name": "Shop", "tags": "Element,Software System",
                "containers": [
                    {"id": "3", "name": "Web", "tags": "Element,Container"},
                    {"id": "4", "name": "Database", "tags": "Element,Container"}]}],
            "deploymentNodes": [{"id": "5", "name": "Cloud", "environment": "Live",
                "containerInstances": [
                    {"id": "6", "containerId": "3", "instanceId": 1},
                    {"id": "7", "containerId": "4", "instanceId": 1}]}],
        },
    }))
    .unwrap()
}

#[test]
fn adds_elements_named_apart() {
    let w = shop();
    let (w, id) = with_new_element(&w, AddableType::Container, "Web", Some("2")).unwrap();
    assert_eq!(id, "8");
    assert_eq!(element_in(&w, "8").unwrap().fields.name, "Web 2");
    assert!(with_new_element(&w, AddableType::Component, "X", Some("1")).is_none());
    assert_eq!(
        element_name_problem(&w, "8", "Database").as_deref(),
        Some("There’s already a container called Database there.")
    );
    assert_eq!(
        element_name_problem(&w, "8", " ").as_deref(),
        Some("Enter a name.")
    );
}

#[test]
fn reconnects_a_relationship_keeping_what_it_is_and_how_views_draw_it() {
    let mut value = to_stored(&shop());
    value["views"] = json!({"containerViews": [{"key": "Containers", "softwareSystemId": "2",
            "elements": [{"id": "1"}, {"id": "3"}, {"id": "4"}]}]});
    let w = from_stored(Some(&value));
    let (w, id) = with_new_relationship(&w, "1", "3", Some("Uses")).unwrap();
    let w = with_relationship_fields(
        &w,
        &id,
        &RelationshipFields {
            description: Some("Uses".into()),
            technology: Some("HTTPS".into()),
            interaction_style: InteractionStyle::Synchronous,
        },
    );
    let mut value = to_stored(&w);
    value["views"]["containerViews"][0]["relationships"] = json!([{"id": id,
            "routing": "Curved", "position": 70, "vertices": [{"x": 10, "y": 20}]}]);
    let w = from_stored(Some(&value));

    let moved = with_reconnected_relationship(&w, &id, "1", "4").unwrap();
    let r = relationship_in(&moved, &id).unwrap();
    assert_eq!(
        (r.source_id.as_str(), r.destination_id.as_str()),
        ("1", "4")
    );
    assert_eq!(r.fields.technology.as_deref(), Some("HTTPS"));
    // What it implies is made again for its new end: User uses Shop still.
    let index = index_model(&moved);
    let implied: Vec<(&str, &str)> = index
        .relationships()
        .iter()
        .filter(|r| r.relationship.linked_relationship_id.as_deref() == Some(id.as_str()))
        .map(|r| {
            (
                r.relationship.source_id.as_str(),
                r.relationship.destination_id.as_str(),
            )
        })
        .collect();
    assert_eq!(implied, [("1", "2")]);
    // The view keeps its line style and caption place, without its old corners.
    let line = &to_stored(&moved)["views"]["containerViews"][0]["relationships"];
    let line = line
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == json!(id))
        .unwrap();
    assert_eq!(line["routing"], json!("Curved"));
    assert_eq!(line["position"], json!(70));
    assert!(line.get("vertices").is_none());

    // Unchanged when it's already there; refused where it can't go.
    assert_eq!(
        with_reconnected_relationship(&moved, &id, "1", "4").unwrap(),
        moved
    );
    assert_eq!(
        with_reconnected_relationship(&moved, &id, "4", "4").unwrap_err(),
        "An element can’t have a relationship with itself."
    );
    assert!(
        with_reconnected_relationship(&moved, &id, "1", "6")
            .unwrap_err()
            .contains("deployed")
    );
    let implied_id = index
        .relationships()
        .iter()
        .find(|r| r.relationship.linked_relationship_id.as_deref() == Some(id.as_str()))
        .unwrap()
        .relationship
        .item
        .id
        .clone();
    assert!(
        with_reconnected_relationship(&moved, &implied_id, "1", "3")
            .unwrap_err()
            .contains("implied")
    );
    assert_eq!(
        with_reconnected_relationship(&moved, "99", "1", "3").unwrap_err(),
        "This relationship is no longer in the model."
    );
    // Not onto the ends of another with the same description.
    let (with_other, _) = with_new_relationship(&moved, "1", "3", Some("Uses")).unwrap();
    assert!(
        with_reconnected_relationship(&with_other, &id, "1", "3")
            .unwrap_err()
            .contains("already")
    );
}

#[test]
fn relates_elements_implying_and_copying_onto_instances() {
    let w = shop();
    let (w, id) = with_new_relationship(&w, "3", "4", Some("Reads from")).unwrap();
    let index = index_model(&w);
    let copies: Vec<(String, String)> = index
        .relationships()
        .iter()
        .filter(|r| r.relationship.linked_relationship_id.as_deref() == Some(id.as_str()))
        .map(|r| {
            (
                r.relationship.source_id.clone(),
                r.relationship.destination_id.clone(),
            )
        })
        .collect();
    assert_eq!(copies, [("6".to_owned(), "7".to_owned())]);
    assert!(with_new_relationship(&w, "3", "4", Some("Reads from")).is_err());
    assert_eq!(
        with_new_relationship(&w, "6", "7", None).unwrap_err(),
        "Relationships between deployed instances come from the model: add a relationship from Web to Database in the model instead."
    );
    assert!(
        with_new_relationship(&w, "2", "3", None)
            .unwrap_err()
            .contains("inside")
    );
    // Changing it changes its copy too.
    let changed = with_relationship_fields(
        &w,
        &id,
        &RelationshipFields {
            description: Some("Writes to".into()),
            technology: Some("SQL".into()),
            interaction_style: InteractionStyle::Asynchronous,
        },
    );
    let copy = index_model(&changed)
        .relationships()
        .iter()
        .find(|r| r.relationship.source_id == "6")
        .unwrap()
        .relationship
        .clone();
    assert_eq!(copy.description.as_deref(), Some("Writes to"));
    assert_eq!(
        relationship_in(&changed, &id)
            .unwrap()
            .fields
            .interaction_style,
        InteractionStyle::Asynchronous
    );
    // Deleting a container deletes its instance, and the relationships of both.
    let deleted = without_items(&changed, &["4".to_owned()], &[]);
    assert_eq!(
        deleted.elements,
        [("4".to_owned(), "Database".to_owned(), ModelType::Container)]
    );
    assert_eq!((deleted.relationships, deleted.implied), (2, 1));
    assert_eq!(deleted.summary(), "Deleted Database, with 1 relationship.");
    assert!(index_model(&deleted.workspace).element("7").is_none());
    assert!(index_model(&deleted.workspace).relationships().is_empty());
}

#[test]
fn deploys_moves_and_redeploys_instances() {
    let w = shop();
    let (w, _) = with_new_relationship(&w, "3", "4", None).unwrap();
    let (w, node) = with_new_deployment_node(&w, &NodePlace::Environment("Live".into())).unwrap();
    assert_eq!(
        index_model(&w).element(&node).unwrap().name,
        "Deployment Node"
    );
    let (w, instance) = with_new_instance(&w, &node, "3").unwrap();
    let index = index_model(&w);
    // It has a copy of the web container's relationship, to the database's instance.
    assert!(
        index
            .relationships()
            .iter()
            .any(|r| r.relationship.source_id == instance && r.relationship.destination_id == "7")
    );
    let moved = with_moved_deployment(&w, &instance, Some("5"));
    let entry = index_model(&moved).element(&instance).unwrap().clone();
    assert_eq!(entry.parent_id.as_deref(), Some("5"));
    let again = with_instance_of(&moved, &instance, "4");
    let entry = index_model(&again).element(&instance).unwrap().clone();
    assert_eq!(entry.instance_of.as_deref(), Some("4"));
    assert!(
        !index_model(&again)
            .relationships()
            .iter()
            .any(|r| r.relationship.source_id == instance)
    );
}

#[test]
fn names_copies_renames_and_deletes_environments() {
    let w = shop();
    assert_eq!(new_environment_name(&w), "Production");
    let copy = with_duplicated_environment(&w, "Live", &copy_environment_name(&w, "Live"));
    assert_eq!(
        super::super::views::environments_of(&copy),
        ["Live", "Live Copy"]
    );
    let renamed = with_environment_name(&copy, "Live Copy", "Test");
    assert_eq!(
        super::super::views::environments_of(&renamed),
        ["Live", "Test"]
    );
    assert_eq!(
        environment_name_problem(&renamed, "Test", "Live").as_deref(),
        Some("There’s an environment called Live already.")
    );
    let deleted = without_environment(&renamed, "Test");
    assert_eq!(
        super::super::views::environments_of(&deleted.workspace),
        ["Live"]
    );
}

#[test]
fn sets_details_keeping_built_in_tags_and_the_identifier() {
    let w = shop();
    let details = Details {
        labels: vec!["Legacy".into()],
        url: Some("https://example.com".into()),
        properties: BTreeMap::from([("Owner".to_owned(), "Team A".to_owned())]),
        perspectives: vec![],
    };
    let with = with_details(&w, "3", &details);
    let index = index_model(&with);
    assert_eq!(
        index.element("3").unwrap().tags,
        ["Element", "Container", "Legacy"]
    );
    assert_eq!(element_in(&with, "3").unwrap().details, details);
}
