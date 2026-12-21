use super::*;
use crate::DiagramFile;

const NOW: &str = "2026-12-21T12:00:00.000Z";

/// A model with `views` inside its `<views><diagrams>`, and folders under its organisation's
/// Views.
fn model(views: &str, organizations: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<model xmlns="http://www.opengroup.org/xsd/archimate/3.0/"
       xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
       identifier="id-Model 1">
  <name xml:lang="en">Archi Insurance</name>
  <elements>
    <element identifier="actor" xsi:type="BusinessActor"><name>Customer</name></element>
    <element identifier="role" xsi:type="BusinessRole"><name>Insurant</name></element>
    <element identifier="policy" xsi:type="Contract"><name>Policy</name></element>
    <element identifier="app" xsi:type="ApplicationComponent"><name>CRM</name></element>
    <element identifier="data" xsi:type="DataObject"><name>Customer File</name></element>
    <element identifier="appsvc" xsi:type="ApplicationService"><name>Customer Data</name></element>
    <element identifier="node" xsi:type="Node"><name>Server</name></element>
    <element identifier="os" xsi:type="SystemSoftware"><name>Linux</name></element>
    <element identifier="j" xsi:type="OrJunction"/>
    <element identifier="goal" xsi:type="Goal"><name>Grow</name></element>
    <element identifier="drv" xsi:type="Driver"><name>Market</name></element>
    <element identifier="odd" xsi:type="SomethingNew"><name>Odd</name></element>
  </elements>
  <relationships>
    <relationship identifier="r-assign" source="actor" target="role" xsi:type="Assignment"/>
    <relationship identifier="r-access" source="app" target="data" xsi:type="Access" accessType="Read"><name>reads</name></relationship>
    <relationship identifier="r-real" source="app" target="appsvc" xsi:type="Realization"/>
    <relationship identifier="r-infl" source="drv" target="goal" xsi:type="Influence" modifier="++"/>
    <relationship identifier="r-assoc" source="role" target="app" xsi:type="Association" isDirected="true"/>
  </relationships>
  {organizations}
  <views>
    <diagrams>
{views}
    </diagrams>
  </views>
</model>"#
    )
}

const APPLICATION_VIEW: &str = r#"
      <view identifier="v-app" xsi:type="Diagram">
        <name>Application Cooperation</name>
        <documentation>How the CRM serves its users.</documentation>
        <node identifier="n-app" elementRef="app" xsi:type="Element" x="100" y="50" w="120" h="55"/>
        <node identifier="n-data" elementRef="data" xsi:type="Element" x="300" y="50" w="120" h="55"/>
        <node identifier="n-svc" elementRef="appsvc" xsi:type="Element" x="100" y="200" w="120" h="55"/>
        <node identifier="n-node" elementRef="node" xsi:type="Element" x="300" y="200" w="300" h="200">
          <node identifier="n-os" elementRef="os" xsi:type="Element" x="320" y="240" w="120" h="55"/>
        </node>
        <node identifier="n-j" elementRef="j" xsi:type="Element" x="250" y="150" w="15" h="15"/>
        <node identifier="n-gone" elementRef="missing" xsi:type="Element" x="0" y="0" w="10" h="10"/>
        <node identifier="n-odd" elementRef="odd" xsi:type="Element" x="500" y="50" w="120" h="55"/>
        <node identifier="n-note" xsi:type="Label" x="600" y="400" w="200" h="40"><label>A note</label></node>
        <connection identifier="c-access" relationshipRef="r-access" xsi:type="Relationship" source="n-app" target="n-data"/>
        <connection identifier="c-access2" relationshipRef="r-access" xsi:type="Relationship" source="n-app" target="n-data"/>
        <connection identifier="c-real" relationshipRef="r-real" xsi:type="Relationship" source="n-app" target="n-svc">
          <bendpoint x="160" y="150"/>
        </connection>
        <connection identifier="c-self" relationshipRef="r-real" xsi:type="Relationship" source="n-app" target="n-app"/>
      </view>"#;

const MOTIVATION_VIEW: &str = r#"
      <view identifier="v-mot" xsi:type="Diagram">
        <name>Goals</name>
        <node identifier="m-drv" elementRef="drv" xsi:type="Element" x="0" y="0" w="120" h="55"/>
        <node identifier="m-goal" elementRef="goal" xsi:type="Element" x="0" y="150" w="120" h="55"/>
        <connection identifier="m-infl" relationshipRef="r-infl" xsi:type="Relationship" source="m-drv" target="m-goal"/>
      </view>"#;

const BUSINESS_VIEW: &str = r#"
      <view identifier="v-bus" xsi:type="Diagram">
        <name>Actors</name>
        <node identifier="b-actor" elementRef="actor" xsi:type="Element" x="0" y="0" w="120" h="55"/>
        <node identifier="b-role" elementRef="role" xsi:type="Element" x="200" y="0" w="120" h="55"/>
        <node identifier="b-app" elementRef="app" xsi:type="Element" x="400" y="0" w="120" h="55"/>
        <node identifier="b-policy" elementRef="policy" xsi:type="Element" x="0" y="200" w="120" h="55"/>
        <connection identifier="b-assign" relationshipRef="r-assign" xsi:type="Relationship" source="b-actor" target="b-role"/>
        <connection identifier="b-assoc" relationshipRef="r-assoc" xsi:type="Relationship" source="b-role" target="b-app"/>
      </view>"#;

fn diagram_json(file: &DiagramFile) -> Value {
    hiero_core::file::diagram_to_json(&file.diagram)
}

#[test]
fn recognises_model_exchange_files() {
    assert!(is_archimate_xml(&model(APPLICATION_VIEW, "")));
    assert!(!is_archimate_xml("<model><name>Other</name></model>"));
    assert!(!is_archimate_xml(r#"{"format":"arch-hiero-diagram"}"#));
}

#[test]
fn a_single_view_is_one_archimate_diagram() {
    let read = read_archimate_xml(&model(APPLICATION_VIEW, ""), NOW).unwrap();
    assert!(read.file.sub_diagrams.is_empty());
    let d = diagram_json(&read.file);
    assert_eq!(d["id"], "archimate-xml-id-model-1-v-app");
    assert_eq!(d["type"], "archimate");
    assert_eq!(d["name"], "Application Cooperation");
    assert_eq!(d["description"], "How the CRM serves its users.");
    assert_eq!(d["showDomainLetters"], true);
    let element = |id: &str| {
        d["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .cloned()
            .unwrap_or(Value::Null)
    };
    // Placed from the view's top left node (even one skipped, as the prototype does), 1.2
    // times larger, 20 px in.
    let app = element("n-app");
    assert_eq!(app["kind"], "application-component");
    assert_eq!(app["label"], "CRM");
    assert_eq!((&app["x"], &app["y"]), (&json!(140), &json!(80)));
    assert_eq!((&app["width"], &app["height"]), (&json!(144), &json!(66)));
    // An application service is ArchiMate 4's common service.
    assert_eq!(element("n-svc")["kind"], "service");
    // Nested in the view, inside in the diagram.
    assert_eq!(element("n-os")["parentId"], "n-node");
    // A junction is 20 px, and only a grouping, location, or plateau holds one.
    let junction = element("n-j");
    assert_eq!(junction["kind"], "junction");
    assert_eq!(junction["junctionType"], "or");
    assert_eq!(junction["width"], 20);
    // A type with no kind, and a note, are groupings.
    assert_eq!(element("n-odd")["kind"], "grouping");
    assert_eq!(element("n-note")["label"], "A note");
    assert_eq!(element("n-gone"), Value::Null);

    let arrows = d["connections"].as_array().unwrap();
    assert_eq!(arrows.len(), 2, "{arrows:?}");
    let access = &arrows[0];
    assert_eq!(access["relationType"], "access");
    assert_eq!(access["accessType"], "read");
    assert_eq!(access["label"], "reads");
    let realization = &arrows[1];
    assert_eq!(realization["routing"], "elbow");
    assert_eq!(realization["vertices"], json!([{ "x": 212.0, "y": 200.0 }]));

    assert_eq!(
        read.warnings,
        [
            "View “Application Cooperation”: skipped node n-gone with missing element reference.",
            "View “Application Cooperation”: mapped unsupported type “SomethingNew” to Grouping.",
            "View “Application Cooperation”: skipped duplicate relationship from “CRM” to “Customer File”.",
            "View “Application Cooperation”: skipped self-referencing relationship.",
        ]
    );
}

#[test]
fn several_views_go_under_an_overview_grouped_by_domain() {
    let views = format!("{APPLICATION_VIEW}{MOTIVATION_VIEW}{BUSINESS_VIEW}");
    let read = read_archimate_xml(&model(&views, ""), NOW).unwrap();
    let top = diagram_json(&read.file);
    assert_eq!(top["type"], "high-level-conceptual");
    assert_eq!(top["name"], "Archi Insurance");
    assert_eq!(read.file.sub_diagrams.len(), 3);
    for sub in &read.file.sub_diagrams {
        assert_eq!(sub.parent, read.file.diagram.meta.id);
    }
    let elements = top["elements"].as_array().unwrap();
    let groups: Vec<&str> = elements
        .iter()
        .filter(|e| e["kind"] == "group")
        .map(|e| e["label"].as_str().unwrap())
        .collect();
    // Most of a view's elements in one domain put it in that domain's group, in the domains'
    // order; the application view's are split between application and technology.
    assert_eq!(groups, ["Cross-Layer & Overview", "Motivation", "Business"]);
    let goals = elements.iter().find(|e| e["label"] == "Goals").unwrap();
    assert_eq!(goals["kind"], "block");
    assert_eq!(goals["color"], "red");
    assert_eq!(goals["subDiagramId"], "archimate-xml-id-model-1-v-mot");
    assert_eq!(goals["description"], "2 elements · 1 relationship");
    let actors = elements.iter().find(|e| e["label"] == "Actors").unwrap();
    assert_eq!(actors["color"], "yellow");
    // The motivation view's influence keeps its strength; the business view's association
    // is directed.
    let sub = |id: &str| {
        read.file
            .sub_diagrams
            .iter()
            .map(|s| hiero_core::file::diagram_to_json(&s.diagram))
            .find(|d| d["id"] == id)
            .unwrap()
    };
    let influence = &sub("archimate-xml-id-model-1-v-mot")["connections"][0];
    assert_eq!(influence["relationType"], "influence");
    assert_eq!(influence["influenceStrength"], "++");
    let association = &sub("archimate-xml-id-model-1-v-bus")["connections"][1];
    assert_eq!(association.get("relationType"), None);
    assert_eq!(association["directed"], true);
}

#[test]
fn folders_name_the_overviews_groups() {
    let views = format!("{MOTIVATION_VIEW}{BUSINESS_VIEW}");
    let organizations = r#"<organizations>
    <item><label>Views</label>
      <item><label>Strategy</label><item identifierRef="v-mot"/></item>
      <item identifierRef="v-bus"/>
    </item>
  </organizations>"#;
    let read = read_archimate_xml(&model(&views, organizations), NOW).unwrap();
    let top = diagram_json(&read.file);
    let groups: Vec<&str> = top["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "group")
        .map(|e| e["label"].as_str().unwrap())
        .collect();
    // A view outside any folder goes by its domain.
    assert_eq!(groups, ["Strategy", "Business"]);
}

#[test]
fn says_why_a_file_isnt_read() {
    let fails = |text: &str| read_archimate_xml(text, NOW).unwrap_err();
    assert_eq!(fails("<model"), "The XML file isn’t well-formed XML.");
    assert!(fails("<diagram/>").contains("missing <model> root"));
    assert_eq!(
        fails(r#"<model xmlns="http://example.com/other"/>"#),
        "The XML file isn’t an Open Group ArchiMate Model Exchange file."
    );
    assert_eq!(
        fails(&model("", "")),
        "The ArchiMate XML file has no diagram views in it."
    );
}

#[test]
fn slugs_and_clamps_as_the_prototype() {
    assert_eq!(slug("id-Model 1"), "id-model-1");
    assert_eq!(slug("__"), "item");
    assert_eq!(clamp("  abc  ", 5), "abc");
    assert_eq!(clamp("abcdefgh", 5), "abcd…");
}
