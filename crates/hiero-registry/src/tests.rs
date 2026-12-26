use super::*;

#[test]
fn every_type_has_an_entry() {
    for t in types() {
        assert_eq!(ops(t.id()).id(), t.id());
        // A C4 model's elements are in its workspace, not a palette.
        assert_eq!(t.palette().is_empty(), t.id().keeps_workspace());
    }
    assert_eq!(ops(DiagramTypeId::Physical).new_content().elements.len(), 5);
    assert!(
        ops(DiagramTypeId::Conceptual)
            .new_content()
            .elements
            .is_empty()
    );
    assert_eq!(ops(DiagramTypeId::Conceptual).default_colors().len(), 9);
    for t in DiagramTypeId::ALL {
        assert_eq!(
            new_diagram(t, "New", None).line_weight(),
            LineWeight::Medium
        );
    }
    assert_eq!(ops(DiagramTypeId::Physical).color_fields().len(), 12);
    assert!(
        ops(DiagramTypeId::DeployedComponent)
            .color_fields()
            .is_empty()
    );
}

#[test]
fn seeds_draw_as_svg() {
    if let Ok(diagram) = hiero_core::file::diagram_from_json(&serde_json::json!({
        "id": "d", "name": "T", "type": "conceptual",
        "elements": [{"id": "a", "kind": "domain", "label": "Sales", "x": 40, "y": 40}]
    })) {
        let svg = ops(diagram.meta.diagram_type)
            .to_svg(&diagram, None)
            .unwrap();
        assert!(svg.contains(">Sales</text>"));
    }
}

#[test]
fn exports_draw_with_the_diagrams_line_weight() {
    let diagram = hiero_core::file::diagram_from_json(&serde_json::json!({
        "id": "d", "name": "T", "type": "conceptual", "lineWeight": "thin",
        "elements": [{"id": "a", "kind": "domain", "label": "Sales", "x": 40, "y": 40}]
    }))
    .unwrap();
    let ops = ops(diagram.meta.diagram_type);
    let border = hiero_core::color::border_for("#f5f5f5");
    assert!(ops.to_svg(&diagram, None).unwrap().contains(&format!(
        r##"fill="#f5f5f5" stroke="{border}" stroke-width="1""##
    )));
    assert!(
        ops.to_drawio(&diagram, None)
            .unwrap()
            .contains("strokeWidth=1;")
    );
}

#[test]
fn drawio_exports_add_the_diagrams_elements_open_as_linked_pages() {
    let file = |id: &str, name: &str, opens: Option<&str>| {
        let mut element = serde_json::json!(
            {"id": "a", "kind": "domain", "label": "Sales", "x": 40, "y": 40}
        );
        if let Some(opens) = opens {
            element["subDiagramId"] = opens.into();
        }
        hiero_core::file::diagram_from_json(&serde_json::json!({
            "id": id, "name": name, "type": "conceptual", "elements": [element]
        }))
        .unwrap()
    };
    let top = file("d1", "Top", Some("d2"));
    let detail = file("d2", "Detail", Some("d1"));
    let xml = drawio_with_sub_diagrams(&top, None, &[], |id| {
        (id.as_str() == "d2").then(|| (detail.clone(), None))
    })
    .unwrap();
    assert!(xml.contains(r#"<diagram id="archhiero-diagram" name="Top">"#));
    assert!(xml.contains(r#"<diagram id="d2" name="Detail">"#));
    assert!(xml.contains(r#"link="data:page/id,d2""#));
    // The detail links back to the first page, which isn't added again.
    assert!(xml.contains(r#"link="data:page/id,archhiero-diagram""#));
    assert_eq!(xml.matches("<diagram ").count(), 2);
    // A sub diagram that can't be drawn is left out, with no link to it.
    let mut broken = file("d4", "Broken", None);
    broken.content.elements[0].kind = "spaceship".into();
    let top = file("d5", "Top", Some("d4"));
    assert_eq!(
        drawio_with_sub_diagrams(&top, None, &[], |_| Some((broken.clone(), None))).unwrap(),
        ops(DiagramTypeId::Conceptual)
            .to_drawio(&top, None)
            .unwrap()
    );
    // Without sub diagrams, it's the diagram's own file.
    let alone = file("d3", "Alone", Some("missing"));
    assert_eq!(
        drawio_with_sub_diagrams(&alone, None, &[], |_| None).unwrap(),
        ops(DiagramTypeId::Conceptual)
            .to_drawio(&alone, None)
            .unwrap()
    );
    // A sub diagram no element opens any more comes after the linked ones.
    let loose = file("d6", "Loose", None);
    let top = file("d1", "Top", Some("d2"));
    let subs = [DiagramId("d6".into()), DiagramId("d2".into())];
    let stamp = |version: &str| Stamp {
        generated: "4 Nov 2026".into(),
        version: version.into(),
    };
    let xml = drawio_with_sub_diagrams(&top, Some(&stamp("Version 2")), &subs, |id| {
        match id.as_str() {
            "d2" => Some((detail.clone(), Some(stamp("Version 7")))),
            "d6" => Some((loose.clone(), None)),
            _ => None,
        }
    })
    .unwrap();
    let (d2, d6) = (xml.find(r#"name="Detail""#), xml.find(r#"name="Loose""#));
    assert!(d2.unwrap() < d6.unwrap());
    assert_eq!(xml.matches("<diagram ").count(), 3);
    // Each conceptual page given a stamp has its own legend, with its own version.
    assert_eq!(xml.matches(r#"value="Legend""#).count(), 2);
    assert!(xml.contains(r#"value="Version 2""#) && xml.contains(r#"value="Version 7""#));
}

#[test]
fn svg_exports_of_conceptual_diagrams_have_a_legend_given_a_stamp() {
    let diagram = |kind: &str, type_name: &str| {
        hiero_core::file::diagram_from_json(&serde_json::json!({
            "id": "d1", "name": "Sales", "type": type_name,
            "elements": [{"id": "a", "kind": kind, "label": "Sales", "x": 40, "y": 40}]
        }))
        .unwrap()
    };
    let stamp = Stamp {
        generated: "4 Nov 2026".into(),
        version: "Draft after version 2".into(),
    };
    let conceptual = diagram("domain", "conceptual");
    let t = ops(DiagramTypeId::Conceptual);
    let plain = t.to_svg(&conceptual, None).unwrap();
    assert!(!plain.contains(">Legend</text>"));
    let svg = t.to_svg(&conceptual, Some(&stamp)).unwrap();
    for text in [
        "Legend",
        "Automated",
        "Manual",
        "Domain",
        "Application",
        "Component",
        "Interface",
        "Entity",
        "Process",
        "Generated 4 Nov 2026",
        "Draft after version 2",
    ] {
        assert!(svg.contains(&format!(">{text}</text>")), "{text}");
    }
    // Both lines end in an arrowhead; the manual one is dashed as the diagram's are.
    assert_eq!(svg.matches(r#"marker-end="url(#arrowhead)""#).count(), 2);
    assert_eq!(svg.matches(r#"stroke-dasharray="8 4""#).count(), 1);
    // The image grows to hold it, to the right of the drawing, and as tall as it.
    let size = |svg: &str, key: &str| -> f64 {
        let at = svg.find(&format!(r#"{key}=""#)).unwrap() + key.len() + 2;
        svg[at..].split('"').next().unwrap().parse().unwrap()
    };
    assert!(size(&svg, "width") >= size(&plain, "width") + 40.0 + 260.0);
    assert!(size(&svg, "height") > 180.0);
    // Other types have none.
    let physical = diagram("firewall", "physical");
    let svg = ops(DiagramTypeId::Physical)
        .to_svg(&physical, Some(&stamp))
        .unwrap();
    assert!(!svg.contains(">Legend</text>"));
}

#[test]
fn zips_hold_sub_diagrams_under_their_parents() {
    use hiero_core::file::{
        SubDiagram, diagram_to_zip, diagram_with_sub_diagrams_to_zip, read_zip_json,
    };
    let file = |id: &str, name: &str| {
        hiero_core::file::diagram_from_json(&serde_json::json!({
            "id": id, "name": name, "type": "conceptual", "lineWeight": "medium",
            "elements": [{"id": "a", "kind": "domain", "label": "Sales", "x": 40, "y": 40}]
        }))
        .unwrap()
    };
    let sub = |id: &str, name: &str, parent: &str| SubDiagram {
        parent: DiagramId(parent.into()),
        diagram: file(id, name),
    };
    let top = file("d1", "Top");
    let subs = vec![sub("d2", "Detail", "d1"), sub("d3", "Deeper", "d2")];
    let zip = diagram_with_sub_diagrams_to_zip(&top, &subs);
    let read = read_diagram_files(&zip).unwrap();
    assert_eq!(read.diagram, top);
    assert_eq!(read.sub_diagrams, subs);
    // The prototype reads only diagram.json, which is as it was.
    assert_eq!(
        read_zip_json(&zip).unwrap(),
        read_zip_json(&diagram_to_zip(&top)).unwrap()
    );
    // A sub diagram must come after its parent.
    let wrong = vec![sub("d3", "Deeper", "d2"), sub("d2", "Detail", "d1")];
    assert_eq!(
        read_diagram_files(&diagram_with_sub_diagrams_to_zip(&top, &wrong))
            .unwrap_err()
            .0,
        "The sub diagram “Deeper”: It isn’t under the diagram or another of its sub diagrams."
    );
    let twice = vec![sub("d1", "Again", "d1")];
    assert_eq!(
        read_diagram_files(&diagram_with_sub_diagrams_to_zip(&top, &twice))
            .unwrap_err()
            .0,
        "The sub diagram “Again”: The id d1 is used twice."
    );
}

#[test]
fn diagrams_added_for_c4_systems_and_containers_start_with_a_boundary() {
    let element = |json: Value| hiero_core::stored::StoredElement::from_json(&json).unwrap();
    let c4 = ops(DiagramTypeId::C4);
    let system = element(serde_json::json!({
        "id": "s", "kind": "system", "label": "Banking", "x": 0, "y": 0, "parentId": "b"
    }));
    let start = c4.sub_diagram_start(&system).unwrap();
    assert_eq!(start.subtype, "container");
    let [boundary] = start.content.elements.as_slice() else {
        panic!("{start:?}");
    };
    assert_eq!(
        (boundary.kind.as_str(), boundary.label.as_str()),
        ("boundary", "Banking")
    );
    assert!(boundary.props.get("boundaryType").is_none());
    let container = element(serde_json::json!({
        "id": "c", "kind": "container", "label": "API", "x": 0, "y": 0,
        "containerType": "service"
    }));
    let start = c4.sub_diagram_start(&container).unwrap();
    assert_eq!(start.subtype, "component");
    assert_eq!(start.content.elements[0].label, "API");
    assert_eq!(
        start.content.elements[0].props.get("boundaryType"),
        Some(&serde_json::json!("container"))
    );
    // It's valid content for a C4 diagram.
    c4.validate(&start.content).unwrap();
    // People, and other types' elements, start as any new diagram does.
    let person = element(serde_json::json!({
        "id": "p", "kind": "person", "label": "User", "x": 0, "y": 0
    }));
    assert!(c4.sub_diagram_start(&person).is_none());
    let actor = element(serde_json::json!({
        "id": "a", "kind": "actor", "label": "User", "x": 0, "y": 0
    }));
    assert!(
        ops(DiagramTypeId::Conceptual)
            .sub_diagram_start(&actor)
            .is_none()
    );
}

#[test]
fn validation_rejects_unknown_kinds() {
    let content = StoredContent {
        elements: vec![
            hiero_core::stored::StoredElement::from_json(&serde_json::json!({
                "id": "a", "kind": "spaceship", "label": "X", "x": 0, "y": 0
            }))
            .unwrap(),
        ],
        connections: vec![],
    };
    assert!(ops(DiagramTypeId::Conceptual).validate(&content).is_err());
}
