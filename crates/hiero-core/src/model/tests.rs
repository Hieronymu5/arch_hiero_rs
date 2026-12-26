use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    Box,
    BigBox,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Props {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    agent: bool,
}

#[test]
fn types_are_offered_alphabetically() {
    let labels = DiagramTypeId::by_label().map(DiagramTypeId::label);
    assert_eq!(
        labels,
        [
            "ArchiMate 4",
            "C4",
            "C4 Model",
            "Conceptual",
            "Conceptual - High Level",
            "Deployed Component",
            "Entity Relationship",
            "Flowchart",
            "Physical",
            "Sequence",
        ]
    );
}

#[test]
fn elements_serialise_flat_like_the_prototype() {
    let element: Element<Kind, Props> = Element {
        id: "e1".into(),
        kind: Kind::BigBox,
        label: "A".into(),
        description: None,
        parent_id: Some("p".into()),
        sub_diagram_id: None,
        tags: Vec::new(),
        props: Props { agent: true },
        width: None,
        height: Some(120.0),
        x: 40.0,
        y: 60.5,
    };
    let json = serde_json::to_value(&element).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "id": "e1", "kind": "big-box", "label": "A", "parentId": "p",
            "agent": true, "height": 120, "x": 40, "y": 60.5
        })
    );
    let back: Element<Kind, Props> = serde_json::from_value(json).unwrap();
    assert_eq!(back, element);
}

#[test]
fn unknown_fields_are_ignored() {
    let json = serde_json::json!({
        "id": "e1", "kind": "box", "label": "A", "x": 0, "y": 0, "zoneColor": "red"
    });
    let element: Element<Kind, Props> = serde_json::from_value(json).unwrap();
    assert_eq!(element.props, Props::default());
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct TwoColors {
    fill: String,
    line: String,
}

impl Default for TwoColors {
    fn default() -> Self {
        Self {
            fill: "#ffffff".into(),
            line: "#000000".into(),
        }
    }
}

impl ColorScheme for TwoColors {
    const FIELDS: &'static [(&'static str, &'static str)] = &[("fill", "Fill"), ("line", "Line")];
}

#[test]
fn color_overrides_round_trip() {
    let mut overrides = BTreeMap::new();
    overrides.insert("line".to_owned(), "#FF0000".to_owned());
    overrides.insert("bogus".to_owned(), "#00ff00".to_owned());
    overrides.insert("fill".to_owned(), "red".to_owned());
    let colors = TwoColors::from_overrides(&overrides);
    assert_eq!(colors.line, "#ff0000");
    assert_eq!(colors.fill, "#ffffff");
    let expected: BTreeMap<String, String> = [("line".to_owned(), "#ff0000".to_owned())].into();
    assert_eq!(colors.overrides(), expected);
}

#[test]
fn type_ids_parse() {
    assert_eq!(
        DiagramTypeId::parse("deployed-component"),
        Some(DiagramTypeId::DeployedComponent)
    );
    assert_eq!(DiagramTypeId::parse("nope"), None);
    assert_eq!(DiagramTypeId::parse("c4"), Some(DiagramTypeId::C4));
    assert_eq!(DiagramTypeId::parse("c4-container"), None);
    assert_eq!(
        DiagramTypeId::parse("flowchart"),
        Some(DiagramTypeId::Flowchart)
    );
    assert_eq!(DiagramTypeId::Flowchart.label_with(None), "Flowchart");
    assert_eq!(
        DiagramTypeId::parse("sequence"),
        Some(DiagramTypeId::Sequence)
    );
    assert_eq!(
        DiagramTypeId::Sequence.arrow_noun().one_capitalized(),
        "Message"
    );
    assert_eq!(
        DiagramTypeId::parse("high-level-conceptual"),
        Some(DiagramTypeId::HighLevelConceptual)
    );
    assert_eq!(
        DiagramTypeId::HighLevelConceptual.label(),
        "Conceptual - High Level"
    );
    // A C4 diagram is named after its level, the first the default.
    let c4 = DiagramTypeId::C4;
    assert_eq!(c4.label_with(Some("container")), "C4 - Container");
    assert_eq!(c4.label_with(None), "C4 - Context");
    assert_eq!(c4.label_with(Some("nope")), "C4 - Context");
    assert_eq!(c4.arrow_noun().one_capitalized(), "Relationship");
    assert_eq!(
        DiagramTypeId::Physical.arrow_noun().many_capitalized(),
        "Arrows"
    );
    assert_eq!(DiagramTypeId::Physical.label_with(None), "Physical");
    assert!(DiagramTypeId::Conceptual.subtypes().is_empty());
    assert!(!DiagramTypeId::DeployedComponent.has_arrows());
}
