//! Tags and scenes.

use super::*;

/// The conceptual file with two tags, the bot in both and the CRM in one, and a scene.
fn tagged() -> Value {
    let mut file = conceptual();
    let d = at(&mut file, D);
    d.insert(
        "tags".into(),
        json!([{"id": "happy", "name": "Happy path"}, {"id": "stock", "name": "Out of stock"}]),
    );
    d.insert(
        "scenes".into(),
        json!([{"id": "s1", "name": "First", "tags": ["happy"]}]),
    );
    at(&mut file, "/diagram/elements/0").insert("tags".into(), json!(["happy", "stock"]));
    at(&mut file, "/diagram/elements/2").insert("tags".into(), json!(["happy"]));
    file
}

#[test]
fn tags_and_scenes() {
    let diagram = diagram_from_file(&tagged()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(diagram.tags.len(), 2);
    assert_eq!(diagram.scenes[0].tags, ["happy"]);
    assert_eq!(
        read_diagram_file(&diagram_to_zip(&diagram)).unwrap(),
        diagram
    );

    let left_out = "must be left out when it’s empty or the default.";
    assert_eq!(
        refused(tagged(), set(D, "tags", json!([]))),
        format!("The diagram: “tags” {left_out}")
    );
    assert_eq!(
        refused(tagged(), set("/diagram/elements/2", "tags", json!([]))),
        format!("“CRM”: “tags” {left_out}")
    );
    let named = |name: Value| {
        set(
            D,
            "tags",
            json!([{"id": "happy", "name": "Happy path"}, {"id": "stock", "name": name}]),
        )
    };
    assert_eq!(
        refused(tagged(), named(json!("HAPPY PATH"))),
        "The diagram: There’s already a tag called HAPPY PATH."
    );
    assert_eq!(
        refused(tagged(), named(json!(" "))),
        "The diagram: The tag “ ”: Enter a name."
    );
    assert_eq!(
        refused(tagged(), named(json!("x".repeat(41)))),
        format!(
            "The diagram: The tag “{}”: A tag's name must be 40 characters or fewer.",
            "x".repeat(41)
        )
    );
    assert_eq!(
        refused(
            tagged(),
            set(
                D,
                "tags",
                json!([{"id": "happy", "name": "A"}, {"id": "happy", "name": "B"}])
            )
        ),
        "The diagram: The tag id happy is used twice."
    );
    assert_eq!(
        refused(
            tagged(),
            set(
                D,
                "tags",
                json!([{"id": "happy", "name": "Happy path", "colour": "red"}])
            )
        ),
        "The diagram: The tag “Happy path”: “colour” isn’t a field a tag has."
    );
    assert_eq!(
        refused(
            tagged(),
            set("/diagram/elements/2", "tags", json!(["gone"]))
        ),
        "“CRM”: The tag gone isn’t one of the diagram’s."
    );
    assert_eq!(
        refused(
            tagged(),
            set("/diagram/elements/2", "tags", json!(["happy", "happy"]))
        ),
        "“CRM”: “tags” must name each tag once."
    );
    assert_eq!(
        refused(tagged(), set("/diagram/elements/2", "tags", json!("happy"))),
        "“CRM”: “tags” must be a list."
    );
    let scene = |value: Value| set(D, "scenes", json!([value]));
    assert_eq!(
        refused(
            tagged(),
            scene(json!({"id": "s1", "name": "First", "tags": []}))
        ),
        "The diagram: The scene “First”: A scene must show at least one tag."
    );
    assert_eq!(
        refused(
            tagged(),
            scene(json!({"id": "s1", "name": "First", "tags": ["gone"]}))
        ),
        "The diagram: The scene “First”: The tag gone isn’t one of the diagram’s."
    );
    assert_eq!(
        refused(
            tagged(),
            set(
                D,
                "scenes",
                json!([{"id": "a", "name": "One", "tags": ["happy"]},
                       {"id": "b", "name": "one", "tags": ["stock"]}])
            )
        ),
        "The diagram: The scene “one”: There's already a scene called one."
    );
}

/// A sequence diagram whose tags hold its messages.
fn sequence_tagged() -> Value {
    file(json!({
        "id": "55555555-5555-4555-8555-555555555555",
        "name": "Sign in",
        "type": "sequence",
        "createdAt": "2026-10-01T09:00:00.000Z",
        "updatedAt": "2026-10-02T09:00:00.000Z",
        "tags": [{"id": "one", "name": "Step 1"}, {"id": "two", "name": "Step 2"}],
        "scenes": [{"id": "s1", "name": "Step 1", "tags": ["one"]}],
        "elements": [
            {"id": "user", "kind": "actor", "label": "User", "x": 40, "y": 40},
            {"id": "app", "kind": "application", "label": "App", "x": 300, "y": 40}
        ],
        "connections": [
            {"id": "m1", "sourceId": "user", "targetId": "app", "label": "Sign in", "tags": ["one"]},
            {"id": "m2", "sourceId": "app", "targetId": "user", "kind": "return", "tags": ["one", "two"]}
        ]
    }))
}

#[test]
fn a_sequence_diagrams_tags_hold_its_messages() {
    let diagram = diagram_from_file(&sequence_tagged()).unwrap_or_else(|e| panic!("{e}"));
    let back = read_diagram_file(&diagram_to_zip(&diagram)).unwrap();
    assert_eq!(back, diagram);
    assert_eq!(
        refused(
            sequence_tagged(),
            set("/diagram/elements/0", "tags", json!(["one"]))
        ),
        "“User”: A sequence diagram’s participants aren’t in tags: its messages are."
    );
    assert_eq!(
        refused(
            sequence_tagged(),
            set("/diagram/connections/0", "tags", json!(["gone"]))
        ),
        "The message m1: The tag gone isn’t one of the diagram’s."
    );
    assert!(
        refused(
            sequence_tagged(),
            set("/diagram/connections/0", "tags", json!([]))
        )
        .ends_with("“tags” must be left out when it’s empty or the default.")
    );
    // Only a sequence diagram's arrows are in tags.
    let mut tagged_arrow = tagged();
    let arrow = at(&mut tagged_arrow, "/diagram/connections/0");
    arrow.insert("tags".into(), json!(["happy"]));
    assert!(
        diagram_from_file(&tagged_arrow)
            .unwrap_err()
            .0
            .ends_with("“tags” isn’t a field an arrow has.")
    );
}
