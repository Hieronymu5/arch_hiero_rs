//! Reads and writes a Structurizr workspace's JSON form (`workspace.json`), as Structurizr
//! writes it and as its older versions did, following the prototype's `workspace-json.ts`.
//!
//! Reading is forgiving where it can be and strict where it must be. Fields Structurizr no
//! longer writes, or that aren't known here, such as `defaultTags`, `branding`, or a Graphviz
//! layout, are left out and listed, as are values from newer versions, such as a shape this
//! version doesn't have. A number where text belongs, such as an older file's `instances: 2`,
//! is read as text. `null` reads as left out. What can't be read, such as a person without a
//! name or a relationship to an element that isn't there, is refused with the path to it, such
//! as `model.people[0].name`.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::{Map, Number, Value};

use super::workspace::{
    ColorScheme, DeploymentNode, DocumentFormat, Element, FilterMode, IconPosition,
    InteractionStyle, LineStyle, Location, MetadataSymbols, ModelView, PaperSize, RankDirection,
    Relationship, Role, Routing, Scope, Shape, ViewSortOrder, Views, Visibility, Workspace,
};

/// Why a workspace's JSON couldn't be read: the message names where, and what's wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError(pub String);

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for JsonError {}

/// A workspace read from JSON, with what was left out of it.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceRead {
    pub workspace: Workspace,
    /// What was left out, each once, in the order found: fields, such as
    /// `model.people[].defaultTags`, and values, such as
    /// `views.configuration.styles.elements[].shape = "Octagon"`. List items are written `[]`,
    /// so a field left out of every item is listed once.
    pub ignored: Vec<String>,
}

/// The workspace in `text`, a Structurizr `workspace.json`, or why it isn't one or can't be
/// read, as a message to show.
pub fn read_workspace_json(text: &str) -> Result<WorkspaceRead, JsonError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let parsed: Value =
        serde_json::from_str(text).map_err(|_| JsonError("The file isn’t valid JSON.".into()))?;
    if !parsed
        .as_object()
        .is_some_and(|o| o.contains_key("model") || o.contains_key("views"))
    {
        return Err(JsonError(
            "The file isn’t a Structurizr workspace: it has no model and no views.".into(),
        ));
    }
    let mut ignored = Ignored::default();
    let root = At {
        path: String::new(),
        pattern: String::new(),
    };
    let kept = read(&parsed, &SPECS.workspace, &root, &mut ignored)?.unwrap_or_default();
    let mut workspace: Workspace = serde_json::from_value(kept.clone())
        .map_err(|e| JsonError(format!("The workspace can’t be read: {e}.")))?;
    // Every field the spec keeps has a place in the workspace's types, so none is lost.
    debug_assert_eq!(
        whole_numbers(serde_json::to_value(&workspace).unwrap_or_default()),
        whole_numbers(kept),
        "a field the spec keeps has no place in the workspace's types"
    );
    check_references(&mut workspace, &mut ignored)?;
    Ok(WorkspaceRead {
        workspace,
        ignored: ignored.0,
    })
}

/// `workspace` as a `workspace.json`, as Structurizr writes one: indented by two spaces, each
/// object's keys in alphabetical order, so the same workspace is always written the same.
pub fn write_workspace_json(workspace: &Workspace) -> String {
    let value = serde_json::to_value(workspace).unwrap_or_default();
    let mut text = serde_json::to_string_pretty(&whole_numbers(value)).unwrap_or_default();
    text.push('\n');
    text
}

/// `value` with each whole number written without a fraction, as JavaScript writes them.
/// serde_json's maps are sorted by key, so the keys come out in alphabetical order.
pub fn whole_numbers(value: Value) -> Value {
    match value {
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 9.0e15 => {
                Value::Number(Number::from(f as i64))
            }
            _ => Value::Number(n),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(whole_numbers).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, whole_numbers(v)))
                .collect(),
        ),
        other => other,
    }
}

// What a workspace's JSON can hold.

/// What a value can be: `Text` (also read from a number), a `Number`, a `Boolean`, `TextMap`
/// (name and text pairs, such as properties), one of some values, a list of something, an
/// object with fields, of which some are required, or, for a deployment node, which nests,
/// the deployment node's own.
enum Spec {
    Text,
    Number,
    Boolean,
    TextMap,
    OneOf(&'static [&'static str]),
    List(Box<Spec>),
    Object(ObjectSpec),
    DeploymentNode,
}

struct ObjectSpec {
    fields: Vec<(&'static str, Spec)>,
    required: &'static [&'static str],
}

impl ObjectSpec {
    fn field(&self, key: &str) -> Option<&Spec> {
        self.fields.iter().find(|(k, _)| *k == key).map(|(_, s)| s)
    }
}

fn list(spec: Spec) -> Spec {
    Spec::List(Box::new(spec))
}

fn object(fields: Vec<(&'static str, Spec)>, required: &'static [&'static str]) -> Spec {
    Spec::Object(ObjectSpec { fields, required })
}

/// `base`'s fields, then `more`.
fn with(
    base: fn() -> Vec<(&'static str, Spec)>,
    more: Vec<(&'static str, Spec)>,
) -> Vec<(&'static str, Spec)> {
    let mut fields = base();
    fields.extend(more);
    fields
}

fn perspective() -> Spec {
    object(
        vec![
            ("name", Spec::Text),
            ("description", Spec::Text),
            ("value", Spec::Text),
            ("url", Spec::Text),
        ],
        &["name"],
    )
}

/// What every element and relationship has.
fn model_item() -> Vec<(&'static str, Spec)> {
    vec![
        ("id", Spec::Text),
        ("tags", Spec::Text),
        ("url", Spec::Text),
        ("properties", Spec::TextMap),
        ("perspectives", list(perspective())),
    ]
}

fn relationship() -> Spec {
    object(
        with(
            model_item,
            vec![
                ("sourceId", Spec::Text),
                ("destinationId", Spec::Text),
                ("description", Spec::Text),
                ("technology", Spec::Text),
                ("interactionStyle", Spec::OneOf(InteractionStyle::VALUES)),
                ("linkedRelationshipId", Spec::Text),
            ],
        ),
        &["id", "sourceId", "destinationId"],
    )
}

/// What every element has.
fn element() -> Vec<(&'static str, Spec)> {
    with(
        model_item,
        vec![
            ("name", Spec::Text),
            ("description", Spec::Text),
            ("relationships", list(relationship())),
        ],
    )
}

fn documentation() -> Spec {
    let format = || Spec::OneOf(DocumentFormat::VALUES);
    object(
        vec![
            (
                "sections",
                list(object(
                    vec![
                        ("filename", Spec::Text),
                        ("title", Spec::Text),
                        ("elementId", Spec::Text),
                        ("order", Spec::Number),
                        ("format", format()),
                        ("content", Spec::Text),
                    ],
                    &[],
                )),
            ),
            (
                "decisions",
                list(object(
                    vec![
                        ("id", Spec::Text),
                        ("elementId", Spec::Text),
                        ("title", Spec::Text),
                        ("date", Spec::Text),
                        ("status", Spec::Text),
                        ("format", format()),
                        ("content", Spec::Text),
                        (
                            "links",
                            list(object(
                                vec![("id", Spec::Text), ("description", Spec::Text)],
                                &["id"],
                            )),
                        ),
                    ],
                    &["id"],
                )),
            ),
            (
                "images",
                list(object(
                    vec![
                        ("name", Spec::Text),
                        ("content", Spec::Text),
                        ("type", Spec::Text),
                    ],
                    &["name", "content"],
                )),
            ),
        ],
        &[],
    )
}

/// What a deployed instance has. It has no name of its own: it's named after what it is.
fn instance() -> Vec<(&'static str, Spec)> {
    with(
        element,
        vec![
            ("environment", Spec::Text),
            ("group", Spec::Text),
            ("instanceId", Spec::Number),
            ("deploymentGroups", list(Spec::Text)),
            (
                "healthChecks",
                list(object(
                    vec![
                        ("name", Spec::Text),
                        ("url", Spec::Text),
                        ("interval", Spec::Number),
                        ("timeout", Spec::Number),
                        ("headers", Spec::TextMap),
                    ],
                    &["name", "url"],
                )),
            ),
        ],
    )
}

fn deployment_node() -> Spec {
    let mut system_instance = instance();
    system_instance.push(("softwareSystemId", Spec::Text));
    let mut container_instance = instance();
    container_instance.push(("containerId", Spec::Text));
    object(
        with(
            element,
            vec![
                ("environment", Spec::Text),
                ("group", Spec::Text),
                ("technology", Spec::Text),
                ("instances", Spec::Text),
                ("children", list(Spec::DeploymentNode)),
                (
                    "infrastructureNodes",
                    list(object(
                        with(
                            element,
                            vec![
                                ("environment", Spec::Text),
                                ("group", Spec::Text),
                                ("technology", Spec::Text),
                            ],
                        ),
                        &["id", "name"],
                    )),
                ),
                (
                    "softwareSystemInstances",
                    list(object(system_instance, &["id", "softwareSystemId"])),
                ),
                (
                    "containerInstances",
                    list(object(container_instance, &["id", "containerId"])),
                ),
                ("deploymentGroups", list(Spec::Text)),
            ],
        ),
        &["id", "name"],
    )
}

fn model() -> Spec {
    let groupable = |more: Vec<(&'static str, Spec)>| {
        let mut fields = element();
        fields.push(("group", Spec::Text));
        fields.extend(more);
        object(fields, &["id", "name"])
    };
    let component = groupable(vec![
        ("technology", Spec::Text),
        ("documentation", documentation()),
    ]);
    let container = groupable(vec![
        ("technology", Spec::Text),
        ("components", list(component)),
        ("documentation", documentation()),
    ]);
    object(
        vec![
            ("properties", Spec::TextMap),
            ("enterprise", object(vec![("name", Spec::Text)], &["name"])),
            (
                "people",
                list(groupable(vec![("location", Spec::OneOf(Location::VALUES))])),
            ),
            (
                "softwareSystems",
                list(groupable(vec![
                    ("location", Spec::OneOf(Location::VALUES)),
                    ("containers", list(container)),
                    ("documentation", documentation()),
                ])),
            ),
            (
                "customElements",
                list(groupable(vec![("metadata", Spec::Text)])),
            ),
            ("deploymentNodes", list(Spec::DeploymentNode)),
        ],
        &[],
    )
}

/// What every view has.
fn view() -> Vec<(&'static str, Spec)> {
    vec![
        ("key", Spec::Text),
        ("generatedKey", Spec::Boolean),
        ("order", Spec::Number),
        ("name", Spec::Text),
        ("title", Spec::Text),
        ("description", Spec::Text),
        ("properties", Spec::TextMap),
    ]
}

/// What every view of the model's elements has.
fn model_view() -> Vec<(&'static str, Spec)> {
    with(
        view,
        vec![
            ("softwareSystemId", Spec::Text),
            ("paperSize", Spec::OneOf(PaperSize::VALUES)),
            (
                "dimensions",
                object(
                    vec![("width", Spec::Number), ("height", Spec::Number)],
                    &["width", "height"],
                ),
            ),
            (
                "automaticLayout",
                object(
                    vec![
                        ("rankDirection", Spec::OneOf(RankDirection::VALUES)),
                        ("rankSeparation", Spec::Number),
                        ("nodeSeparation", Spec::Number),
                        ("edgeSeparation", Spec::Number),
                        ("vertices", Spec::Boolean),
                    ],
                    &[],
                ),
            ),
            (
                "elements",
                list(object(
                    vec![("id", Spec::Text), ("x", Spec::Number), ("y", Spec::Number)],
                    &["id"],
                )),
            ),
            (
                "relationships",
                list(object(
                    vec![
                        ("id", Spec::Text),
                        ("description", Spec::Text),
                        ("order", Spec::Text),
                        ("response", Spec::Boolean),
                        (
                            "vertices",
                            list(object(
                                vec![("x", Spec::Number), ("y", Spec::Number)],
                                &["x", "y"],
                            )),
                        ),
                        ("routing", Spec::OneOf(Routing::VALUES)),
                        ("jump", Spec::Boolean),
                        ("position", Spec::Number),
                        ("url", Spec::Text),
                        ("properties", Spec::TextMap),
                    ],
                    &["id"],
                )),
            ),
            (
                "animations",
                list(object(
                    vec![
                        ("order", Spec::Number),
                        ("elements", list(Spec::Text)),
                        ("relationships", list(Spec::Text)),
                    ],
                    &["order"],
                )),
            ),
        ],
    )
}

fn style() -> Vec<(&'static str, Spec)> {
    vec![
        ("tag", Spec::Text),
        ("colorScheme", Spec::OneOf(ColorScheme::VALUES)),
        ("properties", Spec::TextMap),
    ]
}

fn views() -> Spec {
    let model_view_with = |more: Vec<(&'static str, Spec)>, required: &'static [&'static str]| {
        list(object(with(model_view, more), required))
    };
    let element_style = object(
        with(
            style,
            vec![
                ("shape", Spec::OneOf(Shape::VALUES)),
                ("background", Spec::Text),
                ("stroke", Spec::Text),
                ("strokeWidth", Spec::Number),
                ("color", Spec::Text),
                ("border", Spec::OneOf(LineStyle::VALUES)),
                ("opacity", Spec::Number),
                ("width", Spec::Number),
                ("height", Spec::Number),
                ("fontSize", Spec::Number),
                ("icon", Spec::Text),
                ("iconPosition", Spec::OneOf(IconPosition::VALUES)),
                ("metadata", Spec::Boolean),
                ("description", Spec::Boolean),
            ],
        ),
        &["tag"],
    );
    let relationship_style = object(
        with(
            style,
            vec![
                ("thickness", Spec::Number),
                ("color", Spec::Text),
                ("dashed", Spec::Boolean),
                ("style", Spec::OneOf(LineStyle::VALUES)),
                ("routing", Spec::OneOf(Routing::VALUES)),
                ("jump", Spec::Boolean),
                ("fontSize", Spec::Number),
                ("width", Spec::Number),
                ("position", Spec::Number),
                ("opacity", Spec::Number),
                ("metadata", Spec::Boolean),
                ("description", Spec::Boolean),
            ],
        ),
        &["tag"],
    );
    let terminology = object(
        [
            "enterprise",
            "person",
            "softwareSystem",
            "container",
            "component",
            "code",
            "deploymentNode",
            "infrastructureNode",
            "relationship",
        ]
        .into_iter()
        .map(|k| (k, Spec::Text))
        .collect(),
        &[],
    );
    object(
        vec![
            (
                "systemLandscapeViews",
                model_view_with(vec![("enterpriseBoundaryVisible", Spec::Boolean)], &["key"]),
            ),
            (
                "systemContextViews",
                model_view_with(
                    vec![("enterpriseBoundaryVisible", Spec::Boolean)],
                    &["key", "softwareSystemId"],
                ),
            ),
            (
                "containerViews",
                model_view_with(
                    vec![("externalSoftwareSystemBoundariesVisible", Spec::Boolean)],
                    &["key", "softwareSystemId"],
                ),
            ),
            (
                "componentViews",
                model_view_with(
                    vec![
                        ("containerId", Spec::Text),
                        ("externalContainerBoundariesVisible", Spec::Boolean),
                    ],
                    &["key", "containerId"],
                ),
            ),
            (
                "dynamicViews",
                model_view_with(
                    vec![
                        ("elementId", Spec::Text),
                        ("externalBoundariesVisible", Spec::Boolean),
                    ],
                    &["key"],
                ),
            ),
            (
                "deploymentViews",
                model_view_with(vec![("environment", Spec::Text)], &["key", "environment"]),
            ),
            (
                "filteredViews",
                list(object(
                    with(
                        view,
                        vec![
                            ("baseViewKey", Spec::Text),
                            ("mode", Spec::OneOf(FilterMode::VALUES)),
                            ("tags", list(Spec::Text)),
                        ],
                    ),
                    &["key", "baseViewKey", "mode"],
                )),
            ),
            ("customViews", model_view_with(vec![], &["key"])),
            (
                "imageViews",
                list(object(
                    with(
                        view,
                        vec![
                            ("elementId", Spec::Text),
                            ("content", Spec::Text),
                            ("contentLight", Spec::Text),
                            ("contentDark", Spec::Text),
                            ("contentType", Spec::Text),
                        ],
                    ),
                    &["key"],
                )),
            ),
            (
                "configuration",
                object(
                    vec![
                        (
                            "styles",
                            object(
                                vec![
                                    ("elements", list(element_style)),
                                    ("relationships", list(relationship_style)),
                                ],
                                &[],
                            ),
                        ),
                        ("themes", list(Spec::Text)),
                        ("terminology", terminology),
                        ("metadataSymbols", Spec::OneOf(MetadataSymbols::VALUES)),
                        ("defaultView", Spec::Text),
                        ("lastSavedView", Spec::Text),
                        ("viewSortOrder", Spec::OneOf(ViewSortOrder::VALUES)),
                        ("properties", Spec::TextMap),
                    ],
                    &[],
                ),
            ),
        ],
        &[],
    )
}

fn workspace() -> Spec {
    object(
        vec![
            ("id", Spec::Number),
            ("name", Spec::Text),
            ("description", Spec::Text),
            ("version", Spec::Text),
            ("thumbnail", Spec::Text),
            ("lastModifiedDate", Spec::Text),
            ("lastModifiedUser", Spec::Text),
            ("lastModifiedAgent", Spec::Text),
            ("properties", Spec::TextMap),
            (
                "configuration",
                object(
                    vec![
                        ("scope", Spec::OneOf(Scope::VALUES)),
                        ("visibility", Spec::OneOf(Visibility::VALUES)),
                        (
                            "users",
                            list(object(
                                vec![
                                    ("username", Spec::Text),
                                    ("role", Spec::OneOf(Role::VALUES)),
                                ],
                                &["username", "role"],
                            )),
                        ),
                    ],
                    &[],
                ),
            ),
            ("model", model()),
            ("views", views()),
            ("documentation", documentation()),
        ],
        &[],
    )
}

/// The workspace's spec, and the deployment node's, which nests in itself.
struct Specs {
    workspace: Spec,
    deployment_node: Spec,
}

static SPECS: LazyLock<Specs> = LazyLock::new(|| Specs {
    workspace: workspace(),
    deployment_node: deployment_node(),
});

// Reading.

/// What's been left out, each once, in the order found.
#[derive(Default)]
struct Ignored(Vec<String>);

impl Ignored {
    fn add(&mut self, what: String) {
        if !self.0.contains(&what) {
            self.0.push(what);
        }
    }
}

/// Where a value is: its `path`, such as `model.people[0].name`, and its `pattern`, the same
/// with each list index written `[]`, which is how what's left out is listed.
struct At {
    path: String,
    pattern: String,
}

impl At {
    fn field(&self, key: &str) -> Self {
        let join = |base: &str| {
            if base.is_empty() {
                key.to_owned()
            } else {
                format!("{base}.{key}")
            }
        };
        Self {
            path: join(&self.path),
            pattern: join(&self.pattern),
        }
    }

    fn item(&self, index: usize) -> Self {
        Self {
            path: format!("{}[{index}]", self.path),
            pattern: format!("{}[]", self.pattern),
        }
    }

    fn fail<T>(&self, problem: &str) -> Result<T, JsonError> {
        let path = if self.path.is_empty() {
            "The workspace"
        } else {
            &self.path
        };
        Err(JsonError(format!("{path} {problem}.")))
    }
}

/// A number as JavaScript writes it as text: "2", or "2.5".
fn number_text(n: &Number) -> String {
    match (n.as_i64(), n.as_u64(), n.as_f64()) {
        (Some(i), _, _) => i.to_string(),
        (_, Some(u), _) => u.to_string(),
        (_, _, Some(f)) if f.fract() == 0.0 && f.abs() < 1e21 => format!("{f:.0}"),
        (_, _, Some(f)) => f.to_string(),
        _ => n.to_string(),
    }
}

/// `value` read as `spec` says, keeping only what it knows: `None` when it's `null`, or a value
/// this version doesn't know. Adds what it leaves out to `ignored`, and fails when the value
/// can't be read.
fn read(
    value: &Value,
    spec: &Spec,
    at: &At,
    ignored: &mut Ignored,
) -> Result<Option<Value>, JsonError> {
    if value.is_null() {
        return Ok(None);
    }
    let kept = match spec {
        Spec::DeploymentNode => return read(value, &SPECS.deployment_node, at, ignored),
        Spec::Text => match value {
            Value::String(_) => value.clone(),
            Value::Number(n) => Value::String(number_text(n)),
            _ => return at.fail("must be text"),
        },
        Spec::Number => match value {
            Value::Number(_) => value.clone(),
            _ => return at.fail("must be a number"),
        },
        Spec::Boolean => match value {
            Value::Bool(_) => value.clone(),
            _ => return at.fail("must be true or false"),
        },
        Spec::TextMap => read_text_map(value, at)?,
        Spec::OneOf(values) => {
            let Value::String(text) = value else {
                return at.fail(&format!("must be one of: {}", values.join(", ")));
            };
            if !values.contains(&text.as_str()) {
                // A value from a newer version, say: what it was set to is lost, not the
                // workspace.
                ignored.add(format!("{} = {value}", at.pattern));
                return Ok(None);
            }
            value.clone()
        }
        Spec::List(each) => {
            let Value::Array(items) = value else {
                return at.fail("must be a list");
            };
            let mut kept = Vec::new();
            for (index, item) in items.iter().enumerate() {
                if let Some(item) = read(item, each, &at.item(index), ignored)? {
                    kept.push(item);
                }
            }
            Value::Array(kept)
        }
        Spec::Object(spec) => read_object(value, spec, at, ignored)?,
    };
    Ok(Some(kept))
}

fn read_object(
    value: &Value,
    spec: &ObjectSpec,
    at: &At,
    ignored: &mut Ignored,
) -> Result<Value, JsonError> {
    let Value::Object(fields) = value else {
        return at.fail("must be an object");
    };
    let mut result = Map::new();
    for (key, each) in fields {
        let Some(field) = spec.field(key) else {
            ignored.add(at.field(key).pattern);
            continue;
        };
        if let Some(kept) = read(each, field, &at.field(key), ignored)? {
            result.insert(key.clone(), kept);
        }
    }
    for key in spec.required {
        match result.get(*key) {
            None => return at.field(key).fail("is missing"),
            Some(Value::String(s)) if s.is_empty() => return at.field(key).fail("is missing"),
            _ => {}
        }
    }
    Ok(Value::Object(result))
}

/// Name and value pairs, such as properties: each value text, or a number or true or false.
fn read_text_map(value: &Value, at: &At) -> Result<Value, JsonError> {
    let Value::Object(fields) = value else {
        return at.fail("must be an object");
    };
    let mut result = Map::new();
    for (key, each) in fields {
        let text = match each {
            Value::Null => continue,
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => number_text(n),
            _ => {
                let quoted = Value::String(key.clone());
                return At {
                    path: format!("{}[{quoted}]", at.path),
                    pattern: String::new(),
                }
                .fail("must be text");
            }
        };
        result.insert(key.clone(), Value::String(text));
    }
    Ok(Value::Object(result))
}

// Checking that what refers to something refers to something that's there.

/// What a model element or relationship is, by the list it's in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Person,
    SoftwareSystem,
    Container,
    Component,
    CustomElement,
    DeploymentNode,
    InfrastructureNode,
    SoftwareSystemInstance,
    ContainerInstance,
    Relationship,
}

impl Kind {
    const ELEMENTS: &[Self] = &[
        Self::Person,
        Self::SoftwareSystem,
        Self::Container,
        Self::Component,
        Self::CustomElement,
        Self::DeploymentNode,
        Self::InfrastructureNode,
        Self::SoftwareSystemInstance,
        Self::ContainerInstance,
    ];

    /// Such as "a container" or "an infrastructure node".
    fn with_article(self) -> &'static str {
        match self {
            Self::Person => "a person",
            Self::SoftwareSystem => "a software system",
            Self::Container => "a container",
            Self::Component => "a component",
            Self::CustomElement => "a custom element",
            Self::DeploymentNode => "a deployment node",
            Self::InfrastructureNode => "an infrastructure node",
            Self::SoftwareSystemInstance => "a software system instance",
            Self::ContainerInstance => "a container instance",
            Self::Relationship => "a relationship",
        }
    }
}

/// Every id in the model, with what it is and where.
#[derive(Default)]
struct Items {
    found: HashMap<String, (Kind, String)>,
    relationships: Vec<(Relationship, String)>,
    /// What each instance is an instance of, with what it must be and where it's said.
    instances_of: Vec<(String, Kind, String)>,
}

impl Items {
    fn add(&mut self, id: &str, kind: Kind, path: String) -> Result<(), JsonError> {
        if let Some((_, before)) = self.found.get(id) {
            return Err(JsonError(format!(
                "{path}: the id {} is already used by {before}.",
                quote(id)
            )));
        }
        self.found.insert(id.to_owned(), (kind, path));
        Ok(())
    }

    fn add_element(
        &mut self,
        id: &str,
        relationships: Option<&Vec<Relationship>>,
        kind: Kind,
        path: &str,
    ) -> Result<(), JsonError> {
        self.add(id, kind, path.to_owned())?;
        for (i, r) in relationships.into_iter().flatten().enumerate() {
            let at = format!("{path}.relationships[{i}]");
            self.add(&r.item.id, Kind::Relationship, at.clone())?;
            self.relationships.push((r.clone(), at));
        }
        Ok(())
    }

    fn element(&mut self, e: &Element, kind: Kind, path: &str) -> Result<(), JsonError> {
        self.add_element(&e.item.id, e.relationships.as_ref(), kind, path)
    }

    fn node(&mut self, node: &DeploymentNode, at: &str) -> Result<(), JsonError> {
        self.element(&node.element, Kind::DeploymentNode, at)?;
        for (i, e) in node.infrastructure_nodes.iter().flatten().enumerate() {
            self.element(
                &e.element,
                Kind::InfrastructureNode,
                &format!("{at}.infrastructureNodes[{i}]"),
            )?;
        }
        for (i, e) in node.software_system_instances.iter().flatten().enumerate() {
            let at = format!("{at}.softwareSystemInstances[{i}]");
            let instance = &e.instance;
            self.add_element(
                &instance.item.id,
                instance.relationships.as_ref(),
                Kind::SoftwareSystemInstance,
                &at,
            )?;
            self.instances_of.push((
                e.software_system_id.clone(),
                Kind::SoftwareSystem,
                format!("{at}.softwareSystemId"),
            ));
        }
        for (i, e) in node.container_instances.iter().flatten().enumerate() {
            let at = format!("{at}.containerInstances[{i}]");
            let instance = &e.instance;
            self.add_element(
                &instance.item.id,
                instance.relationships.as_ref(),
                Kind::ContainerInstance,
                &at,
            )?;
            self.instances_of.push((
                e.container_id.clone(),
                Kind::Container,
                format!("{at}.containerId"),
            ));
        }
        for (i, child) in node.children.iter().flatten().enumerate() {
            self.node(child, &format!("{at}.children[{i}]"))?;
        }
        Ok(())
    }

    /// Fails unless `id` is one of `kinds`, saying where it's referred to from.
    fn expect(&self, id: Option<&str>, kinds: &[Kind], at: &str) -> Result<(), JsonError> {
        let Some(id) = id else {
            return Ok(());
        };
        if self
            .found
            .get(id)
            .is_some_and(|(kind, _)| kinds.contains(kind))
        {
            return Ok(());
        }
        let what = if kinds.len() == 1 {
            kinds[0].with_article()
        } else {
            "an element"
        };
        Err(JsonError(format!("{at}: {} isn’t {what}.", quote(id))))
    }
}

/// `text` in double quotes, as JSON writes it.
fn quote(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// Fails when an id is used twice, or a relationship, instance, view, or animation refers to an
/// element, relationship, or view that isn't there, or that's the wrong kind. A default view
/// that isn't there is left out, and listed in `ignored`, as Structurizr opens the first view.
fn check_references(workspace: &mut Workspace, ignored: &mut Ignored) -> Result<(), JsonError> {
    let mut items = Items::default();
    if let Some(model) = &workspace.model {
        for (i, e) in model.people.iter().flatten().enumerate() {
            items.element(&e.element, Kind::Person, &format!("model.people[{i}]"))?;
        }
        for (i, e) in model.custom_elements.iter().flatten().enumerate() {
            items.element(
                &e.element,
                Kind::CustomElement,
                &format!("model.customElements[{i}]"),
            )?;
        }
        for (i, system) in model.software_systems.iter().flatten().enumerate() {
            let at = format!("model.softwareSystems[{i}]");
            items.element(&system.element, Kind::SoftwareSystem, &at)?;
            for (j, container) in system.containers.iter().flatten().enumerate() {
                let at = format!("{at}.containers[{j}]");
                items.element(&container.element, Kind::Container, &at)?;
                for (k, component) in container.components.iter().flatten().enumerate() {
                    items.element(
                        &component.element,
                        Kind::Component,
                        &format!("{at}.components[{k}]"),
                    )?;
                }
            }
        }
        for (i, node) in model.deployment_nodes.iter().flatten().enumerate() {
            items.node(node, &format!("model.deploymentNodes[{i}]"))?;
        }
    }
    for (r, at) in &items.relationships {
        items.expect(
            Some(&r.source_id),
            Kind::ELEMENTS,
            &format!("{at}.sourceId"),
        )?;
        items.expect(
            Some(&r.destination_id),
            Kind::ELEMENTS,
            &format!("{at}.destinationId"),
        )?;
        items.expect(
            r.linked_relationship_id.as_deref(),
            &[Kind::Relationship],
            &format!("{at}.linkedRelationshipId"),
        )?;
    }
    for (id, kind, at) in &items.instances_of {
        items.expect(Some(id), &[*kind], at)?;
    }
    if let Some(views) = &mut workspace.views {
        check_views(views, &items, ignored)?;
    }
    Ok(())
}

/// The views' keys, each with where it is, and those of static views, which a filtered view
/// can be of.
#[derive(Default)]
struct Keys {
    all: HashMap<String, String>,
    statics: Vec<String>,
}

impl Keys {
    fn add(&mut self, key: &str, at: &str, is_static: bool) -> Result<(), JsonError> {
        if let Some(before) = self.all.get(key) {
            return Err(JsonError(format!(
                "{at}: the key {} is already used by {before}.",
                quote(key)
            )));
        }
        self.all.insert(key.to_owned(), at.to_owned());
        if is_static {
            self.statics.push(key.to_owned());
        }
        Ok(())
    }
}

/// Checks each view's key, scope, elements, relationships, and animation steps.
fn check_views(views: &mut Views, items: &Items, ignored: &mut Ignored) -> Result<(), JsonError> {
    let mut keys = Keys::default();
    let check_model_view = |view: &ModelView, at: &str| -> Result<(), JsonError> {
        for (i, e) in view.elements.iter().flatten().enumerate() {
            items.expect(
                Some(&e.id),
                Kind::ELEMENTS,
                &format!("{at}.elements[{i}].id"),
            )?;
        }
        for (i, r) in view.relationships.iter().flatten().enumerate() {
            items.expect(
                Some(&r.id),
                &[Kind::Relationship],
                &format!("{at}.relationships[{i}].id"),
            )?;
        }
        for (i, step) in view.animations.iter().flatten().enumerate() {
            for (j, id) in step.elements.iter().flatten().enumerate() {
                items.expect(
                    Some(id),
                    Kind::ELEMENTS,
                    &format!("{at}.animations[{i}].elements[{j}]"),
                )?;
            }
            for (j, id) in step.relationships.iter().flatten().enumerate() {
                items.expect(
                    Some(id),
                    &[Kind::Relationship],
                    &format!("{at}.animations[{i}].relationships[{j}]"),
                )?;
            }
        }
        Ok(())
    };
    let system = &[Kind::SoftwareSystem];
    for (i, v) in views.system_landscape_views.iter().flatten().enumerate() {
        let at = format!("views.systemLandscapeViews[{i}]");
        keys.add(&v.view.view.key, &at, true)?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.system_context_views.iter().flatten().enumerate() {
        let at = format!("views.systemContextViews[{i}]");
        keys.add(&v.view.view.key, &at, true)?;
        items.expect(
            v.view.software_system_id.as_deref(),
            system,
            &format!("{at}.softwareSystemId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.container_views.iter().flatten().enumerate() {
        let at = format!("views.containerViews[{i}]");
        keys.add(&v.view.view.key, &at, true)?;
        items.expect(
            v.view.software_system_id.as_deref(),
            system,
            &format!("{at}.softwareSystemId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.component_views.iter().flatten().enumerate() {
        let at = format!("views.componentViews[{i}]");
        keys.add(&v.view.view.key, &at, true)?;
        items.expect(
            Some(&v.container_id),
            &[Kind::Container],
            &format!("{at}.containerId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.dynamic_views.iter().flatten().enumerate() {
        let at = format!("views.dynamicViews[{i}]");
        keys.add(&v.view.view.key, &at, false)?;
        items.expect(
            v.element_id.as_deref(),
            &[Kind::SoftwareSystem, Kind::Container],
            &format!("{at}.elementId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.deployment_views.iter().flatten().enumerate() {
        let at = format!("views.deploymentViews[{i}]");
        keys.add(&v.view.view.key, &at, false)?;
        items.expect(
            v.view.software_system_id.as_deref(),
            system,
            &format!("{at}.softwareSystemId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.custom_views.iter().flatten().enumerate() {
        let at = format!("views.customViews[{i}]");
        keys.add(&v.view.key, &at, false)?;
        check_model_view(v, &at)?;
    }
    for (i, v) in views.image_views.iter().flatten().enumerate() {
        let at = format!("views.imageViews[{i}]");
        keys.add(&v.view.key, &at, false)?;
        items.expect(
            v.element_id.as_deref(),
            Kind::ELEMENTS,
            &format!("{at}.elementId"),
        )?;
    }
    // After the others, as a filtered view's base is one of them.
    for (i, v) in views.filtered_views.iter().flatten().enumerate() {
        let at = format!("views.filteredViews[{i}]");
        keys.add(&v.view.key, &at, false)?;
        if !keys.statics.contains(&v.base_view_key) {
            return Err(JsonError(format!(
                "{at}.baseViewKey: {} isn’t the key of a system landscape, system context, \
                 container, or component view.",
                quote(&v.base_view_key)
            )));
        }
    }
    if let Some(configuration) = &mut views.configuration {
        for (name, value) in [
            ("defaultView", &mut configuration.default_view),
            ("lastSavedView", &mut configuration.last_saved_view),
        ] {
            if let Some(key) = value.as_deref()
                && !keys.all.contains_key(key)
            {
                ignored.add(format!("views.configuration.{name} = {}", quote(key)));
                *value = None;
            }
        }
    }
    Ok(())
}
