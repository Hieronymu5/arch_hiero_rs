//! Diagrams in a form that doesn't know about diagram types: the common columns of each element
//! and arrow, plus a JSON object of type-specific properties. This is what the store keeps and
//! what files and versions carry. Typed content converts to and from it through serde.

use std::collections::BTreeMap;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::model::{Connection, ConnectionId, DiagramMeta, Element, ElementId, LineWeight};

/// A named set of a diagram's elements, shown or hidden together, in the order the tags play.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DiagramTag {
    pub id: String,
    /// Unique within the diagram, ignoring case.
    pub name: String,
}

/// A named view of a diagram showing the elements of some of its tags, in the order the scenes
/// are stepped through.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DiagramScene {
    pub id: String,
    /// Unique within the diagram, ignoring case.
    pub name: String,
    /// The ids of the diagram's tags the scene shows, each once, at least one, in the order of
    /// the diagram's tags.
    pub tags: Vec<String>,
}

/// What a diagram is besides its elements and arrows that can change how they're drawn and
/// what they allow: its sub type, such as a C4 diagram's "dynamic", left out at its type's
/// first, and its type's own diagram-level fields, such as a C4 diagram's `compact` (see
/// [`DiagramTypeId::diagram_fields`](crate::model::DiagramTypeId::diagram_fields)).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiagramSettings {
    pub subtype: Option<String>,
    pub fields: BTreeMap<String, Value>,
}

impl DiagramSettings {
    /// Whether the diagram's sub type is `id`.
    pub fn is_subtype(&self, id: &str) -> bool {
        self.subtype.as_deref() == Some(id)
    }

    /// Whether its own field `key` is `true`, such as a C4 diagram's `compact`.
    pub fn flag(&self, key: &str) -> bool {
        self.fields.get(key).and_then(Value::as_bool) == Some(true)
    }
}

/// Keys that are columns of their own rather than properties.
const ELEMENT_KEYS: [&str; 9] = [
    "id",
    "kind",
    "label",
    "description",
    "parentId",
    "x",
    "y",
    "width",
    "height",
];
const CONNECTION_KEYS: [&str; 3] = ["id", "sourceId", "targetId"];

/// An element as stored: its common fields, and everything else in `props`.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredElement {
    pub id: ElementId,
    pub kind: String,
    pub label: String,
    pub description: Option<String>,
    pub parent_id: Option<ElementId>,
    pub x: f64,
    pub y: f64,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub props: Map<String, Value>,
}

/// An arrow as stored: its ends, and everything else in `props`.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredConnection {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    pub props: Map<String, Value>,
}

/// A diagram's elements and arrows, in order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredContent {
    pub elements: Vec<StoredElement>,
    pub connections: Vec<StoredConnection>,
}

/// A whole diagram as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredDiagram {
    pub meta: DiagramMeta,
    /// Colours that differ from the type's defaults.
    pub colors: BTreeMap<String, String>,
    /// How thick elements' lines are, when it differs from the type's default.
    pub line_weight: Option<LineWeight>,
    /// The kind of diagram within its type, such as a C4 diagram's level, when it isn't the
    /// type's first.
    pub subtype: Option<String>,
    /// The diagram's tags, in the order they play.
    pub tags: Vec<DiagramTag>,
    /// The diagram's scenes, in the order they're stepped through.
    pub scenes: Vec<DiagramScene>,
    /// The diagram-level fields its type has of its own, by the key a file names them with
    /// (see [`DiagramTypeId::diagram_fields`](crate::model::DiagramTypeId::diagram_fields)),
    /// such as a C4 diagram's `structurizrView`, kept as the file has them: each left out when
    /// unset. The store keeps them without knowing what they mean.
    pub fields: BTreeMap<String, Value>,
    pub content: StoredContent,
}

impl StoredDiagram {
    /// How thick elements' lines are drawn.
    pub fn line_weight(&self) -> LineWeight {
        self.line_weight
            .unwrap_or(self.meta.diagram_type.default_line_weight())
    }

    /// Sets how thick elements' lines are, keeping it only when it differs from the default.
    pub fn set_line_weight(&mut self, weight: LineWeight) {
        self.line_weight =
            (weight != self.meta.diagram_type.default_line_weight()).then_some(weight);
    }

    /// The diagram's sub type, such as "container", or the type's first; empty for a type
    /// without sub types.
    pub fn subtype(&self) -> &str {
        let ty = self.meta.diagram_type;
        self.subtype
            .as_deref()
            .filter(|s| ty.subtype(s).is_some())
            .or_else(|| ty.subtypes().first().map(|s| s.id))
            .unwrap_or_default()
    }

    /// Sets the sub type, keeping it only when it's one of the type's and not its first.
    pub fn set_subtype(&mut self, id: &str) {
        let ty = self.meta.diagram_type;
        self.subtype = (ty.subtype(id).is_some()
            && ty.subtypes().first().map(|s| s.id) != Some(id))
        .then(|| id.to_owned());
    }

    /// What the diagram is besides its content that changes how it's drawn and what it allows:
    /// its sub type and its type's own fields.
    pub fn settings(&self) -> DiagramSettings {
        DiagramSettings {
            subtype: self.subtype.clone(),
            fields: self.fields.clone(),
        }
    }

    /// Whether boolean diagram field `key` is turned on.
    pub fn flag(&self, key: &str) -> bool {
        self.fields.get(key) == Some(&Value::Bool(true))
    }

    /// Turns boolean diagram field `key` on (`true`) or off (removed).
    pub fn set_flag(&mut self, key: &str, on: bool) {
        if on {
            self.fields.insert(key.to_owned(), Value::Bool(true));
        } else {
            self.fields.remove(key);
        }
    }

    /// Sets diagram field `key` to the ids in `value`, in the order `known` has them.
    pub fn set_ids(&mut self, key: &str, value: &Value, known: &[&str]) {
        let listed = value.as_array().map_or(&[][..], Vec::as_slice);
        let ids: Vec<Value> = known
            .iter()
            .filter(|id| listed.iter().any(|v| v == *id))
            .map(|id| Value::from(*id))
            .collect();
        self.set_field(key, Value::Array(ids));
    }

    /// Sets a structured diagram field `key`, removing it when `value` is empty/null.
    pub fn set_field(&mut self, key: &str, value: Value) {
        if crate::field_rules::is_empty(&value) {
            self.fields.remove(key);
        } else {
            self.fields.insert(key.to_owned(), value);
        }
    }

    /// The type's name with the diagram's sub type, such as "C4 - Container".
    pub fn type_label(&self) -> String {
        self.meta.diagram_type.label_with(self.subtype.as_deref())
    }
}

/// Why JSON couldn't be read as a diagram's content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentError(pub String);

impl std::fmt::Display for ContentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ContentError {}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

fn number(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64)
}

fn json_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9e15 {
        Value::from(value as i64)
    } else {
        Value::from(value)
    }
}

impl StoredElement {
    /// Reads an element from its flat JSON object, as in a diagram file.
    pub fn from_json(value: &Value) -> Result<Self, ContentError> {
        let bad = || ContentError("An element is incomplete or damaged.".into());
        let object = value.as_object().ok_or_else(bad)?;
        let get = |key: &str| object.get(key);
        let props = object
            .iter()
            .filter(|(key, _)| !ELEMENT_KEYS.contains(&key.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Ok(Self {
            id: ElementId(get("id").and_then(text).ok_or_else(bad)?),
            kind: get("kind").and_then(text).ok_or_else(bad)?,
            label: get("label")
                .and_then(Value::as_str)
                .ok_or_else(bad)?
                .to_owned(),
            description: get("description")
                .and_then(Value::as_str)
                .map(str::to_owned),
            parent_id: get("parentId").and_then(text).map(ElementId),
            x: number(get("x")).ok_or_else(bad)?,
            y: number(get("y")).ok_or_else(bad)?,
            width: number(get("width")),
            height: number(get("height")),
            props,
        })
    }

    /// The flat JSON object, as in a diagram file.
    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        object.insert("id".into(), Value::from(self.id.0.clone()));
        object.insert("kind".into(), Value::from(self.kind.clone()));
        object.insert("label".into(), Value::from(self.label.clone()));
        if let Some(description) = &self.description {
            object.insert("description".into(), Value::from(description.clone()));
        }
        if let Some(parent) = &self.parent_id {
            object.insert("parentId".into(), Value::from(parent.0.clone()));
        }
        for (key, value) in &self.props {
            object.insert(key.clone(), value.clone());
        }
        if let Some(width) = self.width {
            object.insert("width".into(), json_number(width));
        }
        if let Some(height) = self.height {
            object.insert("height".into(), json_number(height));
        }
        object.insert("x".into(), json_number(self.x));
        object.insert("y".into(), json_number(self.y));
        Value::Object(object)
    }

    /// The element as a diagram type's typed element.
    pub fn to_typed<K: DeserializeOwned, P: DeserializeOwned>(
        &self,
    ) -> Result<Element<K, P>, ContentError> {
        serde_json::from_value(self.to_json()).map_err(|error| {
            ContentError(format!(
                "The element “{}” ({}) can't be read: {error}.",
                self.label, self.kind
            ))
        })
    }

    pub fn from_typed<K: Serialize, P: Serialize>(element: &Element<K, P>) -> Self {
        let value = serde_json::to_value(element).expect("elements serialise");
        Self::from_json(&value).expect("serialised elements read back")
    }
}

impl StoredConnection {
    pub fn from_json(value: &Value) -> Result<Self, ContentError> {
        let bad = || ContentError("An arrow is incomplete or damaged.".into());
        let object = value.as_object().ok_or_else(bad)?;
        let get = |key: &str| object.get(key);
        let props = object
            .iter()
            .filter(|(key, _)| !CONNECTION_KEYS.contains(&key.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Ok(Self {
            id: ConnectionId(get("id").and_then(text).ok_or_else(bad)?),
            source_id: ElementId(get("sourceId").and_then(text).ok_or_else(bad)?),
            target_id: ElementId(get("targetId").and_then(text).ok_or_else(bad)?),
            props,
        })
    }

    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        object.insert("id".into(), Value::from(self.id.0.clone()));
        object.insert("sourceId".into(), Value::from(self.source_id.0.clone()));
        object.insert("targetId".into(), Value::from(self.target_id.0.clone()));
        for (key, value) in &self.props {
            object.insert(key.clone(), value.clone());
        }
        Value::Object(object)
    }

    pub fn to_typed<A: DeserializeOwned>(&self) -> Result<Connection<A>, ContentError> {
        serde_json::from_value(self.to_json())
            .map_err(|error| ContentError(format!("An arrow can't be read: {error}.")))
    }

    pub fn from_typed<A: Serialize>(connection: &Connection<A>) -> Self {
        let value = serde_json::to_value(connection).expect("arrows serialise");
        Self::from_json(&value).expect("serialised arrows read back")
    }
}

impl StoredContent {
    /// The content as typed elements and arrows.
    #[expect(clippy::type_complexity, reason = "a pair of typed lists")]
    pub fn to_typed<K, P, A>(
        &self,
    ) -> Result<(Vec<Element<K, P>>, Vec<Connection<A>>), ContentError>
    where
        K: DeserializeOwned,
        P: DeserializeOwned,
        A: DeserializeOwned,
    {
        let elements = self
            .elements
            .iter()
            .map(StoredElement::to_typed)
            .collect::<Result<_, _>>()?;
        let connections = self
            .connections
            .iter()
            .map(StoredConnection::to_typed)
            .collect::<Result<_, _>>()?;
        Ok((elements, connections))
    }

    pub fn from_typed<K: Serialize, P: Serialize, A: Serialize>(
        elements: &[Element<K, P>],
        connections: &[Connection<A>],
    ) -> Self {
        Self {
            elements: elements.iter().map(StoredElement::from_typed).collect(),
            connections: connections
                .iter()
                .map(StoredConnection::from_typed)
                .collect(),
        }
    }
}

/// `value` as JSON with object keys sorted and numbers in their shortest form, so equal
/// content always gives the same text, whatever order maps were built in.
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => out.push_str(&crate::geometry::fmt_num(f)),
            _ => out.push_str(&n.to_string()),
        },
        Value::String(s) => out.push_str(&serde_json::to_string(s).expect("strings serialise")),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).expect("keys serialise"));
                out.push(':');
                write_canonical(&map[key], out);
            }
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn elements_split_common_fields_from_props() {
        let json = json!({
            "id": "e1", "kind": "server", "label": "Web", "parentId": "z1",
            "serverType": "container", "instanceCount": 3, "x": 40, "y": 60
        });
        let element = StoredElement::from_json(&json).unwrap();
        assert_eq!(element.kind, "server");
        assert_eq!(element.parent_id, Some(ElementId::from("z1")));
        assert_eq!(element.props.len(), 2);
        assert_eq!(element.to_json(), json);
    }

    #[test]
    fn incomplete_elements_are_rejected() {
        assert!(
            StoredElement::from_json(&json!({"id": "", "kind": "a", "label": "", "x": 0, "y": 0}))
                .is_err()
        );
        assert!(
            StoredElement::from_json(&json!({"id": "a", "kind": "a", "label": "", "x": 0}))
                .is_err()
        );
        assert!(StoredConnection::from_json(&json!({"id": "c", "sourceId": "a"})).is_err());
    }

    #[test]
    fn canonical_json_sorts_keys() {
        let a = json!({"b": 1, "a": [1.5, {"d": true, "c": null}]});
        assert_eq!(
            canonical_json(&a),
            r#"{"a":[1.5,{"c":null,"d":true}],"b":1}"#
        );
        assert_eq!(canonical_json(&json!(40.0)), "40");
    }
}
