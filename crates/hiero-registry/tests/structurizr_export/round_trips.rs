//! Structurizr's own workspaces, imported and exported again.

use super::*;

fn corpus() -> Vec<Value> {
    let dir = format!(
        "{}/../hiero-structurizr/tests/fixtures/dsl-corpus",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    paths
        .into_iter()
        .map(|p| serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap())
        .collect()
}

fn all(files: &DiagramFile) -> Vec<&StoredDiagram> {
    std::iter::once(&files.diagram)
        .chain(files.sub_diagrams.iter().map(|s| &s.diagram))
        .collect()
}

/// What a set of diagrams draws: each diagram's elements and arrows, by their names.
fn drawn(files: &DiagramFile) -> Vec<Value> {
    let mut diagrams = all(files);
    diagrams.sort_by(|a, b| a.meta.name.cmp(&b.meta.name));
    diagrams
        .into_iter()
        .map(|d| {
            let elements: Vec<Value> = d.content.elements.iter().map(hiero_core::stored::StoredElement::to_json).collect();
            let label = |id: &Value| {
                elements
                    .iter()
                    .find(|e| e["id"] == *id)
                    .and_then(|e| e["label"].as_str())
                    .unwrap_or_default()
                    .to_owned()
            };
            let s = |e: &Value, k: &str| e[k].as_str().unwrap_or_default().to_owned();
            let mut shown: Vec<String> = elements
                .iter()
                .map(|e| {
                    format!(
                        "{}:{}<{}[{}]#{}~{}",
                        s(e, "kind"),
                        s(e, "label"),
                        if e["parentId"].is_null() { String::new() } else { label(&e["parentId"]) },
                        s(e, "typeName"),
                        s(e, "color"),
                        s(e, "containerType")
                    )
                })
                .collect();
            shown.sort();
            let mut arrows: Vec<String> = d
                .content
                .connections
                .iter()
                .map(|c| {
                    let c = c.to_json();
                    let text = c["description"].as_str().or_else(|| c["label"].as_str()).unwrap_or_default();
                    format!("{}->{}:{text}", label(&c["sourceId"]), label(&c["targetId"]))
                })
                .collect();
            arrows.sort();
            json!({
                "name": d.meta.name,
                "type": format!("{}/{}", d.meta.diagram_type.as_str(), d.subtype.clone().unwrap_or_default()),
                "elements": shown,
                "arrows": arrows,
            })
        })
        .collect()
}

#[test]
fn gives_imported_workspaces_diagrams_back_as_they_were() {
    let mut failures = Vec::new();
    for case in corpus().iter().filter(|c| c.get("json").is_some()) {
        let name = case["name"].as_str().unwrap();
        let workspace = read_workspace_json(&case["json"].to_string())
            .unwrap()
            .workspace;
        // Nothing in it to import.
        let Some(first) = import(&workspace, false) else {
            continue;
        };
        let Some(second) = import(&exported(&first), false) else {
            failures.push(format!("{name}: nothing to import after exporting"));
            continue;
        };
        let (a, b) = (drawn(&second), drawn(&first));
        if a != b {
            let (x, y) = (
                serde_json::to_string_pretty(&a).unwrap(),
                serde_json::to_string_pretty(&b).unwrap(),
            );
            let at = x
                .lines()
                .zip(y.lines())
                .position(|(p, q)| p != q)
                .unwrap_or(0);
            let around = |s: &str| {
                s.lines()
                    .skip(at.saturating_sub(4))
                    .take(9)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            failures.push(format!(
                "{name}:\n--- again\n{}\n--- first\n{}",
                around(&x),
                around(&y)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn keeps_where_elements_are_in_the_workspaces_json() {
    let case = corpus()
        .into_iter()
        .find(|c| c["name"] == "big-bank-plc")
        .unwrap();
    let workspace = read_workspace_json(&case["json"].to_string())
        .unwrap()
        .workspace;
    let first = import(&workspace, false).unwrap();
    let second = import(&diagrams_to_workspace(&first, false).workspace, true).unwrap();
    let places = |files: &DiagramFile| {
        let d = &files
            .sub_diagrams
            .iter()
            .find(|s| s.diagram.meta.name == "Container View: Internet Banking System")
            .unwrap()
            .diagram;
        let (x0, y0) = (d.content.elements[0].x, d.content.elements[0].y);
        d.content
            .elements
            .iter()
            .map(|e| {
                format!(
                    "{} {},{}",
                    e.label,
                    ((e.x - x0) / 20.0).round(),
                    ((e.y - y0) / 20.0).round()
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(places(&second), places(&first));
}
