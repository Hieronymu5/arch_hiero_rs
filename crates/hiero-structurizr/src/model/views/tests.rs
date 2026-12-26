use super::*;

fn workspace(json: Value) -> Workspace {
    serde_json::from_value(json).unwrap()
}

fn shop() -> Workspace {
    workspace(json!({
        "name": "Shop",
        "model": {
            "people": [{"id": "1", "name": "User", "relationships": [
                {"id": "10", "sourceId": "1", "destinationId": "4", "description": "Uses"}]}],
            "softwareSystems": [
                {"id": "2", "name": "Shop", "containers": [
                    {"id": "3", "name": "Web", "technology": "Angular", "components": [
                        {"id": "4", "name": "UI"}]},
                    {"id": "5", "name": "Database"}]},
                {"id": "6", "name": "Mail"}],
            "deploymentNodes": [{"id": "7", "name": "Cloud", "environment": "Live",
                "containerInstances": [{"id": "8", "containerId": "3", "instanceId": 1}]}],
        },
    }))
}

#[test]
fn offers_the_views_of_whats_chosen_in_order() {
    let w = shop();
    let keys = |views: Vec<ModelViewChoice>| views.iter().map(view_key).collect::<Vec<_>>();
    assert_eq!(keys(views_for(&w, None)), ["context"]);
    assert_eq!(
        keys(views_for(&w, Some("4"))),
        ["context", "container-2", "component-3"]
    );
    assert_eq!(keys(views_for(&w, Some("6"))), ["context"]);
    assert_eq!(
        keys(all_views(&w)),
        ["context", "container-2", "component-3", "deployment-Live"]
    );
    assert_eq!(
        view_name(&w, &ModelViewChoice::of(ModelViewKind::Component, "3")),
        "Component View: Shop - Web"
    );
    assert_eq!(
        choice_of_key("component-3"),
        Some(ModelViewChoice::of(ModelViewKind::Component, "3"))
    );
    assert_eq!(
        choice_of_key("deployment-Live"),
        Some(ModelViewChoice::deployment("Live"))
    );
    assert!(views_for(&Workspace::default(), None).is_empty());
}

#[test]
fn trees_hold_the_model_and_its_deployment() {
    let w = shop();
    let tree = model_tree(&w);
    let names: Vec<&str> = tree.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["User", "Shop", "Mail"]);
    assert_eq!(tree[1].children[0].children[0].name, "UI");
    let deployment = deployment_tree(&w);
    assert_eq!(deployment[0].id, "environment:Live");
    assert_eq!(deployment[0].children[0].children[0].name, "Web");
    assert_eq!(
        deployment[0].children[0].children[0].technology.as_deref(),
        Some("Angular")
    );
}

#[test]
fn implies_relationships_up_to_systems_and_onto_instances() {
    let w = shop();
    let full = with_implied_relationships(&w);
    let index = index_model(&full);
    let pairs: Vec<(String, String)> = index
        .relationships()
        .iter()
        .map(|r| {
            (
                r.relationship.source_id.clone(),
                r.relationship.destination_id.clone(),
            )
        })
        .collect();
    assert_eq!(
        pairs,
        [
            ("1".into(), "4".into()),
            ("1".into(), "3".into()),
            ("1".into(), "2".into())
        ]
    );
    let implied = &index.relationships()[1].relationship;
    assert_eq!(implied.linked_relationship_id.as_deref(), Some("10"));
    assert_eq!(implied.description.as_deref(), Some("Uses"));
    assert_eq!(
        relationship_between(&w, &implied.item.id).as_deref(),
        Some("10")
    );
    // Implying again adds nothing.
    assert_eq!(with_implied_relationships(&full), full);
}

#[test]
fn keeps_places_in_the_workspaces_own_view() {
    let w = shop();
    let choice = ModelViewChoice::of(ModelViewKind::Container, "2");
    let placed = with_view_places(
        &w,
        &choice,
        &[("3".into(), 10.0, 20.0), ("1".into(), 0.0, 0.0)],
    );
    let view = stored_view(&placed, &choice).unwrap();
    assert_eq!(view.view.key, "Containers-Shop");
    assert_eq!(view.elements.as_ref().unwrap()[0].x, Some(10.0));
    // The user's relationship to the web container, implied, isn't the model's own.
    assert_eq!(view.relationships.as_ref().unwrap().len(), 0);
    assert_eq!(
        with_view_places(
            &placed,
            &choice,
            &[("3".into(), 10.0, 20.0), ("1".into(), 0.0, 0.0)]
        ),
        placed
    );
    assert_eq!(new_view_key(&placed, &choice), "Containers-Shop-2");
}

#[test]
fn hides_elements_from_deployment_and_shows_them_again() {
    let w = shop();
    let hidden = with_hidden_in_deployment(&w, "Live", Some("8"), None);
    assert_eq!(hidden_in_deployment(&hidden, "Live").0, ["8"]);
    let index = index_model(&hidden);
    let choice = ModelViewChoice::deployment("Live");
    assert_eq!(
        shown_elements(&index, stored_view(&hidden, &choice), &choice).unwrap(),
        ["7"]
    );
    let shown = with_all_shown_in_deployment(&hidden, "Live");
    assert!(hidden_in_deployment(&shown, "Live").0.is_empty());
}
