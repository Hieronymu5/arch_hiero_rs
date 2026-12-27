//! The sample diagrams.

use super::*;

#[test]
fn samples_have_medium_lines() {
    for sample in seed_diagrams() {
        // But the physical sample, drawn thin.
        let expected = if sample.meta.name == "Website Example - Active - Active" {
            LineWeight::Thin
        } else {
            LineWeight::Medium
        };
        assert_eq!(sample.line_weight(), expected, "{}", sample.meta.name);
    }
    assert_eq!(seed_diagrams().len(), SAMPLES.len());
}

#[test]
fn samples_load_once() {
    let mut store = Store::open_in_memory().unwrap();
    assert_eq!(store.load_samples().unwrap().len(), SAMPLES.len());
    assert!(store.load_samples().unwrap().is_empty());
    let all = store.list().unwrap();
    assert_eq!(all.len(), SAMPLES.len());
    assert!(
        all.iter()
            .all(|s| s.status.saved && s.status.latest == Some(1))
    );
}

#[test]
fn the_latest_samples_are_offered_while_the_stored_ones_differ() {
    let mut store = Store::open_in_memory().unwrap();
    // Not before they've been loaded: the user may not want them.
    assert!(!store.samples_differ().unwrap());
    store.load_samples().unwrap();
    assert!(!store.samples_differ().unwrap());
    // Saved without changes, and with a diagram of the user's own beside them.
    let travel = sample("Travel Agent").meta.id;
    let record = store.get(&travel).unwrap().unwrap();
    store.save(&record.diagram, None).unwrap();
    let mut own = record.diagram.clone();
    own.meta.id = DiagramId("own".into());
    store.create(&own).unwrap();
    assert!(!store.samples_differ().unwrap());
    // Changed, or deleted.
    let mut changed = record.diagram.clone();
    changed.meta.description = Some("Mine".into());
    store.save(&changed, None).unwrap();
    assert!(store.samples_differ().unwrap());
    let order = sample("Online Order").meta.id;
    store.delete(&order).unwrap();

    let loaded = store.load_samples().unwrap();
    let mut did: Vec<(&str, bool)> = loaded
        .iter()
        .map(|i| (i.record.diagram.meta.name.as_str(), i.replaced))
        .collect();
    did.sort_unstable();
    assert_eq!(did, [("Online Order", false), ("Travel Agent", true)]);
    assert!(!store.samples_differ().unwrap());
    // The change is kept as a version, under the sample's own.
    let versions = store.list_versions(&travel).unwrap();
    assert_eq!(versions.len(), 3);
    assert!(versions[0].matches_current);
    let mine = store.get_version(&travel, 2).unwrap().unwrap();
    assert_eq!(mine.meta.description.as_deref(), Some("Mine"));
    assert!(store.get(&DiagramId("own".into())).unwrap().is_some());
}

#[test]
fn samples_already_here_move_under_the_sample_that_opens_them_now() {
    let mut store = Store::open_in_memory().unwrap();
    let samples = sample("Samples");
    let view = sample("Arch Hiero (Rust) — Application View");
    let capabilities = sample("Arch Hiero - MCP Capabilities");
    // As an earlier version had them: the capabilities under Samples, and the view, imported by
    // the user, on its own.
    store.create(&samples).unwrap();
    store
        .create_under(&capabilities, Some(&samples.meta.id))
        .unwrap();
    store.create(&view).unwrap();
    store.load_samples().unwrap();
    let all = store.list().unwrap();
    let arch_hiero = sample("Arch Hiero").meta.id;
    for id in [&view.meta.id, &capabilities.meta.id] {
        let moved = all.iter().find(|s| s.meta.id == *id).unwrap();
        assert_eq!(moved.parent.as_ref(), Some(&arch_hiero));
    }
    // Links to samples added after a replaced one are kept.
    assert!(!store.samples_differ().unwrap());
}

#[test]
fn the_arch_hiero_sample_opens_its_capabilities_and_application_views() {
    let mut store = Store::open_in_memory().unwrap();
    store.load_samples().unwrap();
    let all = store.list().unwrap();
    let arch_hiero = sample("Arch Hiero");
    let opened: Vec<(&str, DiagramId)> = arch_hiero
        .content
        .elements
        .iter()
        .filter_map(|e| {
            let id = e.props.get(SUB_DIAGRAM)?.as_str()?;
            Some((e.label.as_str(), DiagramId(id.to_owned())))
        })
        .collect();
    let labels: Vec<&str> = opened.iter().map(|(label, _)| *label).collect();
    assert_eq!(
        labels,
        [
            "MCP Capabilities",
            "Angular Application",
            "Rust Application"
        ]
    );
    for ((_, id), held) in opened.iter().zip([0, 19, 18]) {
        let diagram = all.iter().find(|s| s.meta.id == *id).unwrap();
        assert_eq!(diagram.parent.as_ref(), Some(&arch_hiero.meta.id));
        assert_eq!(store.sub_diagrams(id).unwrap().len(), held);
    }
    // No sample opens a diagram that isn't there.
    for sample in seed_diagrams() {
        let mut content = sample.content.clone();
        assert!(
            !store.drop_dead_links(&mut content).unwrap(),
            "{}",
            sample.meta.name
        );
    }
}

#[test]
fn the_samples_diagram_opens_every_sample_but_those_under_another_and_holds_them() {
    let mut store = Store::open_in_memory().unwrap();
    store.load_samples().unwrap();
    let all = store.list().unwrap();
    let samples = all.iter().find(|s| s.meta.name == "Samples").unwrap();
    assert_eq!(samples.parent, None);
    let record = store.get(&samples.meta.id).unwrap().unwrap();
    let opened: Vec<&str> = record
        .diagram
        .content
        .elements
        .iter()
        .filter_map(|e| e.props.get(SUB_DIAGRAM)?.as_str())
        .collect();
    // Those under Arch Hiero and the AWS framework are opened from there, not from Samples.
    let nested: Vec<DiagramId> = ["Arch Hiero", "AWS - Well-Architected Framework"]
        .iter()
        .flat_map(|name| store.sub_diagrams(&sample(name).meta.id).unwrap())
        .collect();
    let shown: Vec<&Summary> = all
        .iter()
        .filter(|s| s.meta.id != samples.meta.id && !nested.contains(&s.meta.id))
        .collect();
    // But Arch Hiero's ERD, which is opened from both, and stays under the Rust app's view.
    let erd = sample("Arch Hiero — Database ERD").meta.id;
    let twice: Vec<&&str> = opened
        .iter()
        .filter(|id| nested.iter().any(|n| n.0 == **id))
        .collect();
    assert_eq!(twice, [&erd.0.as_str()]);
    let erd = all.iter().find(|s| s.meta.id == erd).unwrap();
    let rust = sample("Arch Hiero (Rust) — Application View").meta.id;
    assert_eq!(erd.parent.as_ref(), Some(&rust));
    assert_eq!(opened.len(), shown.len() + 1);
    for other in shown {
        assert!(
            opened.contains(&other.meta.id.0.as_str()),
            "{}",
            other.meta.name
        );
        // Each is a sub diagram of Samples, but for the C4 diagrams below the context.
        let below_c4 = other.meta.name.starts_with("Arch Hiero - ")
            && other.meta.diagram_type == DiagramTypeId::C4
            && other.meta.name != "Arch Hiero - System Context";
        if !below_c4 {
            assert_eq!(
                other.parent.as_ref(),
                Some(&samples.meta.id),
                "{}",
                other.meta.name
            );
        }
    }
}

#[test]
fn the_aws_framework_sample_opens_a_diagram_for_each_pillar() {
    let mut store = Store::open_in_memory().unwrap();
    store.load_samples().unwrap();
    let all = store.list().unwrap();
    let framework = all
        .iter()
        .find(|s| s.meta.name == "AWS - Well-Architected Framework")
        .unwrap();
    let record = store.get(&framework.meta.id).unwrap().unwrap();
    let opened: Vec<(&str, &str)> = record
        .diagram
        .content
        .elements
        .iter()
        .filter_map(|e| Some((e.label.as_str(), e.props.get(SUB_DIAGRAM)?.as_str()?)))
        .collect();
    assert_eq!(opened.len(), 6);
    for (pillar, id) in opened {
        let diagram = all.iter().find(|s| s.meta.id.0 == id).unwrap();
        assert_eq!(diagram.meta.name, format!("AWS - {pillar}"));
        assert_eq!(diagram.parent.as_ref(), Some(&framework.meta.id));
        // Its design principles are grey blocks, set apart from the pillar's group.
        let content = store
            .get(&diagram.meta.id)
            .unwrap()
            .unwrap()
            .diagram
            .content;
        let blocks: Vec<_> = content
            .elements
            .iter()
            .filter(|e| e.kind == "block")
            .collect();
        assert!(!blocks.is_empty(), "{pillar}");
        assert!(
            blocks
                .iter()
                .all(|e| e.props.get("color").and_then(|c| c.as_str()) == Some("grey")),
            "{pillar}"
        );
    }
    // Security's identity principle opens the policy evaluation flowchart, under it.
    let security = all
        .iter()
        .find(|s| s.meta.name == "AWS - Security")
        .unwrap();
    let identity = store
        .get(&security.meta.id)
        .unwrap()
        .unwrap()
        .diagram
        .content
        .elements
        .into_iter()
        .find(|e| e.label == "Implement a strong identity foundation")
        .unwrap();
    let opened = identity.props.get(SUB_DIAGRAM).and_then(|v| v.as_str());
    let policy = all
        .iter()
        .find(|s| Some(s.meta.id.0.as_str()) == opened)
        .unwrap();
    assert_eq!(policy.meta.name, "AWS Policy Evaluation");
    assert_eq!(policy.meta.diagram_type, DiagramTypeId::Flowchart);
    assert_eq!(policy.parent.as_ref(), Some(&security.meta.id));
}

/// Each scene's name and the names of the tags it shows.
fn scenes_of(diagram: &StoredDiagram) -> Vec<(String, Vec<String>)> {
    let name = |id: &String| {
        diagram
            .tags
            .iter()
            .find(|t| t.id == *id)
            .map(|t| t.name.clone())
            .unwrap()
    };
    diagram
        .scenes
        .iter()
        .map(|s| (s.name.clone(), s.tags.iter().map(name).collect()))
        .collect()
}

fn sample(name: &str) -> StoredDiagram {
    seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == name)
        .unwrap()
}

#[test]
fn the_conceptual_sample_steps_through_its_phases_then_shows_them_all() {
    let mcp = sample("Arch Hiero - MCP Capabilities");
    let phases: Vec<String> = mcp.tags.iter().map(|t| t.name.clone()).collect();
    assert_eq!(phases, ["Phase I", "Phase II", "Phase III", "Phase IV"]);
    let mut expected: Vec<_> = phases
        .iter()
        .map(|p| (p.clone(), vec![p.clone()]))
        .collect();
    expected.push(("MCP Capabilities".into(), phases.clone()));
    assert_eq!(scenes_of(&mcp), expected);
    let tagged = |e: &StoredElement| hiero_core::tags::element_tags(e).len() == 1;
    assert!(mcp.content.elements.iter().all(tagged));
}

#[test]
fn the_online_order_and_oauth_samples_build_up_a_step_at_a_time() {
    use hiero_core::tags::{connection_tags, element_tags};
    for name in ["Online Order", "OAuth 2.0 Login"] {
        let diagram = sample(name);
        let steps: Vec<String> = diagram.tags.iter().map(|t| t.name.clone()).collect();
        // Each scene adds its step to those before it, so the last shows them all.
        let expected: Vec<_> = steps
            .iter()
            .enumerate()
            .map(|(i, step)| (step.clone(), steps[..=i].to_vec()))
            .collect();
        assert_eq!(scenes_of(&diagram), expected, "{name}");
    }
    // The flowchart's pool and lanes are in no tag, so show throughout; each step is in one.
    let order = sample("Online Order");
    for e in &order.content.elements {
        let lane = matches!(e.kind.as_str(), "pool" | "lane");
        assert_eq!(element_tags(e).len(), usize::from(!lane), "{}", e.label);
    }
    // The sequence diagram's messages are each in a tag, in time order, and its notes each
    // in one of them; its participants in none.
    let oauth = sample("OAuth 2.0 Login");
    let ids: Vec<Vec<String>> = oauth.tags.iter().map(|t| vec![t.id.clone()]).collect();
    let is_note = |c: &&hiero_core::stored::StoredConnection| {
        c.props.get("kind").and_then(|k| k.as_str()) == Some("note")
    };
    let tags: Vec<Vec<String>> = oauth
        .content
        .connections
        .iter()
        .filter(|c| !is_note(c))
        .map(connection_tags)
        .collect();
    assert_eq!(tags, ids);
    let notes: Vec<_> = oauth.content.connections.iter().filter(is_note).collect();
    assert!(notes.len() >= 3);
    assert!(notes.iter().all(|n| ids.contains(&connection_tags(n))));
    assert!(
        oauth
            .content
            .elements
            .iter()
            .all(|e| element_tags(e).is_empty())
    );
}

#[test]
fn the_travel_agent_sample_has_a_tag_scene_and_section_for_each_trip_stage() {
    use hiero_core::tags::{element_tags, hidden_element_ids, hidden_in_scene};
    let travel = seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == "Travel Agent")
        .unwrap();
    let stages = ["Explore", "Book", "Prepare", "Travel", "Feedback"];
    let tag_names: Vec<&str> = travel.tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(tag_names, stages);
    let tag_id = |name: &str| {
        travel
            .tags
            .iter()
            .find(|t| t.name == name)
            .unwrap()
            .id
            .clone()
    };
    // Each stage in the order a trip goes through them, then the whole diagram, last, which
    // viewing opens on and playing builds up to.
    let scenes: Vec<(&str, Vec<String>)> = travel
        .scenes
        .iter()
        .map(|s| (s.name.as_str(), s.tags.clone()))
        .collect();
    let mut expected: Vec<_> = stages.map(|stage| (stage, vec![tag_id(stage)])).to_vec();
    expected.push(("Travel Agent", stages.map(tag_id).to_vec()));
    assert_eq!(scenes, expected);
    // The stages head the diagram, left to right.
    let elements = &travel.content.elements;
    let mut sections: Vec<_> = elements.iter().filter(|e| e.kind == "section").collect();
    sections.sort_by(|a, b| a.x.total_cmp(&b.x));
    let labels: Vec<&str> = sections.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, stages);
    let tags: Vec<Vec<String>> = elements.iter().map(element_tags).collect();
    let shown_in = |name: &str| {
        let scene = travel.scenes.iter().find(|s| s.name == name).unwrap();
        let hidden = hidden_element_ids(
            elements.iter().zip(&tags).map(|(e, t)| {
                (
                    e.id.as_str(),
                    e.parent_id.as_ref().map(ElementId::as_str),
                    t.as_slice(),
                )
            }),
            &hidden_in_scene(&travel.tags, scene),
        );
        elements
            .iter()
            .filter(|e| !hidden.contains(e.id.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(shown_in("Travel Agent").len(), elements.len());
    // Each stage's scene shows its own header, and a traveller.
    for stage in stages {
        let shown = shown_in(stage);
        let headers: Vec<&str> = shown
            .iter()
            .filter(|e| e.kind == "section")
            .map(|e| e.label.as_str())
            .collect();
        assert_eq!(headers, [stage]);
        assert!(shown.iter().any(|e| e.kind == "actor"), "{stage}");
    }
    // Every process is in the Travel Agent application, where it's drawn.
    let app = elements.iter().find(|e| e.label == "Travel Agent").unwrap();
    let processes: Vec<_> = elements.iter().filter(|e| e.kind == "process").collect();
    assert!(!processes.is_empty());
    for process in processes {
        assert_eq!(
            process.parent_id.as_ref(),
            Some(&app.id),
            "{}",
            process.label
        );
    }
    // The Feedback stage gathers the traveller's feedback into reviews, which show in
    // that stage only.
    let feedback = |e: &&StoredElement| {
        matches!(
            (e.kind.as_str(), e.label.as_str()),
            ("process", "Feedback") | ("entity", "Reviews")
        )
    };
    for stage in stages {
        let count = shown_in(stage).into_iter().filter(feedback).count();
        assert_eq!(count, if stage == "Feedback" { 2 } else { 0 }, "{stage}");
    }
}

#[test]
fn the_c4_samples_are_a_diagram_with_sub_diagrams() {
    let mut store = Store::open_in_memory().unwrap();
    store.load_samples().unwrap();
    let named = |name: &str| {
        store
            .list()
            .unwrap()
            .into_iter()
            .find(|s| s.meta.name == name)
            .unwrap()
    };
    let context = named("Arch Hiero - System Context");
    let containers = named("Arch Hiero - Containers");
    let components = named("Arch Hiero - MCP Server Components");
    assert_eq!(context.parent, Some(named("Samples").meta.id));
    assert_eq!(containers.parent, Some(context.meta.id.clone()));
    assert_eq!(components.parent, Some(containers.meta.id.clone()));
    assert_eq!(
        store.sub_diagrams(&context.meta.id).unwrap(),
        [containers.meta.id, components.meta.id]
    );
}

#[test]
fn the_application_views_have_a_scene_for_each_action_then_one_of_it_all() {
    for app in ["Angular", "Rust"] {
        let view = sample(&format!("Arch Hiero ({app}) — Application View"));
        let (elements, arrows) = (&view.content.elements, &view.content.connections);
        let (last, actions) = view.scenes.split_last().expect("scenes");
        assert_eq!(actions.len(), arrows.len(), "{app}");
        for ((scene, tag), arrow) in actions.iter().zip(&view.tags).zip(arrows) {
            // Named after its actor's arrow, whose label may be on two lines.
            let label = arrow.props["label"].as_str().unwrap();
            let action = label.split_whitespace().collect::<Vec<_>>().join(" ");
            assert_eq!((&scene.name, &tag.name), (&action, &action), "{app}");
            assert_eq!(scene.tags, std::slice::from_ref(&tag.id), "{app}: {action}");
            // Its own actor only, with some of the modules but not all.
            let shown: Vec<_> = elements
                .iter()
                .filter(|e| {
                    let tags = hiero_core::tags::element_tags(e);
                    tags.is_empty() || tags.contains(&tag.id)
                })
                .collect();
            let actors: Vec<_> = shown.iter().filter(|e| e.kind == "actor").collect();
            assert_eq!(actors.len(), 1, "{app}: {action}");
            assert_eq!(actors[0].id, arrow.source_id, "{app}: {action}");
            assert!(shown.iter().any(|e| e.kind == "component"));
            assert!(shown.len() < elements.len(), "{app}: {action}");
        }
        assert_eq!(last.name, "Whole application", "{app}");
        let every: Vec<_> = view.tags.iter().map(|t| t.id.clone()).collect();
        assert_eq!(last.tags, every, "{app}");
    }
}
