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
fn the_bakery_sample_is_a_model_with_views() {
    let bakery = hiero_store::seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == "Bakery & Coffee Shop")
        .unwrap();
    assert_eq!(bakery.meta.diagram_type, DiagramTypeId::C4Model);
    let w = workspace_of(&bakery);
    let views = all_views(&w);
    assert!(views.len() > 2, "{views:?}");
    assert!(views.iter().any(|v| v.kind == ModelViewKind::Deployment));
    for view in &views {
        assert!(model_view(&w, view, NOW).is_some(), "{view:?}");
    }
}

#[test]
fn samples_of_types_with_perspectives_have_some() {
    use hiero_core::model::DiagramTypeId as T;
    let names = |elements: &[hiero_core::stored::StoredElement]| {
        let mut names: Vec<String> = elements
            .iter()
            .filter_map(|e| e.props.get("perspectives")?.as_array().cloned())
            .flatten()
            .filter_map(|p| p.get("name")?.as_str().map(str::to_owned))
            .collect();
        names.sort();
        names.dedup();
        names
    };
    // As the prototype's: these leave perspectives out, though their types have them.
    let without = [
        "Arch Hiero - MCP Capabilities",
        "AWS - Well-Architected Framework",
        "AWS - Operational Excellence",
        "AWS - Security",
        "AWS - Reliability",
        "AWS - Performance Efficiency",
        "AWS - Cost Optimization",
        "AWS - Sustainability",
    ];
    for sample in hiero_store::seed_diagrams() {
        let name = &sample.meta.name;
        if without.contains(&name.as_str()) {
            assert!(names(&sample.content.elements).is_empty(), "{name}");
            continue;
        }
        if name == "Website Example - Active - Active" {
            assert_eq!(
                names(&sample.content.elements),
                [
                    "Authentication",
                    "Authorization",
                    "Availability Requirement",
                    "Compliance",
                    "DR Pattern",
                    "Deployment Model",
                    "Encryption",
                    "Lifecycle Status",
                    "RPO",
                    "RTO"
                ]
            );
        }
        match sample.meta.diagram_type {
            T::C4Model => {
                let w = workspace_of(&sample);
                for view in all_views(&w) {
                    let drawn = model_view(&w, &view, NOW).unwrap();
                    assert!(
                        !names(&drawn.diagram.content.elements).is_empty(),
                        "{name}: {view:?}"
                    );
                }
            }
            T::C4 | T::Conceptual | T::HighLevelConceptual | T::Physical => {
                assert!(names(&sample.content.elements).len() >= 2, "{name}");
            }
            _ => assert!(names(&sample.content.elements).is_empty(), "{name}"),
        }
    }
}

#[test]
fn the_bakery_samples_views_have_its_perspectives() {
    let bakery = hiero_store::seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == "Bakery & Coffee Shop")
        .unwrap();
    let w = workspace_of(&bakery);
    let views = all_views(&w);
    // The context, containers, and components, and each deployment, whose instances have
    // what they're instances of.
    let shown: Vec<_> = views
        .iter()
        .filter(|v| v.kind != ModelViewKind::Deployment)
        .take(3)
        .chain(views.iter().filter(|v| v.kind == ModelViewKind::Deployment))
        .collect();
    assert!(shown.len() >= 5);
    for view in shown {
        let drawn = model_view(&w, view, NOW).unwrap();
        let mut names: Vec<String> = drawn
            .diagram
            .content
            .elements
            .iter()
            .filter_map(|e| e.props.get("perspectives")?.as_array().cloned())
            .flatten()
            .filter_map(|p| p.get("name")?.as_str().map(str::to_owned))
            .collect();
        names.sort();
        names.dedup();
        // Every view has the base perspectives; all but the context have the deployment
        // model too.
        let mut expected = vec![
            "Authentication",
            "Authorization",
            "Availability Requirement",
            "Compliance",
            "DR Pattern",
            "Encryption",
            "Lifecycle Status",
            "RPO",
            "RTO",
        ];
        if view.kind != ModelViewKind::Context {
            expected.push("Deployment Model");
            expected.sort_unstable();
        }
        assert_eq!(names, expected, "{view:?}");
    }
}

#[test]
fn the_bakery_samples_deployments_put_the_browser_left_and_the_traffic_manager_between() {
    let bakery = hiero_store::seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == "Bakery & Coffee Shop")
        .unwrap();
    let w = workspace_of(&bakery);
    for view in all_views(&w)
        .iter()
        .filter(|v| v.kind == ModelViewKind::Deployment)
    {
        let drawn = model_view(&w, view, NOW).unwrap();
        let elements = &drawn.diagram.content.elements;
        let all =
            |label: &str| -> Vec<_> { elements.iter().filter(|e| e.label == label).collect() };
        // Development runs on a laptop, with an emulator rather than a phone.
        if view.environment.as_deref() == Some("Development") {
            continue;
        }
        assert!(
            all("Web Browser")[0].x < all("Customer Phone")[0].x,
            "{view:?}"
        );
        if view.environment.as_deref() == Some("Production") {
            let gtm = all("Global Traffic Manager")[0];
            let proxies = all("Reverse Proxy / LB");
            assert_eq!(proxies.len(), 2);
            assert!(proxies[0].x < gtm.x && gtm.x < proxies[1].x);
            assert!(proxies.iter().all(|p| p.y == gtm.y));
            // Each data center's web front end is level with its load balancer.
            let webs = all("Static Web Front End");
            assert_eq!(webs.len(), 2);
            assert!(webs.iter().zip(&proxies).all(|(w, p)| w.y == p.y));
        }
    }
}

#[test]
fn the_bakery_sample_stages_in_one_data_center() {
    let bakery = hiero_store::seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == "Bakery & Coffee Shop")
        .unwrap();
    let w = workspace_of(&bakery);
    let views = all_views(&w);
    let deployments: Vec<_> = views
        .iter()
        .filter(|v| v.kind == ModelViewKind::Deployment)
        .collect();
    assert_eq!(deployments.len(), 3, "{views:?}");
    let staging = deployments
        .iter()
        .find(|v| v.environment.as_deref() == Some("Staging"))
        .unwrap();
    let drawn = model_view(&w, staging, NOW).unwrap();
    let elements = &drawn.diagram.content.elements;
    let count = |label: &str| elements.iter().filter(|e| e.label == label).count();
    for zone in [
        "Data Center",
        "Perimeter Zone",
        "Business Zone",
        "Restricted Zone",
    ] {
        assert_eq!(count(zone), 1, "{zone}");
    }
    for label in [
        "User Devices",
        "Customer Phone",
        "Web Browser",
        "Reverse Proxy / LB",
        "Web Server",
        "Application Server",
        "Database Cluster",
        "Payment Cloud",
        "Accounting Cloud",
    ] {
        assert!(count(label) > 0, "{label}");
    }
    assert_eq!(drawn.diagram.content.connections.len(), 8);
    let top: Vec<&str> = elements
        .iter()
        .filter(|e| e.parent_id.is_none())
        .map(|e| e.label.as_str())
        .collect();
    assert_eq!(
        top,
        [
            "User Devices",
            "Data Center",
            "Payment Cloud",
            "Accounting Cloud"
        ]
    );
}

#[test]
fn the_bakery_sample_develops_on_a_laptop_against_sandboxes() {
    let bakery = hiero_store::seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == "Bakery & Coffee Shop")
        .unwrap();
    let w = workspace_of(&bakery);
    let views = all_views(&w);
    let development = views
        .iter()
        .find(|v| v.environment.as_deref() == Some("Development"))
        .unwrap();
    let drawn = model_view(&w, development, NOW).unwrap();
    assert_eq!(drawn.diagram.meta.name, "Deployment View: Development");
    let elements = &drawn.diagram.content.elements;
    for label in [
        "Developer Laptop",
        "Web Browser",
        "Angular Dev Server",
        "Mobile Emulator",
        "Docker Compose",
        "API Container",
        "Database Container",
        "Payment Sandbox",
        "Accounting Sandbox",
    ] {
        assert!(elements.iter().any(|e| e.label == label), "{label}");
    }
    assert_eq!(drawn.diagram.content.connections.len(), 6);
    // Nothing overlaps at the top, nor in the laptop.
    let apart = |group: &[&hiero_core::stored::StoredElement]| {
        for (i, a) in group.iter().enumerate() {
            for b in &group[i + 1..] {
                let (aw, ah) = (a.width.unwrap_or(0.0), a.height.unwrap_or(0.0));
                let (bw, bh) = (b.width.unwrap_or(0.0), b.height.unwrap_or(0.0));
                assert!(
                    a.x + aw <= b.x || b.x + bw <= a.x || a.y + ah <= b.y || b.y + bh <= a.y,
                    "{} and {} overlap",
                    a.label,
                    b.label
                );
            }
        }
    };
    let top: Vec<_> = elements.iter().filter(|e| e.parent_id.is_none()).collect();
    assert_eq!(
        top.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
        ["Developer Laptop", "Payment Sandbox", "Accounting Sandbox"]
    );
    apart(&top);
    let laptop = &top[0].id;
    let inside: Vec<_> = elements
        .iter()
        .filter(|e| e.parent_id.as_ref() == Some(laptop))
        .collect();
    apart(&inside);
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
