//! The rules diagram files must follow to be imported, with the message for each. The
//! prototype applies the same rules with the same messages (its `import-file-sync.md`).

use hiero_core::file::{diagram_file_json, diagram_to_zip};
use hiero_core::model::{DiagramTypeId, LineWeight};
use hiero_registry::edit::EditOp;
use hiero_registry::{diagram_from_file, new_diagram, ops, read_diagram_file};
use serde_json::{Value, json};

fn file(diagram: Value) -> Value {
    json!({"format": "arch-hiero-diagram", "version": 1, "diagram": diagram})
}

fn conceptual() -> Value {
    file(json!({
        "id": "11111111-1111-4111-8111-111111111111",
        "name": "Conceptual",
        "type": "conceptual",
        "description": "Line one\nline two",
        "colors": {"domains": "#eeeeee"},
        "elements": [
            {"id": "a1", "kind": "actor", "label": "Bot", "agent": true, "x": 40, "y": 40},
            {"id": "d1", "kind": "domain", "label": "Sales", "x": 200, "y": 40,
             "width": 600, "height": 400},
            {"id": "p1", "kind": "application", "label": "CRM", "description": "Customer\ndata",
             "cloudHosted": true, "parentId": "d1", "x": 220, "y": 100,
             "perspectives": [{"name": "Security", "value": "High",
                               "description": "Holds customer data",
                               "url": "https://example.com/security"}]},
            {"id": "c1", "kind": "component", "label": "DB", "componentType": "database",
             "parentId": "p1", "x": 240, "y": 160},
            {"id": "r1", "kind": "process", "label": "Billing", "parentId": "c1", "x": 260, "y": 200.5},
            {"id": "e1", "kind": "entity", "label": "Order", "parentId": "p1", "x": 400, "y": 160},
            {"id": "f1", "kind": "file", "label": "Export", "x": 40, "y": 300},
            {"id": "j1", "kind": "job", "label": "Nightly", "x": 40, "y": 400},
            {"id": "s1", "kind": "section", "label": "Back office", "x": 40, "y": 600, "width": 800}
        ],
        "connections": [
            {"id": "k1", "sourceId": "a1", "targetId": "p1", "mode": "manual", "label": "uses",
             "bidirectional": true, "payload": "email", "connector": "Web",
             "transformation": "Map fields", "manualOffset": 12},
            {"id": "k2", "sourceId": "j1", "targetId": "e1"}
        ],
        "createdAt": "2026-10-01T09:00:00.000Z",
        "updatedAt": "2026-10-02T09:00:00Z"
    }))
}

fn physical() -> Value {
    file(json!({
        "id": "22222222-2222-4222-8222-222222222222",
        "name": "Physical",
        "type": "physical",
        "physicalColors": {"servers": "#00ff00"},
        "elements": [
            {"id": "n1", "kind": "network", "label": "Intranet", "x": 40, "y": 300},
            {"id": "z1", "kind": "zone", "label": "App", "parentId": "n1", "x": 60, "y": 340},
            {"id": "z0", "kind": "zone", "label": "DMZ", "zoneColor": "red", "x": 40, "y": 40},
            {"id": "sv", "kind": "server", "label": "Web", "serverType": "container",
             "instanceCount": 3, "parentId": "z1", "x": 80, "y": 380,
             "perspectives": [{"name": "Cost", "value": "$200/month"}]},
            {"id": "db", "kind": "database", "label": "Main", "databaseType": "postgresql",
             "instanceCount": 2, "parentId": "z1", "x": 200, "y": 380},
            {"id": "u1", "kind": "user", "label": "Staff", "x": 600, "y": 40},
            {"id": "fw", "kind": "firewall", "label": "FW", "x": 700, "y": 40}
        ],
        "connections": [
            {"id": "q1", "sourceId": "sv", "targetId": "db", "protocol": "TCP", "port": "5432"},
            {"id": "q2", "sourceId": "u1", "targetId": "fw", "protocol": "HTTPS", "port": "443"}
        ],
        "createdAt": "2026-10-01T09:00:00.000Z",
        "updatedAt": "2026-10-02T09:00:00.000Z"
    }))
}

fn deployed() -> Value {
    file(json!({
        "id": "33333333-3333-4333-8333-333333333333",
        "name": "Deployed",
        "type": "deployed-component",
        "elements": [
            {"id": "l1", "kind": "layer", "label": "Web",
             "characteristics": ["Internet facing", "PCI DSS"], "x": 20, "y": 20},
            {"id": "m1", "kind": "component", "label": "Portal", "description": "Angular\nSPA",
             "instanceCount": 2, "protocols": ["HTTPS", "JWT"], "techStack": ["aws", "angular"],
             "dependency": "external", "parentId": "l1", "x": 40, "y": 70},
            {"id": "m2", "kind": "component", "label": "API", "parentId": "l1", "x": 320, "y": 70}
        ],
        "createdAt": "2026-10-01T09:00:00.000Z",
        "updatedAt": "2026-10-02T09:00:00.000Z"
    }))
}

/// The message for `base` after `edit`.
fn refused(mut base: Value, edit: impl FnOnce(&mut Value)) -> String {
    edit(&mut base);
    match diagram_from_file(&base) {
        Ok(_) => panic!("accepted: {base:#}"),
        Err(e) => e.0,
    }
}

fn at<'a>(file: &'a mut Value, pointer: &str) -> &'a mut serde_json::Map<String, Value> {
    file.pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .unwrap_or_else(|| panic!("no object at {pointer}"))
}

fn set(pointer: &str, key: &str, value: Value) -> impl FnOnce(&mut Value) {
    move |file| {
        at(file, pointer).insert(key.to_owned(), value);
    }
}

fn remove(pointer: &str, key: &str) -> impl FnOnce(&mut Value) {
    move |file| {
        at(file, pointer).remove(key);
    }
}

const D: &str = "/diagram";

#[test]
fn conceptual_high_level_and_physical_elements_have_perspectives() {
    let element = "/diagram/elements/2";
    assert_eq!(
        refused(conceptual(), set(element, "perspectives", json!([]))),
        "“CRM”: “perspectives” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(
            conceptual(),
            set(
                element,
                "perspectives",
                json!([{"name": "A"}, {"name": "A"}])
            )
        ),
        "“CRM”: The perspective “A” is there twice."
    );
    assert_eq!(
        refused(
            physical(),
            set(
                "/diagram/elements/3",
                "perspectives",
                json!([{"value": "High"}])
            )
        ),
        "“Web” perspective 1: Enter the perspective’s name."
    );
    // Their badges can have a colour and a dashed border.
    let styled = conceptual();
    let mut styled = styled;
    at(&mut styled, element).insert(
        "perspectives".into(),
        json!([{"name": "Security", "color": "green", "dashed": true}]),
    );
    diagram_from_file(&styled).unwrap_or_else(|e| panic!("{e}"));
    // A deployed component diagram's elements have none.
    assert!(
        refused(
            deployed(),
            set(
                "/diagram/elements/1",
                "perspectives",
                json!([{"name": "Cost"}])
            )
        )
        .contains("“perspectives” isn’t a field")
    );
    // An agent gives a high level block perspectives, checked as a file's are.
    let t = ops(DiagramTypeId::HighLevelConceptual);
    let diagram = new_diagram(DiagramTypeId::HighLevelConceptual, "Landscape", None);
    let add = |perspectives: Value| -> Vec<EditOp> {
        serde_json::from_value(json!([
            {"op": "add_element", "kind": "block", "label": "CRM",
             "props": {"perspectives": perspectives}}
        ]))
        .unwrap()
    };
    let outcome = t
        .apply(&diagram, &add(json!([{"name": "Owner", "value": "Sales"}])))
        .unwrap();
    assert_eq!(
        outcome.content.elements[0].props["perspectives"],
        json!([{"name": "Owner", "value": "Sales"}])
    );
    assert!(t.apply(&diagram, &add(json!([{"name": " "}]))).is_err());
}

#[test]
fn valid_files_import_and_export_unchanged() {
    for valid in [conceptual(), physical(), deployed()] {
        let diagram = diagram_from_file(&valid).unwrap_or_else(|e| panic!("{e}"));
        let back = read_diagram_file(&diagram_to_zip(&diagram)).unwrap();
        assert_eq!(back, diagram);
        let mut written: Value = serde_json::from_str(&diagram_file_json(&diagram)).unwrap();
        let mut expected = valid.clone();
        // A file without a line weight gets medium lines, and the export says so.
        at(&mut expected, D).insert("lineWeight".into(), json!("medium"));
        // Numbers come back as written, and ids, keys, and order are kept.
        for v in [&mut written, &mut expected] {
            at(v, D).remove("createdAt");
            at(v, D).remove("updatedAt");
        }
        assert_eq!(written, expected);
    }
}

#[test]
fn the_file_must_be_an_arch_hiero_diagram() {
    let not_ours = "The file isn’t an ArchHiero diagram.";
    assert_eq!(
        refused(conceptual(), set("", "format", json!("x"))),
        not_ours
    );
    for version in [json!(0), json!(1.5), json!("1"), Value::Null] {
        assert_eq!(refused(conceptual(), set("", "version", version)), not_ours);
    }
    assert_eq!(
        refused(conceptual(), set("", "version", json!(2))),
        "The diagram was saved by a newer version of ArchHiero. Update it and try again."
    );
    assert_eq!(
        refused(conceptual(), set("", "zeta", json!(1))),
        "The file has a field “zeta” that isn’t known."
    );
    assert_eq!(
        refused(conceptual(), set("", "diagram", json!([]))),
        not_ours
    );
}

#[test]
fn the_diagram_s_own_fields() {
    let c = conceptual;
    assert_eq!(
        refused(c(), remove(D, "id")),
        "The diagram: “id” is missing."
    );
    assert_eq!(
        refused(c(), set(D, "id", json!(" "))),
        "The diagram: “id” must not be blank."
    );
    assert_eq!(
        refused(c(), set(D, "name", json!(" "))),
        "The diagram: Enter a name."
    );
    assert_eq!(
        refused(c(), set(D, "name", json!("😀".repeat(101)))),
        "The diagram: Name must be 100 characters or fewer."
    );
    assert!(
        diagram_from_file(&{
            let mut f = c();
            set(D, "name", json!("😀".repeat(100)))(&mut f);
            f
        })
        .is_ok()
    );
    assert_eq!(
        refused(c(), set(D, "type", json!("gantt"))),
        format!(
            "The diagram: “type” must be one of: {}.",
            hiero_core::model::DiagramTypeId::ALL
                .map(hiero_core::model::DiagramTypeId::as_str)
                .join(", ")
        )
    );
    // A sub type: one of the type's, left out at its first, and not on a type without them.
    let c4 = || {
        let mut f = c();
        set(D, "type", json!("c4"))(&mut f);
        set(D, "elements", json!([]))(&mut f);
        set(D, "connections", json!([]))(&mut f);
        remove(D, "colors")(&mut f);
        f
    };
    let read = |f: Value| diagram_from_file(&f).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(read(c4()).subtype(), "context");
    let component = read({
        let mut f = c4();
        set(D, "subtype", json!("component"))(&mut f);
        f
    });
    assert_eq!(component.type_label(), "C4 - Component");
    assert_eq!(
        refused(c4(), set(D, "subtype", json!("context"))),
        "The diagram: “subtype” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c4(), set(D, "subtype", json!("system"))),
        "The diagram: “subtype” must be one of: container, component, landscape, deployment, dynamic."
    );
    assert_eq!(
        refused(c(), set(D, "subtype", json!("container"))),
        "The diagram: “subtype” isn’t a field a diagram has."
    );
    assert_eq!(
        refused(c(), set(D, "description", json!(""))),
        "The diagram: “description” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(D, "description", json!("x".repeat(1001)))),
        "The diagram: Description must be 1000 characters or fewer."
    );
    assert_eq!(
        refused(c(), set(D, "createdAt", json!("yesterday"))),
        "The diagram: “createdAt” must be a date and time."
    );
    assert_eq!(
        refused(c(), remove(D, "updatedAt")),
        "The diagram: “updatedAt” is missing."
    );
    assert_eq!(
        refused(c(), remove(D, "elements")),
        "The diagram: “elements” is missing."
    );
    assert_eq!(
        refused(c(), remove(D, "connections")),
        "The diagram: “connections” is missing."
    );
    assert_eq!(
        refused(deployed(), set(D, "connections", json!([]))),
        "The diagram: “connections” isn’t a field a diagram has."
    );
    assert_eq!(
        refused(c(), set(D, "createdBy", json!("hiero"))),
        "The diagram: “createdBy” isn’t a field a diagram has."
    );
    assert_eq!(
        refused(c(), |f| {
            set(D, "zeta", json!(1))(f);
            set(D, "alpha", json!(1))(f);
        }),
        "The diagram: “alpha” isn’t a field a diagram has."
    );
}

#[test]
fn colours() {
    let c = conceptual;
    assert_eq!(
        refused(c(), set(D, "colors", json!({}))),
        "The diagram: “colors” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(D, "colors", json!("blue"))),
        "The diagram: “colors” must be an object."
    );
    assert_eq!(
        refused(c(), set(D, "colors", json!({"nope": "#000000"}))),
        "The diagram: The color “nope” isn’t one this type has."
    );
    assert_eq!(
        refused(c(), set(D, "colors", json!({"lines": "#FF0000"}))),
        "The diagram: The color “lines” must be written as #rrggbb."
    );
    assert_eq!(
        refused(c(), set(D, "colors", json!({"domains": "#f5f5f5"}))),
        "The diagram: The color “domains” must be left out when it’s the default."
    );
    assert_eq!(
        refused(physical(), set(D, "colors", json!({"servers": "#00ff00"}))),
        "The diagram: “colors” isn’t a field a diagram has."
    );
    assert_eq!(
        refused(deployed(), set(D, "colors", json!({"lines": "#000000"}))),
        "The diagram: “colors” isn’t a field a diagram has."
    );
}

#[test]
fn line_weights() {
    assert_eq!(
        refused(conceptual(), set(D, "lineWeight", json!("heavy"))),
        "The diagram: “lineWeight” must be “thin”, “medium”, or “thick”."
    );
    // A file that doesn't say, such as the prototype's, gets medium lines.
    for valid in [conceptual(), physical(), deployed()] {
        let diagram = diagram_from_file(&valid).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(diagram.line_weight(), LineWeight::Medium);
    }
    for (mut valid, weight) in [
        (conceptual(), "thin"),
        (conceptual(), "thick"),
        (physical(), "medium"),
        (deployed(), "thin"),
        (deployed(), "thick"),
    ] {
        at(&mut valid, D).insert("lineWeight".into(), json!(weight));
        let diagram = diagram_from_file(&valid).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(diagram.line_weight().as_str(), weight);
    }
}

#[test]
fn canvas_sizes_from_before_are_ignored() {
    let mut bigger = deployed();
    at(&mut bigger, D).insert("canvasWidth".into(), json!(4800));
    at(&mut bigger, D).insert("canvasHeight".into(), json!("anything"));
    let diagram = diagram_from_file(&bigger).unwrap_or_else(|e| panic!("{e}"));
    let written: Value = serde_json::from_str(&diagram_file_json(&diagram)).unwrap();
    assert!(written["diagram"].get("canvasWidth").is_none());
    assert!(written["diagram"].get("canvasHeight").is_none());
}

#[test]
fn a_bend_from_a_prototype_build_before_corners_is_ignored() {
    let mut bent = physical();
    let arrow = at(&mut bent, "/diagram/connections/0");
    arrow.insert("bend".into(), json!({"x": -120, "y": 0}));
    arrow.insert("routing".into(), json!("curved"));
    arrow.insert("vertices".into(), json!([{"x": 170, "y": 200}]));
    let diagram = diagram_from_file(&bent).unwrap_or_else(|e| panic!("{e}"));
    let written: Value = serde_json::from_str(&diagram_file_json(&diagram)).unwrap();
    let arrow = &written["diagram"]["connections"][0];
    assert!(arrow.get("bend").is_none());
    assert_eq!(arrow["routing"], json!("curved"));
    assert_eq!(arrow["vertices"], json!([{"x": 170, "y": 200}]));
}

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

#[test]
fn elements_on_their_own() {
    let c = conceptual;
    let bot = "/diagram/elements/0";
    assert_eq!(
        refused(c(), |f| at(f, D)["elements"][0] = json!(3)),
        "An element must be an object."
    );
    assert_eq!(
        refused(c(), set(bot, "kind", json!("spaceship"))),
        "“Bot”: “kind” must be one of: actor, domain, application, component, process, job, \
         entity, section, file."
    );
    assert_eq!(
        refused(c(), set(bot, "label", json!(""))),
        "The element a1: Enter a name."
    );
    assert_eq!(refused(c(), remove(bot, "x")), "“Bot”: “x” is missing.");
    assert_eq!(
        refused(c(), set(bot, "y", json!("1"))),
        "“Bot”: “y” must be a number."
    );
    assert_eq!(
        refused(c(), set(bot, "width", json!(0))),
        "“Bot”: “width” must be greater than 0."
    );
    assert_eq!(
        refused(c(), set(bot, "parentId", json!(""))),
        "“Bot”: “parentId” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(bot, "description", json!("Hi"))),
        "“Bot”: “description” isn’t a field an Actor has."
    );
    assert_eq!(
        refused(c(), set(bot, "cloudHosted", json!(true))),
        "“Bot”: “cloudHosted” isn’t a field an Actor has."
    );
    assert_eq!(
        refused(c(), set(bot, "agent", json!(false))),
        "“Bot”: “agent” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(bot, "agent", json!("yes"))),
        "“Bot”: “agent” must be true."
    );
    let db = "/diagram/elements/3";
    assert_eq!(
        refused(c(), set(db, "componentType", json!("default"))),
        "“DB”: “componentType” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(db, "componentType", json!("cache"))),
        "“DB”: “componentType” must be one of: database, storage."
    );
    assert_eq!(
        refused(
            c(),
            set("/diagram/elements/2", "description", json!("x".repeat(501)))
        ),
        "“CRM”: Description must be 500 characters or fewer."
    );
    // An element's description may be empty.
    for empty in ["", "  "] {
        let mut file = c();
        set("/diagram/elements/2", "description", json!(empty))(&mut file);
        diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        refused(c(), set("/diagram/elements/2", "description", json!(null))),
        "“CRM”: “description” must be text."
    );

    let p = physical;
    let web = "/diagram/elements/3";
    assert_eq!(
        refused(p(), set(web, "serverType", json!("physical"))),
        "“Web”: “serverType” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(p(), set(web, "instanceCount", json!(1))),
        "“Web”: “instanceCount” must be left out when it’s empty or the default."
    );
    for count in [json!(0), json!(2.5), json!(10_000)] {
        assert_eq!(
            refused(p(), set(web, "instanceCount", count)),
            "“Web”: Enter a whole number from 1 to 9999."
        );
    }
    // A minimum or a range is text, in one spelling.
    for range in ["50+", "50-100"] {
        let mut file = p();
        set(web, "instanceCount", json!(range))(&mut file);
        diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        refused(p(), set(web, "instanceCount", json!("3"))),
        "“Web”: “instanceCount” must be a number."
    );
    assert_eq!(
        refused(p(), set(web, "instanceCount", json!("50 - 100"))),
        "“Web”: “instanceCount” must be written as 50-100."
    );
    for bad in ["lots", "100-50", "0+", "50-10000"] {
        assert_eq!(
            refused(p(), set(web, "instanceCount", json!(bad))),
            "“Web”: Enter a whole number from 1 to 9999, or a range such as 50+ or 50-100.",
            "{bad}"
        );
    }
    assert_eq!(
        refused(p(), set("/diagram/elements/2", "zoneColor", json!("blue"))),
        "“DMZ”: “zoneColor” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(p(), set("/diagram/elements/5", "instanceCount", json!(2))),
        "“Staff”: “instanceCount” isn’t a field a User has."
    );

    let d = deployed;
    let portal = "/diagram/elements/1";
    for range in ["50+", "50-100"] {
        let mut file = d();
        set(portal, "instanceCount", json!(range))(&mut file);
        diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        refused(d(), set(portal, "instanceCount", json!("100-50"))),
        "“Portal”: Enter a whole number from 1 to 9999, or a range such as 50+ or 50-100."
    );
    assert_eq!(
        refused(d(), set(portal, "description", json!("a\n".repeat(20)))),
        "“Portal”: Use 20 lines or fewer."
    );
    assert_eq!(
        refused(d(), set(portal, "protocols", json!([]))),
        "“Portal”: “protocols” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(d(), set(portal, "protocols", json!(["", "JWT"]))),
        "“Portal”: “protocols” must be a list of text."
    );
    assert_eq!(
        refused(
            d(),
            set(portal, "protocols", json!(["a", "b", "c", "d", "e", "f"]))
        ),
        "“Portal”: Enter up to 5, separated by commas."
    );
    assert_eq!(
        refused(
            d(),
            set(portal, "protocols", json!(["x".repeat(50), "y".repeat(49)]))
        ),
        "“Portal”: Protocols must be 100 characters or fewer."
    );
    assert_eq!(
        refused(d(), set(portal, "techStack", json!(["nope"]))),
        "“Portal”: “nope” isn’t a known technology."
    );
    assert_eq!(
        refused(d(), set(portal, "techStack", json!(["aws", "aws"]))),
        "“Portal”: “aws” is listed twice."
    );
    assert_eq!(
        refused(d(), set(portal, "techStack", json!(["angular", "aws"]))),
        "“Portal”: “aws” must come before “angular”."
    );
    assert_eq!(
        refused(d(), set(portal, "dependency", json!("core"))),
        "“Portal”: “dependency” must be one of: internal, external."
    );
    assert_eq!(
        refused(
            d(),
            set(
                "/diagram/elements/0",
                "characteristics",
                json!(["x".repeat(201)])
            )
        ),
        "“Web”: Characteristics must be 200 characters or fewer."
    );
    assert_eq!(
        refused(
            d(),
            set("/diagram/elements/0", "protocols", json!(["HTTPS"]))
        ),
        "“Web”: “protocols” isn’t a field a Layer has."
    );
}

#[test]
fn elements_together() {
    let c = conceptual;
    assert_eq!(
        refused(c(), set("/diagram/elements/1", "id", json!("a1"))),
        "The id a1 is used twice."
    );
    assert_eq!(
        refused(c(), set("/diagram/elements/2", "parentId", json!("zz"))),
        "“CRM”: The parent zz isn’t in the diagram."
    );
    assert_eq!(
        refused(c(), set("/diagram/elements/1", "parentId", json!("p1"))),
        "“Sales”: It can’t be inside itself."
    );
    assert_eq!(
        refused(c(), set("/diagram/elements/5", "parentId", json!("d1"))),
        "“Order”: A Domain can’t hold an Entity."
    );
}

#[test]
fn a_component_holds_a_database_or_storage_but_not_another_component() {
    let with_inside = |inner: Value| {
        let mut f = conceptual();
        let elements = f
            .pointer_mut("/diagram/elements")
            .and_then(Value::as_array_mut)
            .unwrap();
        elements
            .push(json!({ "id": "k", "kind": "component", "label": "Billing", "x": 600, "y": 40 }));
        let mut inside = json!({
            "id": "i", "kind": "component", "label": "Inner", "x": 620, "y": 100, "parentId": "k"
        });
        inside
            .as_object_mut()
            .unwrap()
            .extend(inner.as_object().unwrap().clone());
        elements.push(inside);
        f
    };
    for kind in ["database", "storage"] {
        let file = with_inside(json!({ "componentType": kind }));
        diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        refused(with_inside(json!({})), |_| {}),
        "“Inner”: A component can hold another component only as a database or storage."
    );
}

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
fn seeds_are_valid_files() {
    for sample in hiero_store::SAMPLES {
        let sample: Value = serde_json::from_str(sample).unwrap();
        diagram_from_file(&file(sample)).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// A high level diagram's blocks were once applications: a file from then still imports,
/// and exports with them as blocks.
#[test]
fn a_high_level_file_with_applications_imports_them_as_blocks() {
    let old = file(json!({
        "id": "22222222-2222-4222-8222-222222222222",
        "name": "Landscape",
        "type": "high-level-conceptual",
        "elements": [
            {"id": "g", "kind": "group", "label": "Business", "x": 0, "y": 0,
             "width": 400, "height": 240},
            {"id": "a", "kind": "application", "label": "CRM", "parentId": "g",
             "x": 20, "y": 60, "width": 160, "height": 80}
        ],
        "connections": [],
        "createdAt": "2026-10-01T09:00:00.000Z",
        "updatedAt": "2026-10-01T09:00:00.000Z"
    }));
    let diagram = diagram_from_file(&old).unwrap_or_else(|e| panic!("{e}"));
    let saved: Value = serde_json::from_str(&diagram_file_json(&diagram)).unwrap();
    let kinds: Vec<&str> = saved["diagram"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["group", "block"]);
}

/// Diagrams built by edits, with values given in forms that aren't canonical, export as
/// files that import.
#[test]
fn edited_diagrams_export_valid_files() {
    let fresh = |diagram_type| {
        let mut diagram = new_diagram(diagram_type, "Edited", None);
        diagram.meta.created_at = "2026-10-01T09:00:00.000Z".into();
        diagram.meta.updated_at = diagram.meta.created_at.clone();
        diagram
    };
    let build = |mut diagram: hiero_core::stored::StoredDiagram, edits: Value| {
        let diagram_type = diagram.meta.diagram_type;
        let edits: Vec<EditOp> = serde_json::from_value(edits).unwrap();
        diagram.content = ops(diagram_type)
            .apply(&diagram, &edits)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .content;
        diagram
    };
    let conceptual = build(
        fresh(DiagramTypeId::Conceptual),
        json!([
            {"op": "add_element", "ref": "a", "kind": "actor", "label": "User",
             "props": {"agent": false}},
            {"op": "add_element", "ref": "p", "kind": "application", "label": "CRM",
             "description": "  ", "props": {"cloudHosted": false}},
            {"op": "add_connection", "source_id": "a", "target_id": "p",
             "props": {"mode": "automated", "label": " ", "connector": "", "bidirectional": false}}
        ]),
    );
    let physical = {
        let diagram = fresh(DiagramTypeId::Physical);
        let zone = diagram.content.elements[2].id.0.clone();
        build(
            diagram,
            json!([
                {"op": "add_element", "ref": "s", "kind": "server", "label": "Web",
                 "parent_id": zone, "props": {"instanceCount": 1}},
                {"op": "add_element", "ref": "d", "kind": "database", "label": "DB",
                 "parent_id": zone},
                {"op": "add_connection", "source_id": "s", "target_id": "d"}
            ]),
        )
    };
    let deployed = build(
        fresh(DiagramTypeId::DeployedComponent),
        json!([
            {"op": "add_element", "ref": "l", "kind": "layer", "label": "Web",
             "props": {"characteristics": [" ", "PCI DSS "]}},
            {"op": "add_element", "kind": "component", "label": "API", "parent_id": "l",
             "description": "", "props": {"instanceCount": 1, "protocols": ["", "HTTPS"],
             "techStack": ["java", "docker", "java"]}}
        ]),
    );
    // A C4 container diagram, with what doesn't apply to an element given anyway: a
    // technology on a system, a container type on a component, and a type name on a
    // container. Each is dropped.
    let c4 = build(
        {
            let mut d = fresh(DiagramTypeId::C4);
            d.set_subtype("container");
            d
        },
        json!([
            {"op": "add_element", "ref": "u", "kind": "person", "label": "Customer",
             "props": {"typeName": " Shopper "}},
            {"op": "add_element", "ref": "b", "kind": "boundary", "label": "Bank"},
            {"op": "add_element", "ref": "k", "kind": "boundary", "label": "API",
             "parent_id": "b", "props": {"boundaryType": "container"}},
            {"op": "add_element", "ref": "w", "kind": "container", "label": "UI",
             "parent_id": "b", "props": {"containerType": "web-application",
             "technology": " Angular ", "color": "orange", "typeName": "App"}},
            {"op": "add_element", "ref": "d", "kind": "container", "label": "DB",
             "parent_id": "k", "props": {"containerType": "database", "technology": ""}},
            {"op": "add_element", "ref": "c", "kind": "component", "label": "Sign In",
             "parent_id": "k", "props": {"technology": "Spring MVC", "containerType": "queue"}},
            {"op": "add_element", "ref": "s", "kind": "system", "label": "Mail",
             "description": " ", "props": {"color": "red", "technology": "Java"}},
            {"op": "add_connection", "source_id": "u", "target_id": "w",
             "props": {"description": " Uses ", "technology": "HTTPS"}},
            {"op": "add_connection", "source_id": "c", "target_id": "s"}
        ]),
    );
    let json = diagram_file_json(&c4);
    assert!(json.contains(r#""subtype": "container""#));
    assert!(json.contains(r#""typeName": "Shopper""#));
    assert!(json.contains(r#""color": "orange""#));
    for dropped in [
        "Java",
        r#""typeName": "App""#,
        r#""containerType": "queue""#,
    ] {
        assert!(!json.contains(dropped), "{dropped}: {json}");
    }
    // A boundary can't go inside what it holds.
    let error = ops(DiagramTypeId::C4)
        .apply(
            &c4,
            &serde_json::from_value::<Vec<EditOp>>(json!([
                {"op": "update_element", "id": c4.content.elements[1].id.0, "parent_id":
                 c4.content.elements[2].id.0}
            ]))
            .unwrap(),
        )
        .unwrap_err();
    assert!(
        error
            .message
            .contains("can't go inside itself or something it holds"),
        "{error}"
    );
    for diagram in [conceptual, physical, deployed, c4] {
        read_diagram_file(&diagram_to_zip(&diagram)).unwrap_or_else(|e| {
            panic!("{e}\n{}", diagram_file_json(&diagram));
        });
    }
}

#[test]
fn a_font_size_is_left_out_at_its_kinds_default() {
    let crm = "/diagram/elements/2";
    let sales = "/diagram/elements/1";
    let read = |f: Value| diagram_from_file(&f).unwrap_or_else(|e| panic!("{e}"));
    // A box's usual size is 16, and a domain's 20.
    assert_eq!(
        refused(conceptual(), set(crm, "fontSize", json!(16))),
        "“CRM”: “fontSize” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(conceptual(), set(sales, "fontSize", json!(20))),
        "“Sales”: “fontSize” must be left out when it’s empty or the default."
    );
    read({
        let mut f = conceptual();
        set(crm, "fontSize", json!(20))(&mut f);
        set(sales, "fontSize", json!(16))(&mut f);
        f
    });
    for size in [json!(7), json!(49), json!(15.5), json!("16")] {
        assert_eq!(
            refused(conceptual(), set(crm, "fontSize", size)),
            "“CRM”: Font size must be a whole number from 8 to 48."
        );
    }
    // A Conceptual - High Level block's is 14, and a group's 16.
    let high_level = |block: Option<u32>, group: Option<u32>| {
        let mut g = json!({"id": "g", "kind": "group", "label": "Business", "x": 0, "y": 0,
                           "width": 400, "height": 240});
        let mut b = json!({"id": "b", "kind": "block", "label": "CRM", "parentId": "g",
                           "x": 20, "y": 60});
        if let Some(size) = group {
            g["fontSize"] = json!(size);
        }
        if let Some(size) = block {
            b["fontSize"] = json!(size);
        }
        file(json!({
            "id": "22222222-2222-4222-8222-222222222222",
            "name": "Landscape",
            "type": "high-level-conceptual",
            "elements": [g, b],
            "connections": [],
            "createdAt": "2026-10-01T09:00:00.000Z",
            "updatedAt": "2026-10-01T09:00:00.000Z"
        }))
    };
    assert_eq!(
        refused(high_level(Some(14), None), |_| {}),
        "“CRM”: “fontSize” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(high_level(None, Some(16)), |_| {}),
        "“Business”: “fontSize” must be left out when it’s empty or the default."
    );
    read(high_level(Some(16), Some(14)));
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
fn an_entity_has_attributes_and_its_diagram_shows_them() {
    let with = |f: Value| -> Value {
        let mut f = f;
        set(
            "/diagram/elements/5",
            "attributes",
            json!([{"name": "id", "type": "uuid", "required": true}, {"name": "note"}]),
        )(&mut f);
        set(D, "showEntityAttributes", json!(true))(&mut f);
        f
    };
    // Kept as it is, and written back the same.
    let file = with(conceptual());
    let diagram = diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        diagram.fields.get("showEntityAttributes"),
        Some(&json!(true))
    );
    assert_eq!(
        diagram.content.elements[5].props.get("attributes"),
        Some(&json!([{"name": "id", "type": "uuid", "required": true}, {"name": "note"}]))
    );
    assert_eq!(
        refused(
            conceptual(),
            set("/diagram/elements/2", "attributes", json!([{"name": "id"}]))
        ),
        "“CRM”: “attributes” isn’t a field an Application has."
    );
    assert_eq!(
        refused(
            conceptual(),
            set("/diagram/elements/5", "attributes", json!([]))
        ),
        "“Order”: “attributes” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(
            conceptual(),
            set(
                "/diagram/elements/5",
                "attributes",
                json!([{"type": "uuid"}])
            )
        ),
        "“Order” attribute 1: Enter the attribute’s name."
    );
    assert_eq!(
        refused(
            conceptual(),
            set(
                "/diagram/elements/5",
                "attributes",
                json!([{"name": "x".repeat(81)}])
            )
        ),
        "“Order” attribute 1: An attribute’s name must be 80 characters or fewer."
    );
    assert_eq!(
        refused(conceptual(), set(D, "showEntityAttributes", json!(false))),
        "The diagram: “showEntityAttributes” must be true, or left out when it's false."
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
