//! The sample models and what their views show.

use super::*;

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
        "Arch Hiero",
    ];
    for sample in hiero_store::seed_diagrams() {
        let name = &sample.meta.name;
        if without.contains(&name.as_str()) || name.ends_with("— Entity View") {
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
