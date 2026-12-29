//! The prototype's own file-check fixtures (`diagram-file-fixtures` in `arch_hiero`), copied
//! into `fixtures/`: every valid file is read, and every invalid one is refused with the same
//! message, so both versions apply the same rules.

use hiero_registry::diagram_from_file;
use serde_json::Value;

fn fixture(path: &str) -> Value {
    let text = std::fs::read_to_string(format!(
        "{}/tests/fixtures/{path}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn the_prototypes_valid_files_are_read() {
    let dir = format!("{}/tests/fixtures/valid", env!("CARGO_MANIFEST_DIR"));
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert!(!names.is_empty());
    for name in names {
        let file = fixture(&format!("valid/{name}"));
        if let Err(e) = diagram_from_file(&file) {
            panic!("{name}: {}", e.0);
        }
    }
}

/// The cases that name what the Rust version doesn't have yet: none, now it has the C4 Model
/// type.
const NOT_YET: &[&str] = &[];

/// Messages that have changed since the fixtures were made, by case, as the prototype's own test
/// of them has it.
const CURRENT_MESSAGES: &[(&str, &str)] = &[(
    "element kind: on a physical diagram",
    "“Web”: “kind” must be one of: user, server, database, storage, firewall, load-balancer, gateway, network, zone, icon.",
)];

#[test]
fn the_prototypes_invalid_files_are_refused_with_its_messages() {
    let dir = format!("{}/tests/fixtures/invalid", env!("CARGO_MANIFEST_DIR"));
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert!(!names.is_empty());
    let mut total = 0;
    let mut wrong = Vec::new();
    for file_name in names {
        let cases = fixture(&format!("invalid/{file_name}"));
        for case in cases.as_array().unwrap() {
            total += 1;
            let name = case["name"].as_str().unwrap();
            if NOT_YET.contains(&name) {
                continue;
            }
            let expected = CURRENT_MESSAGES
                .iter()
                .find(|(n, _)| *n == name)
                .map_or_else(|| case["message"].as_str().unwrap(), |(_, m)| m);
            match diagram_from_file(&case["file"]) {
                Ok(_) => wrong.push(format!("{name}: accepted; expected “{expected}”")),
                Err(e) if e.0 != expected => {
                    wrong.push(format!(
                        "{name}:\n    got      {}\n    expected {expected}",
                        e.0
                    ));
                }
                Err(_) => {}
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {total}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
