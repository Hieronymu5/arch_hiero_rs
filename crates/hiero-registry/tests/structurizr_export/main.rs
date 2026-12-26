//! Diagrams exported as a Structurizr workspace, as the prototype's
//! `diagrams-to-workspace.spec.ts` checks it: imported workspaces exported and imported again
//! draw the same, and drawn diagrams become the model and views they show.

use std::collections::BTreeMap;

use hiero_core::stored::StoredDiagram;
use hiero_registry::DiagramFile;
use hiero_registry::structurizr_export::{diagrams_to_workspace, structurizr_export};
use hiero_registry::structurizr_import::{ImportOptions, workspace_to_diagrams};
use hiero_structurizr::dsl::{parse_dsl, write_dsl};
use hiero_structurizr::{Workspace, read_workspace_json};
use serde_json::{Value, json};

mod round_trips;
mod views;

const NOW: &str = "2026-11-26T09:00:00.000Z";

fn import(workspace: &Workspace, from_json: bool) -> Option<DiagramFile> {
    workspace_to_diagrams(
        workspace,
        ImportOptions {
            layout_from_json: from_json,
            ..ImportOptions::new(NOW.into())
        },
    )
    .ok()
    .map(|i| i.files)
}

/// `workspace` as its `workspace.json` holds it, numbers whole where they are.
fn as_written(workspace: &Workspace) -> Value {
    serde_json::from_str(&hiero_structurizr::write_workspace_json(workspace)).unwrap()
}

/// `files` exported, written as DSL, and read back as Structurizr would.
fn exported(files: &DiagramFile) -> Workspace {
    let workspace = diagrams_to_workspace(files, false).workspace;
    parse_dsl(&write_dsl(&workspace).dsl, None, &BTreeMap::new())
        .unwrap()
        .workspace
}

// Drawn diagrams.

fn element(id: &str, kind: &str, label: &str, more: Value) -> Value {
    let mut e = json!({"id": id, "kind": kind, "label": label, "x": 0, "y": 0});
    for (k, v) in more.as_object().unwrap() {
        e[k] = v.clone();
    }
    e
}

fn arrow(source: &str, target: &str, description: &str) -> Value {
    json!({"id": format!("{source}-{target}"), "sourceId": source, "targetId": target, "description": description})
}

/// A diagram, read as an imported file is.
fn diagram(id: &str, name: &str, more: Value) -> StoredDiagram {
    let mut d = json!({
        "id": id, "name": name, "type": "c4", "elements": [], "connections": [],
        "createdAt": NOW, "updatedAt": NOW,
    });
    for (k, v) in more.as_object().unwrap() {
        d[k] = v.clone();
    }
    hiero_registry::diagram_from_file(
        &json!({"format": "arch-hiero-diagram", "version": 1, "diagram": d}),
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn files(diagram: StoredDiagram, subs: Vec<(&str, StoredDiagram)>) -> DiagramFile {
    DiagramFile {
        diagram,
        sub_diagrams: subs
            .into_iter()
            .map(|(parent, d)| hiero_core::file::SubDiagram {
                parent: hiero_core::model::DiagramId(parent.into()),
                diagram: d,
            })
            .collect(),
    }
}

fn shop_files() -> DiagramFile {
    let context = diagram(
        "ctx",
        "Shop",
        json!({
            "description": "How people shop",
            "elements": [
                element("u", "person", "Customer", json!({"typeName": "Shopper"})),
                element("s", "system", "Shop", json!({"subDiagramId": "cnt", "x": 300})),
                element("p", "system", "Payments", json!({"color": "red", "x": 600})),
            ],
            "connections": [arrow("u", "s", "Buys from"), arrow("s", "p", "Takes payments with")],
        }),
    );
    let containers = diagram(
        "cnt",
        "Shop containers",
        json!({
            "subtype": "container",
            "elements": [
                element("u", "person", "Customer", json!({"tags": ["t0"]})),
                element("w", "container", "Web", json!({"technology": "Angular", "containerType": "web-application", "tags": ["t0"], "x": 300})),
                element("d", "container", "Orders", json!({"containerType": "database", "tags": ["t1"], "x": 600})),
            ],
            "connections": [arrow("u", "w", "Browses"), arrow("w", "d", "Saves orders in")],
            "tags": [{"id": "t0", "name": "Front"}, {"id": "t1", "name": "Storage"}],
            "scenes": [{"id": "s1", "name": "Front", "tags": ["t0"]}, {"id": "s2", "name": "All", "tags": ["t0", "t1"]}],
        }),
    );
    let checkout = diagram(
        "seq",
        "Checkout",
        json!({
            "type": "sequence",
            "elements": [
                element("a", "actor", "Customer", json!({})),
                element("b", "application", "Web", json!({"x": 300})),
                element("c", "component", "Orders", json!({"x": 600})),
            ],
            "connections": [
                {"id": "m1", "sourceId": "a", "targetId": "b", "label": "Browses"},
                {"id": "m2", "sourceId": "b", "targetId": "c", "label": "Places the order"},
                {"id": "m3", "sourceId": "b", "targetId": "a", "label": "Shows the receipt", "kind": "return"},
                {"id": "m4", "sourceId": "c", "targetId": "a", "label": "Emails the receipt"},
            ],
        }),
    );
    files(context, vec![("ctx", containers), ("cnt", checkout)])
}

#[test]
fn makes_one_model_and_a_view_for_each_diagram() {
    let result = diagrams_to_workspace(&shop_files(), false);
    let w = as_written(&result.workspace);
    let systems = w["model"]["softwareSystems"].as_array().unwrap();
    let shop = systems.iter().find(|s| s["name"] == "Shop").unwrap();
    let id_of = |name: &str| -> Value {
        w["model"]["people"]
            .as_array()
            .unwrap()
            .iter()
            .chain(systems.iter())
            .chain(shop["containers"].as_array().unwrap().iter())
            .find(|e| e["name"] == name)
            .unwrap()["id"]
            .clone()
    };
    // Containers are in the system whose element opens their diagram.
    assert_eq!(w["name"], "Shop");
    assert_eq!(w["description"], "How people shop");
    let containers: Vec<(Value, Value)> = shop["containers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["name"].clone(),
                c.get("technology").cloned().unwrap_or(Value::Null),
            )
        })
        .collect();
    assert_eq!(
        containers,
        [
            (json!("Web"), json!("Angular")),
            (json!("Orders"), Value::Null)
        ]
    );
    // The customer on both diagrams is one person.
    assert_eq!(w["model"]["people"].as_array().unwrap().len(), 1);
    // A context view of the system that opens a container diagram.
    let context = &w["views"]["systemContextViews"][0];
    assert_eq!(
        (
            &context["key"],
            &context["title"],
            &context["softwareSystemId"]
        ),
        (&json!("Shop"), &json!("Shop"), &shop["id"])
    );
    let container_view = &w["views"]["containerViews"][0];
    assert_eq!(container_view["softwareSystemId"], shop["id"]);
    let mut shown: Vec<Value> = container_view["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].clone())
        .collect();
    shown.sort_by_key(ToString::to_string);
    let mut wanted = vec![id_of("Customer"), id_of("Web"), id_of("Orders")];
    wanted.sort_by_key(ToString::to_string);
    assert_eq!(shown, wanted);
    // Colors, shapes and types as tags with styles, or terminology.
    assert_eq!(
        systems.iter().find(|s| s["name"] == "Payments").unwrap()["tags"],
        "Element,Software System,ArchHiero Red"
    );
    assert_eq!(shop["containers"][1]["tags"], "Element,Container,Database");
    let styles = w["views"]["configuration"]["styles"]["elements"]
        .as_array()
        .unwrap();
    let style = |tag: &str| styles.iter().find(|s| s["tag"] == tag).unwrap().clone();
    assert_eq!(style("Database")["shape"], "Cylinder");
    assert_eq!(style("Web Browser")["shape"], "WebBrowser");
    assert_eq!(
        style("ArchHiero Red")["background"],
        hiero_core::palette::RED.fill
    );
    assert_eq!(style("Person")["shape"], "Person");
    assert_eq!(
        w["views"]["configuration"]["terminology"],
        json!({"person": "Shopper"})
    );
    // Scenes as animation steps, each adding what it shows.
    assert_eq!(
        container_view["animations"],
        json!([
            {"order": 1, "elements": [id_of("Customer"), id_of("Web")]},
            {"order": 2, "elements": [id_of("Orders")]},
        ])
    );
    // A sequence diagram as a dynamic view of what its participants are named after.
    let dynamic = &w["views"]["dynamicViews"][0];
    assert_eq!(dynamic["elementId"], shop["id"]);
    let steps: Vec<(Value, Value, bool)> = dynamic["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["order"].clone(),
                r.get("description").cloned().unwrap_or(Value::Null),
                r["response"] == true,
            )
        })
        .collect();
    assert_eq!(
        steps,
        [
            (json!("1"), Value::Null, false),
            // Its relationship's description is the container diagram's.
            (json!("2"), json!("Places the order"), false),
            (json!("3"), json!("Shows the receipt"), true),
            (json!("4"), Value::Null, false),
        ]
    );
    assert!(
        result.report.contains(
            &"Messages with no matching relationship added one to the model: Emails the receipt."
                .to_owned()
        )
    );
    // Written as DSL, Structurizr reads it back as the same.
    let written = write_dsl(&result.workspace);
    assert_eq!(written.warnings, Vec::<String>::new());
    let back = serde_json::to_value(
        parse_dsl(&written.dsl, None, &BTreeMap::new())
            .unwrap()
            .workspace,
    )
    .unwrap();
    let described: Vec<Value> = back["views"]["dynamicViews"][0]["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.get("description").cloned().unwrap_or(Value::Null))
        .collect();
    assert_eq!(
        described,
        [
            Value::Null,
            json!("Places the order"),
            json!("Shows the receipt"),
            Value::Null
        ]
    );
    assert_eq!(
        back["views"]["containerViews"][0]["elements"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn brings_elements_back_exactly_where_they_were_through_the_workspaces_json() {
    let placed = diagram(
        "pl",
        "Placed",
        json!({
            "elements": [
                element("u", "person", "User", json!({"x": 360, "y": 20})),
                element("s", "system", "Shop", json!({"x": 300, "y": 320, "subDiagramId": "x"})),
                element("p", "system", "Payments", json!({"x": 120, "y": 600, "color": "red"})),
            ],
            "connections": [arrow("u", "s", "Buys from"), arrow("s", "p", "Pays with")],
        }),
    );
    let workspace = diagrams_to_workspace(&files(placed, vec![]), false).workspace;
    let back = import(&workspace, true).unwrap();
    // The top again, as the export makes it the workspace's default view.
    assert_eq!(back.diagram.meta.name, "Placed");
    let at: Vec<(String, f64, f64)> = back
        .diagram
        .content
        .elements
        .iter()
        .map(|e| (e.label.clone(), e.x, e.y))
        .collect();
    assert_eq!(
        at,
        [
            ("User".into(), 360.0, 20.0),
            ("Shop".into(), 300.0, 320.0),
            ("Payments".into(), 120.0, 600.0)
        ]
    );
}

#[test]
fn keeps_where_a_relationships_caption_was_moved_through_the_view() {
    let mut calls = arrow("a", "b", "Calls");
    calls["labelPosition"] = json!(25);
    let placed = diagram(
        "pos",
        "Moved",
        json!({
            "elements": [
                element("a", "system", "A", json!({"x": 0, "y": 0})),
                element("b", "system", "B", json!({"x": 400, "y": 0})),
            ],
            "connections": [calls],
        }),
    );
    let workspace = diagrams_to_workspace(&files(placed, vec![]), false).workspace;
    let written = as_written(&workspace);
    assert_eq!(
        written["views"]["systemLandscapeViews"][0]["relationships"][0]["position"],
        json!(25)
    );
    let back = import(&workspace, true).unwrap();
    assert_eq!(
        back.diagram.content.connections[0].props["labelPosition"],
        json!(25)
    );
}

#[test]
fn writes_icons_and_async_relationships_and_shapes_and_reads_them_back() {
    let icon = "data:image/png;base64,iVBORw0KGgo=";
    let with_icons = diagram(
        "ic",
        "Icons",
        json!({
            "subtype": "landscape",
            "elements": [element("a", "system", "A", json!({"icon": icon})), element("b", "system", "B", json!({"icon": icon, "x": 400}))],
        }),
    );
    let both = files(with_icons, vec![]);
    let w = as_written(&diagrams_to_workspace(&both, false).workspace);
    let tags: Vec<Value> = w["model"]["softwareSystems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["tags"].clone())
        .collect();
    assert_eq!(
        tags,
        [
            json!("Element,Software System,ArchHiero Icon 1"),
            json!("Element,Software System,ArchHiero Icon 1")
        ]
    );
    let back = import(&exported(&both), true).unwrap();
    let icons: Vec<Value> = back
        .diagram
        .content
        .elements
        .iter()
        .map(|e| e.to_json()["icon"].clone())
        .collect();
    assert_eq!(icons, [json!(icon), json!(icon)]);

    let queued = diagram(
        "q",
        "Orders",
        json!({
            "elements": [element("a", "system", "Shop", json!({})), element("b", "system", "Warehouse", json!({"x": 400}))],
            "connections": [{"id": "s", "sourceId": "a", "targetId": "b", "description": "Sends orders to", "kind": "async"}],
        }),
    );
    let workspace = diagrams_to_workspace(&files(queued, vec![]), false).workspace;
    let w = as_written(&workspace);
    let sent = &w["model"]["softwareSystems"][0]["relationships"][0];
    assert_eq!(sent["interactionStyle"], "Asynchronous");
    assert!(
        sent["tags"]
            .as_str()
            .unwrap()
            .split(',')
            .any(|t| t == "Asynchronous")
    );
    let back = import(&workspace, false).unwrap();
    assert_eq!(
        back.diagram.content.connections[0].to_json()["kind"],
        "async"
    );

    let shaped = diagram(
        "s",
        "Shapes",
        json!({
            "elements": [
                element("a", "system", "Ledger", json!({"c4Shape": "cylinder"})),
                element("b", "element", "Policy", json!({"c4Shape": "square", "x": 400})),
                element("c", "person", "Clerk", json!({"x": 800})),
            ],
        }),
    );
    let workspace = diagrams_to_workspace(&files(shaped, vec![]), false).workspace;
    let back = import(&workspace, false).unwrap();
    let shape = |label: &str| {
        back.diagram
            .content
            .elements
            .iter()
            .find(|e| e.label == label)
            .unwrap()
            .to_json()["c4Shape"]
            .clone()
    };
    assert_eq!(
        [shape("Ledger"), shape("Policy"), shape("Clerk")],
        [json!("cylinder"), json!("square"), Value::Null]
    );
}

#[test]
fn leaves_out_diagrams_that_arent_c4_or_sequence_diagrams_and_zips_dsl_and_json() {
    let mut shop = shop_files();
    let ideas = diagram("con", "Ideas", json!({"type": "conceptual"}));
    shop.sub_diagrams.push(hiero_core::file::SubDiagram {
        parent: hiero_core::model::DiagramId("ctx".into()),
        diagram: ideas,
    });
    let export = structurizr_export(&shop, "2026-12-01");
    assert!(export.report.contains(
        &"Diagrams that aren’t C4 or sequence diagrams were left out: Ideas.".to_owned()
    ));
    let entries = hiero_core::file::zip_entries(&export.zip).unwrap();
    let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["workspace.dsl", "workspace.json"]);
    let dsl = std::str::from_utf8(&entries[0].1).unwrap();
    assert!(dsl.starts_with("// Exported from ArchHiero on 2026-12-01."));
    assert!(
        dsl.contains("// - Diagrams that aren’t C4 or sequence diagrams were left out: Ideas.")
    );
    // The zip reads back as an import would.
    let read = hiero_registry::import_files::read_import_files(&[("shop.zip".into(), export.zip)])
        .unwrap();
    assert!(
        matches!(read, hiero_registry::import_files::ImportSource::Workspace(s) if s.has_layout)
    );
}
