//! Each workspace Structurizr's Java parser made from the corpus, written as DSL and read
//! back, must hold the same: the same elements, relationships, views and what each shows, and
//! styles, as the prototype's `dsl-writer.spec.ts` checks.

mod common;

use std::collections::BTreeMap;

use hiero_structurizr::dsl::{parse_dsl, quote, write_dsl};
use hiero_structurizr::{Workspace, read_workspace_json};
use serde_json::{Value, json};

fn corpus() -> Vec<Value> {
    let dir = format!("{}/tests/fixtures/dsl-corpus", env!("CARGO_MANIFEST_DIR"));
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

fn workspace_of(json: &Value) -> Workspace {
    read_workspace_json(&json.to_string()).unwrap().workspace
}

/// Image views aren't written, and a dynamic step's link and properties can't be.
fn writable(workspace: &Value) -> Value {
    let mut w = workspace.clone();
    if let Some(views) = w.get_mut("views").and_then(Value::as_object_mut) {
        views.insert("imageViews".into(), json!([]));
        for view in views
            .get_mut("dynamicViews")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            for step in view
                .get_mut("relationships")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(step) = step.as_object_mut() {
                    step.remove("url");
                    step.remove("properties");
                }
            }
        }
    }
    w
}

#[test]
fn writes_each_corpus_workspace_as_dsl_that_reads_back_the_same() {
    let mut failures = Vec::new();
    for case in corpus().iter().filter(|c| c.get("json").is_some()) {
        let name = case["name"].as_str().unwrap();
        let workspace = workspace_of(&case["json"]);
        let written = write_dsl(&workspace);
        let read = match parse_dsl(&written.dsl, None, &BTreeMap::new()) {
            Ok(r) => r.workspace,
            Err(e) => {
                failures.push(format!("{name}: the DSL written can't be read: {e}"));
                continue;
            }
        };
        let ours = common::semantic(&serde_json::to_value(&read).unwrap());
        let theirs = common::semantic(&writable(&serde_json::to_value(&workspace).unwrap()));
        if ours != theirs {
            let (a, b) = (
                serde_json::to_string_pretty(&ours).unwrap(),
                serde_json::to_string_pretty(&theirs).unwrap(),
            );
            let first = a
                .lines()
                .zip(b.lines())
                .position(|(x, y)| x != y)
                .unwrap_or(0);
            let around = |s: &str| {
                s.lines()
                    .skip(first.saturating_sub(5))
                    .take(11)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            failures.push(format!(
                "{name}: differs\n--- read back\n{}\n--- workspace\n{}",
                around(&a),
                around(&b)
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
fn says_what_it_leaves_out() {
    let test = corpus().into_iter().find(|c| c["name"] == "test").unwrap();
    assert_eq!(
        write_dsl(&workspace_of(&test["json"])).warnings,
        [
            "Image views aren’t written to the DSL; the workspace’s JSON keeps them.",
            "Links and properties on dynamic views’ steps aren’t written."
        ]
    );
}

#[test]
fn writes_a_small_workspace_readably() {
    let workspace = workspace_of(&json!({
        "name": "Shop",
        "model": {
            "people": [{"id": "1", "name": "Customer", "tags": "Element,Person",
                "relationships": [{"id": "3", "sourceId": "1", "destinationId": "2", "description": "Buys from"}]}],
            "softwareSystems": [{"id": "2", "name": "Shop", "description": "Sells \"things\"",
                "tags": "Element,Software System,External"}]
        },
        "views": {"systemLandscapeViews": [
            {"key": "Landscape", "elements": [{"id": "1"}, {"id": "2"}], "relationships": [{"id": "3"}]}
        ]}
    }));
    assert_eq!(
        write_dsl(&workspace).dsl,
        r#"workspace "Shop" {
    !impliedRelationships false

    model {
        customer = person "Customer"
        shop = softwareSystem "Shop" "Sells \"things\"" "External"

        customer -> shop "Buys from"
    }

    views {
        systemLandscape Landscape {
            include customer shop
        }
    }
}
"#
    );
}

#[test]
fn quotes_text_with_quotes_and_line_breaks_escaped() {
    assert_eq!(quote("Say \"hi\"\nthen go"), r#""Say \"hi\"\nthen go""#);
}

#[test]
fn leaves_out_relationships_structurizr_doesnt_allow_between_instances() {
    let workspace = workspace_of(&json!({
        "name": "Shop",
        "model": {
            "softwareSystems": [{"id": "1", "name": "Shop", "containers": [
                {"id": "2", "name": "Web"}, {"id": "3", "name": "Database"}
            ]}],
            "deploymentNodes": [{"id": "4", "name": "Server", "environment": "Live", "containerInstances": [
                {"id": "5", "containerId": "2", "instanceId": 1, "environment": "Live",
                    "relationships": [{"id": "7", "sourceId": "5", "destinationId": "6", "description": "Bad"}]},
                {"id": "6", "containerId": "3", "instanceId": 1, "environment": "Live"}
            ]}]
        }
    }));
    let written = write_dsl(&workspace);
    assert_eq!(
        written.warnings,
        [
            "Explicit relationships that Structurizr doesn’t allow in a deployment environment (such as directly between deployed instances) were left out of the DSL."
        ]
    );
    assert!(!written.dsl.contains("->"));
    assert!(parse_dsl(&written.dsl, None, &BTreeMap::new()).is_ok());
}
