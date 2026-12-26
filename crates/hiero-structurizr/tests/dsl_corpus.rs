//! Each DSL in the corpus, from Structurizr's own tests and the travel sample, read by
//! Structurizr's Java parser (6.2.4) into the JSON beside it, or refused at the line beside it.
//! Our parser must read each into the same workspace, or refuse it at the same line, as the
//! prototype's `dsl-parser.spec.ts` checks.

mod common;

use std::collections::BTreeMap;

use hiero_structurizr::dsl::{DslFile, parse_dsl};
use serde_json::Value;

/// DSLs with relationships made for a group's elements, which Java numbers in no fixed order.
const UNORDERED: [&str; 2] = ["bulk-operations", "find-elements-in-flat-group"];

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

fn files_of(case: &Value) -> BTreeMap<String, DslFile> {
    case["files"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(path, file)| {
            let file = match (file.get("text"), file.get("base64")) {
                (Some(Value::String(t)), _) => DslFile::Text(t.clone()),
                (_, Some(Value::String(b))) => DslFile::Base64(b.clone()),
                _ => DslFile::Text(String::new()),
            };
            (path.clone(), file)
        })
        .collect()
}

#[test]
fn reads_each_corpus_dsl_as_structurizr_does_or_refuses_it_at_the_same_line() {
    let mut failures: Vec<String> = Vec::new();
    let cases = corpus();
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        let dsl = case["dsl"].as_str().unwrap();
        let path = case["path"].as_str();
        let files = files_of(case);
        let result = parse_dsl(dsl, path, &files);
        if case.get("error").is_some() {
            let line = case["line"].as_u64().map(|l| l as usize);
            match result {
                Ok(_) => failures.push(format!(
                    "{name}: read, but Java refuses it at line {line:?}"
                )),
                // Java runs a script, and fails, at its last line; we refuse it at its first.
                Err(e) if !name.starts_with("script-") && e.line != line => failures.push(format!(
                    "{name}: refused at line {:?} ({e}), Java at {line:?}",
                    e.line
                )),
                Err(_) => {}
            }
            continue;
        }
        let mut workspace = match result {
            Ok(r) => r.workspace,
            Err(e) => {
                failures.push(format!("{name}: refused ({e})"));
                continue;
            }
        };
        if name == "test" {
            // Java reads an image file in a light or dark block as the view's only image: a bug.
            if let Some(views) = workspace.views.as_mut() {
                for view in views.image_views.iter_mut().flatten() {
                    view.content_light = None;
                    view.content_dark = None;
                }
            }
        }
        let unordered = UNORDERED.contains(&name);
        let ours = common::normalized(&serde_json::to_value(&workspace).unwrap(), "", unordered);
        let theirs = common::normalized(&case["json"], "", unordered);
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
                    .skip(first.saturating_sub(4))
                    .take(9)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            failures.push(format!(
                "{name}: differs at line {first}\n--- ours\n{}\n--- Java\n{}",
                around(&a),
                around(&b)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}

#[test]
fn says_where_the_problem_is() {
    let error = parse_dsl(
        "workspace {\n  model {\n    a -> b\n  }\n}",
        None,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "The source element \"a\" does not exist at line 3"
    );
}

#[test]
fn warns_that_documentation_is_left_out() {
    let result = parse_dsl("workspace {\n  !docs docs\n}", None, &BTreeMap::new()).unwrap();
    assert_eq!(
        result.warnings,
        ["Documentation and decision records aren’t imported."]
    );
}
