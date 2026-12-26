//! Arrows: their fields, labels, and ends.

use super::*;

#[test]
fn arrows() {
    let c = conceptual;
    let k1 = "/diagram/connections/0";
    assert_eq!(
        refused(c(), set(k1, "id", json!("a1"))),
        "The id a1 is used twice."
    );
    assert_eq!(
        refused(c(), set(k1, "targetId", json!("zz"))),
        "The arrow k1: There’s no element with id zz."
    );
    assert_eq!(
        refused(c(), set(k1, "targetId", json!("a1"))),
        "The arrow from “Bot” to “Bot”: An arrow can’t point to the element it starts from."
    );
    assert_eq!(
        refused(c(), |f| {
            set(k1, "sourceId", json!("e1"))(f);
            set(k1, "targetId", json!("a1"))(f);
        }),
        "The arrow from “Order” to “Bot”: An Entity can’t have an arrow to an Actor."
    );
    assert_eq!(
        refused(c(), |f| {
            set("/diagram/connections/1", "sourceId", json!("a1"))(f);
            set("/diagram/connections/1", "targetId", json!("p1"))(f);
        }),
        "The arrow from “Bot” to “CRM”: There’s already an arrow from “Bot” to “CRM”."
    );
    assert_eq!(
        refused(c(), set(k1, "color", json!("red"))),
        "The arrow from “Bot” to “CRM”: “color” isn’t a field an arrow has."
    );
    assert_eq!(
        refused(c(), set(k1, "mode", json!("automated"))),
        "The arrow from “Bot” to “CRM”: “mode” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(k1, "bidirectional", json!(false))),
        "The arrow from “Bot” to “CRM”: “bidirectional” must be left out when it’s empty or the \
         default."
    );
    assert_eq!(
        refused(c(), set(k1, "payload", json!("none"))),
        "The arrow from “Bot” to “CRM”: “payload” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(k1, "payload", json!("fax"))),
        "The arrow from “Bot” to “CRM”: “payload” must be one of: email, file."
    );
    assert_eq!(
        refused(c(), set(k1, "label", json!("x".repeat(101)))),
        "The arrow from “Bot” to “CRM”: Text must be 100 characters or fewer."
    );
    assert_eq!(
        refused(c(), set(k1, "manualOffset", json!("12"))),
        "The arrow from “Bot” to “CRM”: “manualOffset” must be a number."
    );

    let q1 = "/diagram/connections/0";
    assert_eq!(
        refused(physical(), remove(q1, "protocol")),
        "The arrow from “Web” to “Main”: Enter a protocol."
    );
    assert_eq!(
        refused(physical(), set(q1, "port", json!(" "))),
        "The arrow from “Web” to “Main”: Enter a port."
    );
    assert_eq!(
        refused(physical(), set(q1, "protocol", json!("x".repeat(21)))),
        "The arrow from “Web” to “Main”: Protocol must be 20 characters or fewer."
    );
}

#[test]
fn arrow_labels_moved_along_their_lines() {
    let k1 = "/diagram/connections/0";
    let q1 = "/diagram/connections/0";
    // Kept as written: a conceptual arrow's text anywhere, even on the middle, as it otherwise
    // sits beside the start; its transformation, and a physical arrow's tag, off the middle.
    let moved = |mut base: Value, pointer: &str, fields: &[(&str, u8)]| {
        for (key, value) in fields {
            at(&mut base, pointer).insert((*key).to_owned(), json!(value));
        }
        let diagram = diagram_from_file(&base).unwrap_or_else(|e| panic!("{e}"));
        let written: Value = serde_json::from_str(&diagram_file_json(&diagram)).unwrap();
        for (key, value) in fields {
            assert_eq!(
                written[D.trim_start_matches('/')]["connections"][0][key],
                json!(value)
            );
        }
    };
    moved(
        conceptual(),
        k1,
        &[("labelPosition", 50), ("transformationPosition", 0)],
    );
    moved(physical(), q1, &[("labelPosition", 100)]);
    let message = |arrow: &str, rest: &str| format!("The arrow from {arrow}: {rest}");
    let bot_crm = "“Bot” to “CRM”";
    let web_main = "“Web” to “Main”";
    assert_eq!(
        refused(conceptual(), set(k1, "transformationPosition", json!(50))),
        message(
            bot_crm,
            "“transformationPosition” must be left out when it’s empty or the default."
        )
    );
    assert_eq!(
        refused(physical(), set(q1, "labelPosition", json!(50))),
        message(
            web_main,
            "“labelPosition” must be left out when it’s empty or the default."
        )
    );
    for wrong in [json!(101), json!(-1), json!(12.5), json!("30")] {
        assert_eq!(
            refused(conceptual(), set(k1, "labelPosition", wrong)),
            message(
                bot_crm,
                "“labelPosition” must be a whole number from 0 to 100."
            )
        );
    }
}

#[test]
fn only_a_relationship_between_two_entities_has_an_entity_relation() {
    let entities = || {
        let mut f = conceptual();
        let elements = f
            .pointer_mut("/diagram/elements")
            .unwrap()
            .as_array_mut()
            .unwrap();
        elements.push(
            json!({"id": "e2", "kind": "entity", "label": "Line", "parentId": "p1",
                             "x": 400, "y": 260}),
        );
        let arrows = f
            .pointer_mut("/diagram/connections")
            .unwrap()
            .as_array_mut()
            .unwrap();
        arrows.push(json!({"id": "k3", "sourceId": "e1", "targetId": "e2",
                           "entityRelation": "one-to-many"}));
        f
    };
    let read = |f: Value| diagram_from_file(&f).unwrap_or_else(|e| panic!("{e}"));
    read(entities());
    assert_eq!(
        refused(
            entities(),
            set(
                "/diagram/connections/2",
                "entityRelation",
                json!("one-to-one")
            )
        ),
        "The arrow from “Order” to “Line”: “entityRelation” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(
            entities(),
            set("/diagram/connections/2", "entityRelation", json!("some"))
        ),
        "The arrow from “Order” to “Line”: “entityRelation” must be one of: one-to-many, many-to-many."
    );
    assert_eq!(
        refused(
            conceptual(),
            set(
                "/diagram/connections/1",
                "entityRelation",
                json!("one-to-many")
            )
        ),
        "The arrow from “Nightly” to “Order”: Only a relationship between two entities can have an entityRelation."
    );
    // An entity doesn't start an arrow to anything else.
    let mut f = conceptual();
    f.pointer_mut("/diagram/connections")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "k3", "sourceId": "e1", "targetId": "r1"}));
    assert_eq!(
        refused(f, |_| {}),
        "The arrow from “Order” to “Billing”: An Entity can’t have an arrow to a Process."
    );
}

#[test]
fn an_arrows_ends_keep_where_they_were_moved_along_their_borders() {
    for base in [conceptual(), physical()] {
        let mut file = base.clone();
        let arrow = at(&mut file, "/diagram/connections/0");
        arrow.remove("manualOffset");
        arrow.insert(
            "sourceAnchor".into(),
            json!({"side": "top", "offset": 0.25}),
        );
        arrow.insert("targetAnchor".into(), json!({"side": "left", "offset": 1}));
        let diagram = diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
        let written: Value = serde_json::from_str(&diagram_file_json(&diagram)).unwrap();
        let arrow = &written["diagram"]["connections"][0];
        assert_eq!(
            arrow["sourceAnchor"],
            json!({"side": "top", "offset": 0.25})
        );
        assert_eq!(arrow["targetAnchor"], json!({"side": "left", "offset": 1}));

        let with = |anchor: Value| set("/diagram/connections/0", "sourceAnchor", anchor);
        assert!(
            refused(base.clone(), with(json!("top")))
                .ends_with("“sourceAnchor” must be an object with side and offset.")
        );
        assert!(
            refused(base.clone(), with(json!({"side": "middle", "offset": 0.5})))
                .ends_with("“sourceAnchor”: “side” must be top, right, bottom, or left.")
        );
        assert!(
            refused(base.clone(), with(json!({"side": "top", "offset": 1.5})))
                .ends_with("“sourceAnchor”: “offset” must be a number from 0 to 1.")
        );
        assert!(
            refused(base.clone(), with(json!({"side": "top"})))
                .ends_with("“sourceAnchor”: “offset” must be a number from 0 to 1.")
        );
        assert!(
            refused(
                base.clone(),
                with(json!({"side": "top", "offset": 0.5, "x": 1}))
            )
            .ends_with("“sourceAnchor” has a field “x” that isn’t known.")
        );
    }
}
