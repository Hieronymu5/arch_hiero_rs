use hiero_core::model::{DiagramTypeId, ElementId};
use hiero_structurizr::index::{ModelType, index_model};
use hiero_structurizr::model::views::{
    ModelViewChoice, ModelViewKind, all_views, stored_view, view_key,
};
use hiero_structurizr::workspace::Vertex;
use serde_json::Map;

use super::*;
use crate::TypeOps;
use crate::structurizr_import::JSON_SCALE;
use hiero_structurizr::model::edits::relationship_in;
use hiero_structurizr::workspace::Routing as StructurizrRouting;

mod samples;

const NOW: &str = "2026-12-01T09:00:00.000Z";

#[test]
fn draws_the_starter_models_views() {
    let w = starter_workspace();
    let keys: Vec<String> = all_views(&w).iter().map(view_key).collect();
    assert_eq!(keys.len(), 3);
    let context = model_view(&w, &ModelViewChoice::context(), NOW).unwrap();
    let labels: Vec<&str> = context
        .diagram
        .content
        .elements
        .iter()
        .map(|e| e.label.as_str())
        .collect();
    assert_eq!(labels, ["User", "Software System"]);
    // The user's relationship to a component is shown, implied, to its system.
    assert_eq!(context.diagram.content.connections.len(), 1);
    assert_eq!(context.opens.len(), 1);
    let system = context
        .diagram
        .content
        .elements
        .iter()
        .find(|e| e.label == "Software System")
        .unwrap();
    assert_eq!(system.props["subDiagramId"], json!(context.opens[0].0));
    let containers = model_view(&w, &context.opens[0].1, NOW).unwrap();
    assert!(
        containers
            .diagram
            .content
            .elements
            .iter()
            .any(|e| e.kind == "boundary")
    );
}

#[test]
fn keeps_where_elements_were_put_and_places_the_rest_below() {
    let w = starter_workspace();
    let choice = ModelViewChoice::context();
    let drawn = model_view(&w, &choice, NOW).unwrap();
    let mut moved = drawn.diagram.clone();
    moved.content.elements[0].x += 400.0;
    let places = places_of(&drawn, &moved);
    let placed = hiero_structurizr::model::views::with_view_places(&w, &choice, &places);
    let again = model_view(&placed, &choice, NOW).unwrap();
    let x = |d: &StoredDiagram| {
        d.content
            .elements
            .iter()
            .find(|e| e.label == "User")
            .unwrap()
            .x
    };
    assert!(
        (x(&again.diagram) - x(&moved)).abs() < 2.0,
        "{} vs {}",
        x(&again.diagram),
        x(&moved)
    );
}

#[test]
fn keeps_a_relationships_line_on_its_view() {
    let w = starter_workspace();
    let choice = ModelViewChoice::context();
    let drawn = model_view(&w, &choice, NOW).unwrap();
    // The user's relationship to the system, curved through a corner.
    let mut after = drawn.diagram.clone();
    let props = &mut after.content.connections[0].props;
    props.insert("routing".into(), json!("curved"));
    props.insert("vertices".into(), json!([{"x": 320, "y": 180}]));
    let curved = apply_view_edit(&w, &drawn, &after).workspace;
    let stored = stored_view(&curved, &choice).unwrap();
    assert!(stored.automatic_layout.is_none());
    let line = &stored.relationships.as_ref().unwrap()[0];
    assert_eq!(line.routing, Some(StructurizrRouting::Curved));
    assert_eq!(
        line.vertices,
        Some(vec![Vertex {
            x: (320.0 / JSON_SCALE).round(),
            y: (180.0 / JSON_SCALE).round()
        }])
    );
    // Drawn again, where it was.
    let again = model_view(&curved, &choice, NOW).unwrap();
    let props = &again.diagram.content.connections[0].props;
    assert_eq!(props["routing"], json!("curved"));
    assert_eq!(props["vertices"], json!([{"x": 320.0, "y": 180.0}]));
    // And straight again, with no corners.
    let mut straight = again.diagram.clone();
    let props = &mut straight.content.connections[0].props;
    props.remove("routing");
    props.remove("vertices");
    let back = apply_view_edit(&curved, &again, &straight).workspace;
    let stored = stored_view(&back, &choice).unwrap();
    let line = &stored.relationships.as_ref().unwrap()[0];
    assert_eq!((line.routing, line.vertices.as_ref()), (None, None));
    let redrawn = model_view(&back, &choice, NOW).unwrap();
    assert!(
        !redrawn.diagram.content.connections[0]
            .props
            .contains_key("routing")
    );
}

#[test]
fn keeps_where_a_relationships_caption_was_moved_on_its_view() {
    let dsl = r#"workspace {
            model {
                a = softwareSystem "A"
                b = softwareSystem "B"
                a -> b "Calls"
            }
            views {
                systemLandscape "Land" {
                    include *
                    autoLayout
                }
                styles {
                    relationship "Relationship" {
                        position 30
                    }
                }
            }
        }"#;
    let w = parse_dsl(dsl, None, &BTreeMap::new()).unwrap().workspace;
    let choice = ModelViewChoice::context();
    let drawn = model_view(&w, &choice, NOW).unwrap();
    let caption = |d: &StoredDiagram| d.content.connections[0].props.get("labelPosition").cloned();
    // Its style's position, drawn there.
    assert_eq!(caption(&drawn.diagram), Some(json!(30)));
    // Moved to 75 on the view, which keeps laying itself out, as no corners were added.
    let mut after = drawn.diagram.clone();
    after.content.connections[0]
        .props
        .insert("labelPosition".into(), json!(75));
    let moved = apply_view_edit(&w, &drawn, &after).workspace;
    let stored = stored_view(&moved, &choice).unwrap();
    assert_eq!(
        stored.relationships.as_ref().unwrap()[0].position,
        Some(75.0)
    );
    assert!(stored.automatic_layout.is_some());
    let again = model_view(&moved, &choice, NOW).unwrap();
    assert_eq!(caption(&again.diagram), Some(json!(75)));
    // Put back on the middle, which its style doesn't, so the view says so.
    let mut middle = again.diagram.clone();
    middle.content.connections[0].props.remove("labelPosition");
    let back = apply_view_edit(&moved, &again, &middle).workspace;
    let stored = stored_view(&back, &choice).unwrap();
    assert_eq!(
        stored.relationships.as_ref().unwrap()[0].position,
        Some(50.0)
    );
    assert_eq!(
        caption(&model_view(&back, &choice, NOW).unwrap().diagram),
        None
    );
}

#[test]
fn moves_a_relationship_dragged_onto_another_element_on_its_view() {
    let dsl = r#"workspace {
            model {
                a = softwareSystem "A"
                b = softwareSystem "B"
                c = softwareSystem "C"
                a -> b "Calls" "HTTPS"
            }
            views {
                systemLandscape "Land" {
                    include *
                    autoLayout
                }
            }
        }"#;
    let w = parse_dsl(dsl, None, &BTreeMap::new()).unwrap().workspace;
    let choice = ModelViewChoice::context();
    let drawn = model_view(&w, &choice, NOW).unwrap();
    let id_of = |name: &str| {
        drawn
            .diagram
            .content
            .elements
            .iter()
            .find(|e| e.label == name)
            .unwrap()
            .id
            .clone()
    };
    let shown = drawn.diagram.content.connections[0].id.0.clone();
    let mut after = drawn.diagram.clone();
    after.content.connections[0].target_id = id_of("C");
    let edit = apply_view_edit(&w, &drawn, &after);
    assert!(edit.notices.is_empty(), "{:?}", edit.notices);
    let r = relationship_in(&edit.workspace, shown.trim_start_matches("r-")).unwrap();
    assert_eq!(r.destination_name, "C");
    assert_eq!(r.fields.description.as_deref(), Some("Calls"));
    assert_eq!(r.fields.technology.as_deref(), Some("HTTPS"));
    // Onto its own start, which can't be: the model is left as it was.
    let mut onto_itself = drawn.diagram.clone();
    onto_itself.content.connections[0].target_id = id_of("A");
    let edit = apply_view_edit(&w, &drawn, &onto_itself);
    assert_eq!(
        edit.notices,
        ["An element can’t have a relationship with itself."]
    );
    assert_eq!(edit.workspace, w);
}

#[test]
fn turns_a_views_edits_into_the_models() {
    let w = starter_workspace();
    let choice = ModelViewChoice::context();
    let drawn = model_view(&w, &choice, NOW).unwrap();
    // A person added, the system renamed, and the user deleted.
    let mut after = drawn.diagram.clone();
    let system = after
        .content
        .elements
        .iter()
        .position(|e| e.label == "Software System")
        .unwrap();
    after.content.elements[system].label = "Shop".into();
    after.content.elements.retain(|e| e.label != "User");
    after.content.connections.clear();
    let mut added = after.content.elements[0].clone();
    added.id = ElementId("new".into());
    added.kind = "person".into();
    added.label = "Clerk".into();
    added.props = Map::new();
    after.content.elements.push(added);
    let edit = apply_view_edit(&w, &drawn, &after);
    let index = index_model(&edit.workspace);
    let names: Vec<&str> = index
        .elements()
        .iter()
        .filter(|e| e.parent_id.is_none())
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(names, ["Clerk", "Shop"]);
    assert_eq!(edit.notices, ["Deleted User, with 1 relationship."]);
    assert!(edit.added.is_some());
}

#[test]
fn adds_an_instance_dropped_in_a_deployment_node() {
    use hiero_structurizr::model::edits::with_new_environment;
    let (w, _) = with_new_environment(&starter_workspace(), "Live");
    let choice = ModelViewChoice::deployment("Live");
    let drawn = model_view(&w, &choice, NOW).unwrap();
    let node = drawn
        .diagram
        .content
        .elements
        .iter()
        .find(|e| e.kind == "boundary")
        .unwrap()
        .clone();
    let mut after = drawn.diagram.clone();
    let mut instance = node.clone();
    instance.id = ElementId("new".into());
    instance.kind = "container".into();
    instance.label = "Container".into();
    instance.parent_id = Some(node.id.clone());
    instance.props = Map::new();
    after.content.elements.push(instance);
    let edit = apply_view_edit(&w, &drawn, &after);
    assert!(edit.notices.is_empty(), "{:?}", edit.notices);
    let added = edit.added.unwrap();
    let index = index_model(&edit.workspace);
    let entry = index.element(&added).unwrap();
    assert_eq!(entry.model_type, ModelType::ContainerInstance);
    // Of the model's first container, named as it is.
    let of = index
        .element(entry.instance_of.as_deref().unwrap())
        .unwrap();
    assert_eq!(of.name, "Web Application");
}

#[test]
fn snapshots_every_view_as_linked_diagrams() {
    let w = starter_workspace();
    let mut n = 0;
    let snapshot = model_snapshot(&w, "Shop", NOW, "2026-12-01", &mut || {
        n += 1;
        format!("snap-{n}")
    })
    .unwrap();
    assert_eq!(
        snapshot.diagram.meta.name,
        "System Context View: Shop (snapshot 2026-12-01)"
    );
    assert_eq!(snapshot.sub_diagrams.len(), 2);
    let system = snapshot
        .diagram
        .content
        .elements
        .iter()
        .find(|e| e.label == "Software System")
        .unwrap();
    assert_eq!(
        system.props["subDiagramId"],
        json!(snapshot.sub_diagrams[0].diagram.meta.id.0)
    );
    assert_eq!(
        snapshot.sub_diagrams[1].parent,
        snapshot.sub_diagrams[0].diagram.meta.id
    );
}

#[test]
fn an_instance_opens_the_view_of_what_its_an_instance_of() {
    let bakery = hiero_store::seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == "Bakery & Coffee Shop")
        .unwrap();
    let w = workspace_of(&bakery);
    let deployment = all_views(&w)
        .into_iter()
        .find(|v| v.kind == ModelViewKind::Deployment)
        .unwrap();
    let drawn = model_view(&w, &deployment, NOW).unwrap();
    // The Middle Tier API's instances open its component view, as the container does.
    let index = index_model(&w);
    let api = drawn
        .diagram
        .content
        .elements
        .iter()
        .find(|e| {
            drawn
                .model_id(&e.id.0)
                .and_then(|id| index.element(id))
                .and_then(|e| e.instance_of.as_deref())
                .and_then(|of| index.element(of))
                .is_some_and(|of| of.name == "Middle Tier API")
        })
        .unwrap();
    let opened = api.props["subDiagramId"].as_str().unwrap();
    let (_, choice, _) = drawn.opens.iter().find(|(k, ..)| k == opened).unwrap();
    assert_eq!(choice.kind, ModelViewKind::Component);
}

#[test]
fn imports_a_workspace_as_a_model_and_exports_it() {
    let w = starter_workspace();
    let model = workspace_to_model(&w, "shop.dsl", NOW).unwrap();
    assert_eq!(model.meta.name, "shop");
    assert_eq!(workspace_of(&model).model, w.model);
    let (zip, report) = model_structurizr_export(&w, "Shop", "2026-12-01");
    assert!(report.is_empty());
    let entries = hiero_core::file::zip_entries(&zip).unwrap();
    assert_eq!(entries.len(), 2);
    let drawio = model_drawio(&w, NOW).unwrap();
    assert_eq!(drawio.matches("<diagram ").count(), 3);
    assert!(C4_MODEL.check_fields(&model).is_ok());
}
