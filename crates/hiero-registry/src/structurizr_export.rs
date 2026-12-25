//! A C4 diagram and its sub diagrams as one Structurizr workspace, following the prototype's
//! `diagrams-to-workspace.ts` and `export-files.ts`: one model of what all of them draw, and a
//! view for each, with where its elements are. What the workspace can't hold is said in the
//! report.
//!
//! An element's place in the model comes from the boundaries round it, or else the diagram
//! it's on is the detail of: a container is in the system whose boundary it's in, or whose
//! element opens its diagram. Copies of an element on several diagrams are one element: those
//! with the same `modelId`, else those of the same kind and name in the same place. A
//! deployment node's boundary holds instances of the containers and systems drawn in it. A
//! sequence diagram becomes a dynamic view of the elements its participants are named after,
//! and its messages its steps.

use std::collections::{HashMap, HashSet};

use hiero_core::arrow_path::Routing;
use hiero_core::count::InstanceCount;
use hiero_core::file::{diagram_to_json, files_to_zip};
use hiero_core::palette::{GREEN, ORANGE, RED};
use hiero_core::structurizr::dsl::write_dsl;
use hiero_core::structurizr::dsl::writer::fold_accents;
use hiero_core::structurizr::report::ImportReport;
use hiero_core::structurizr::style::structurizr_routing;
use hiero_core::structurizr::workspace::{ENVIRONMENT_PROPERTY, Workspace, built_in_tags};
use hiero_core::structurizr::write_workspace_json;
use serde_json::{Map, Value, json};

use crate::DiagramFile;
use crate::structurizr_import::JSON_SCALE;

/// The text color dark fills are drawn with.
const DARK_TEXT: &str = hiero_core::color::DARK_TEXT;

/// A workspace made from diagrams, with what wasn't exported as it was drawn, a sentence each.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceExport {
    pub workspace: Workspace,
    pub report: Vec<String>,
}

/// A Structurizr export: the zip, and what wasn't exported as it was drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct StructurizrExport {
    pub zip: Vec<u8>,
    pub report: Vec<String>,
}

/// `files`, a C4 diagram and its sub diagrams, as a zip Structurizr opens: `workspace.dsl`,
/// headed by what wasn't exported as it was drawn, and `workspace.json`, which holds where
/// each view's elements are too. Structurizr Lite and on-premises read the DSL and take the
/// layout from the JSON. `today` is the date it's exported on, such as "2026-12-01".
pub fn structurizr_export(files: &DiagramFile, today: &str) -> StructurizrExport {
    let WorkspaceExport { workspace, report } = diagrams_to_workspace(files, false);
    let written = write_dsl(&workspace);
    let mut notes = report;
    notes.extend(written.warnings);
    let mut header = vec![
        format!("// Exported from ArchHiero on {today}."),
        "// workspace.json beside it holds where each view’s elements are.".to_owned(),
    ];
    if !notes.is_empty() {
        header.push("//".into());
        header.push("// Not exported as drawn:".into());
        header.extend(
            notes
                .iter()
                .map(|n| format!("// - {}", n.replace('\n', " "))),
        );
    }
    header.push(String::new());
    let dsl = format!("{}\n{}", header.join("\n"), written.dsl);
    let json = write_workspace_json(&workspace);
    StructurizrExport {
        zip: files_to_zip(&[
            ("workspace.dsl", dsl.as_bytes()),
            ("workspace.json", json.as_bytes()),
        ]),
        report: notes,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum EntryType {
    Person,
    SoftwareSystem,
    Container,
    Component,
    CustomElement,
    DeploymentNode,
    InfrastructureNode,
    SoftwareSystemInstance,
    ContainerInstance,
}

impl EntryType {
    const fn built_in(self) -> &'static [&'static str] {
        match self {
            Self::Person => &["Element", "Person"],
            Self::SoftwareSystem => &["Element", "Software System"],
            Self::Container => &["Element", "Container"],
            Self::Component => &["Element", "Component"],
            Self::CustomElement => &["Element"],
            Self::DeploymentNode => &["Element", "Deployment Node"],
            Self::InfrastructureNode => &["Element", "Infrastructure Node"],
            Self::SoftwareSystemInstance => &["Software System Instance"],
            Self::ContainerInstance => &["Container Instance"],
        }
    }

    const fn is_static(self) -> bool {
        matches!(
            self,
            Self::Person
                | Self::SoftwareSystem
                | Self::Container
                | Self::Component
                | Self::CustomElement
        )
    }
}

/// A model element being built.
#[derive(Debug, Clone)]
struct Entry {
    id: String,
    kind: EntryType,
    name: String,
    parent: Option<usize>,
    children: Vec<usize>,
    description: Option<String>,
    technology: Option<String>,
    metadata: Option<String>,
    group: Option<String>,
    tags: Vec<String>,
    url: Option<String>,
    properties: Vec<(String, Value)>,
    perspectives: Vec<Value>,
    environment: Option<String>,
    instances: Option<String>,
    instance_of: Option<usize>,
    /// A person's or system's own type, such as "Customer", from the first diagram that has
    /// one.
    type_name: Option<String>,
    relationships: Vec<usize>,
}

#[derive(Debug, Clone)]
struct Relationship {
    id: String,
    source: usize,
    destination: usize,
    /// For one between instances: the relationship between what they're instances of.
    linked: Option<usize>,
    description: Option<String>,
    technology: Option<String>,
    tags: Vec<String>,
    url: Option<String>,
    properties: Vec<(String, Value)>,
    perspectives: Vec<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewKind {
    SystemLandscape,
    SystemContext,
    Container,
    Component,
    Deployment,
    Custom,
}

impl ViewKind {
    const fn list(self) -> &'static str {
        match self {
            Self::SystemLandscape => "systemLandscapeViews",
            Self::SystemContext => "systemContextViews",
            Self::Container => "containerViews",
            Self::Component => "componentViews",
            Self::Deployment => "deploymentViews",
            Self::Custom => "customViews",
        }
    }

    /// What each kind of view can show.
    fn allows(self, t: EntryType) -> bool {
        use EntryType as T;
        match self {
            Self::SystemLandscape | Self::SystemContext => {
                matches!(t, T::Person | T::SoftwareSystem | T::CustomElement)
            }
            Self::Container => matches!(
                t,
                T::Person | T::SoftwareSystem | T::Container | T::CustomElement
            ),
            Self::Component => matches!(
                t,
                T::Person | T::SoftwareSystem | T::Container | T::Component | T::CustomElement
            ),
            Self::Deployment => matches!(
                t,
                T::DeploymentNode
                    | T::InfrastructureNode
                    | T::SoftwareSystemInstance
                    | T::ContainerInstance
                    | T::CustomElement
            ),
            Self::Custom => t == T::CustomElement,
        }
    }
}

/// The tag and shape each container type is written with.
fn container_shape(container_type: &str) -> Option<(&'static str, &'static str)> {
    Some(match container_type {
        "web-application" => ("Web Browser", "WebBrowser"),
        "static-content" => ("Static Content", "Folder"),
        "backend" => ("Backend", "Terminal"),
        "service" => ("Service", "Hexagon"),
        "queue" => ("Queue", "Pipe"),
        "topic" => ("Topic", "Pipe"),
        "store" => ("Store", "Bucket"),
        "database" => ("Database", "Cylinder"),
        _ => return None,
    })
}

/// The tag and shape each shape of an element's own is written with. Those a kind has, such
/// as Person, are tagged "Person Shape", as Structurizr tags every person "Person".
fn extra_shape(shape: &str) -> Option<(&'static str, &'static str)> {
    Some(match shape {
        "box" => ("Rounded Box Shape", "RoundedBox"),
        "square" => ("Box Shape", "Box"),
        "person" => ("Person Shape", "Person"),
        "browser" => ("Web Browser Shape", "WebBrowser"),
        "folder" => ("Folder Shape", "Folder"),
        "terminal" => ("Terminal Shape", "Terminal"),
        "bucket" => ("Bucket Shape", "Bucket"),
        "cylinder" => ("Cylinder Shape", "Cylinder"),
        "pipe" => ("Pipe Shape", "Pipe"),
        "hexagon" => ("Hexagon Shape", "Hexagon"),
        "component" => ("Component Shape", "Component"),
        "ellipse" => ("Ellipse", "Ellipse"),
        "circle" => ("Circle", "Circle"),
        "diamond" => ("Diamond", "Diamond"),
        "robot" => ("Robot", "Robot"),
        "window" => ("Window", "Window"),
        "shell" => ("Shell", "Shell"),
        "mobile-portrait" => ("Mobile Device", "MobileDevicePortrait"),
        "mobile-landscape" => ("Mobile Device Landscape", "MobileDeviceLandscape"),
        _ => return None,
    })
}

const GROUP_SEPARATOR: &str = "/";

fn text<'a>(json: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    json.get(key).and_then(Value::as_str)
}

fn trimmed(json: &Map<String, Value>, key: &str) -> Option<String> {
    text(json, key)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

fn list<'a>(json: &'a Map<String, Value>, key: &str) -> &'a [Value] {
    json.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// JavaScript's `Math.round`: halves go up.
fn js_round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

/// `files` as a Structurizr workspace, with a report of what it couldn't hold. With
/// `auto_layout`, every view lays itself out, for a DSL read without the workspace's JSON.
pub fn diagrams_to_workspace(files: &DiagramFile, auto_layout: bool) -> WorkspaceExport {
    let mut all: Vec<Map<String, Value>> = vec![object(&diagram_to_json(&files.diagram))];
    all.extend(
        files
            .sub_diagrams
            .iter()
            .map(|s| object(&diagram_to_json(&s.diagram))),
    );
    let parent_of: HashMap<String, String> = files
        .sub_diagrams
        .iter()
        .map(|s| (s.diagram.meta.id.0.clone(), s.parent.0.clone()))
        .collect();
    let mut exporter = Exporter {
        all: all.clone(),
        auto_layout,
        ..Exporter::default()
    };
    // Deployment diagrams last, as their instances are of what the others show.
    let c4: Vec<&Map<String, Value>> = all
        .iter()
        .filter(|d| text(d, "type") == Some("c4"))
        .collect();
    for d in c4
        .iter()
        .filter(|d| text(d, "subtype") != Some("deployment"))
        .chain(
            c4.iter()
                .filter(|d| text(d, "subtype") == Some("deployment")),
        )
    {
        exporter.c4_diagram(d);
    }
    for d in &all {
        match text(d, "type") {
            Some("sequence") => {
                let parent = parent_of.get(text(d, "id").unwrap_or_default()).cloned();
                exporter.sequence_diagram(d, parent.as_deref());
            }
            Some("c4") => {}
            _ => exporter.report.add(
                "Diagrams that aren’t C4 or sequence diagrams were left out",
                text(d, "name"),
            ),
        }
    }
    let workspace = exporter.workspace();
    WorkspaceExport {
        workspace: serde_json::from_value(workspace).unwrap_or_default(),
        report: exporter.report.lines(),
    }
}

/// The view each diagram became, for the dynamic views under it.
#[derive(Debug, Clone)]
struct ViewOf {
    ids: HashSet<String>,
}

#[derive(Default)]
struct Exporter {
    all: Vec<Map<String, Value>>,
    auto_layout: bool,
    report: ImportReport,
    entries: Vec<Entry>,
    relationships: Vec<Relationship>,
    by_model_id: HashMap<String, usize>,
    by_path: HashMap<String, usize>,
    relationships_by_model_id: HashMap<String, usize>,
    next_id: u64,
    /// The key of the view of the diagram exported, the top of the others.
    top_key: Option<String>,
    nested_groups: bool,
    /// The elements that open each diagram, by its id: its detail is theirs.
    opened_by: HashMap<String, Vec<usize>>,
    styles: Vec<(String, Map<String, Value>)>,
    views: Vec<(&'static str, Vec<Value>)>,
    keys: HashSet<String>,
    view_of: HashMap<String, ViewOf>,
}

impl Exporter {
    fn new_id(&mut self) -> String {
        self.next_id += 1;
        self.next_id.to_string()
    }

    fn is_top(&self, diagram: &Map<String, Value>) -> bool {
        self.all.first().and_then(|d| text(d, "id")) == text(diagram, "id")
    }

    fn push_view(&mut self, list: &'static str, view: Value) {
        match self.views.iter_mut().find(|(l, _)| *l == list) {
            Some((_, views)) => views.push(view),
            None => self.views.push((list, vec![view])),
        }
    }
}

fn add_tag(tags: &mut Vec<String>, tag: &str) {
    if !tags.iter().any(|t| t == tag) && !tag.contains(',') {
        tags.push(tag.to_owned());
    }
}

/// `built_in` and then `own`, each once, joined by commas.
fn tags_with(built_in: &[&str], own: &[String]) -> String {
    let mut all: Vec<String> = Vec::new();
    for tag in built_in
        .iter()
        .map(|t| (*t).to_owned())
        .chain(own.iter().cloned())
    {
        if !all.contains(&tag) {
            all.push(tag);
        }
    }
    all.join(",")
}

/// An arrow's routing, when it isn't straight, corners, in Structurizr's pixels, and where its
/// caption sits, as its relationship's on a view.
fn route_fields(view: &mut Map<String, Value>, connection: &Map<String, Value>) {
    let routing = text(connection, "routing")
        .and_then(Routing::from_key)
        .and_then(structurizr_routing);
    if let Some(routing) = routing {
        view.insert("routing".into(), json!(routing));
    }
    let vertices: Vec<Value> = connection
        .get("vertices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| json!({"x": position(&object(v), "x"), "y": position(&object(v), "y")}))
        .collect();
    if !vertices.is_empty() {
        view.insert("vertices".into(), Value::Array(vertices));
    }
    // Where its caption sits along the line, when it's been moved off the middle.
    if let Some(at) = connection
        .get("labelPosition")
        .and_then(Value::as_u64)
        .filter(|p| *p != 50)
    {
        view.insert("position".into(), json!(at));
    }
}

/// An element's place on the canvas in Structurizr's pixels.
fn position(element: &Map<String, Value>, key: &str) -> i64 {
    js_round(element.get(key).and_then(Value::as_f64).unwrap_or(0.0) / JSON_SCALE)
}

fn auto_layout() -> Value {
    json!({
        "rankDirection": "TopBottom",
        "rankSeparation": 300,
        "nodeSeparation": 300,
        "edgeSeparation": 0,
        "vertices": false,
    })
}

/// How `diagram`'s view lays itself out in Structurizr: as the diagram says, its gaps
/// Structurizr's where it doesn't say, else as every view does when `every_view` asks, else
/// not at all, as it's placed where it's drawn.
fn automatic_layout_of(diagram: &Map<String, Value>, every_view: bool) -> Option<Value> {
    if let Some(own) = diagram
        .get("structurizrView")
        .and_then(|v| v.get("automaticLayout"))
        .and_then(Value::as_object)
    {
        let mut layout = auto_layout();
        for key in ["rankDirection", "rankSeparation", "nodeSeparation"] {
            if let Some(v) = own.get(key) {
                layout[key] = v.clone();
            }
        }
        return Some(layout);
    }
    every_view.then(auto_layout)
}

/// The names of the groups round `element`, the outermost first.
fn group_path(
    element: &Map<String, Value>,
    elements: &[Map<String, Value>],
    by_id: &HashMap<String, usize>,
) -> Vec<String> {
    let mut path = Vec::new();
    let mut at = text(element, "parentId")
        .and_then(|p| by_id.get(p))
        .copied();
    while let Some(a) = at {
        let b = &elements[a];
        if text(b, "kind") == Some("boundary")
            && matches!(text(b, "boundaryType"), Some("group" | "enterprise"))
        {
            path.insert(0, text(b, "label").unwrap_or_default().trim().to_owned());
        }
        at = text(b, "parentId").and_then(|p| by_id.get(p)).copied();
    }
    path
}

/// `name` without a trailing " (…)", as Structurizr's view names can end.
fn without_suffix(name: &str) -> &str {
    if name.ends_with(')')
        && let Some(open) = name.rfind(" (")
        && !name[open + 2..name.len() - 1].contains(')')
    {
        return &name[..open];
    }
    name
}

/// The system a context view is named after, as Structurizr names them: "System Context View:
/// Shop".
fn context_title(name: &str) -> Option<String> {
    let rest = name.strip_prefix("System Context View: ")?;
    let title = without_suffix(rest);
    (!title.is_empty()).then(|| title.to_owned())
}

/// The deployment environment a deployment diagram shows: its own, else the one its nodes
/// keep, else the one their canonical names say, such as "DeploymentNode://Live/…", else the
/// end of its name, as in Structurizr's "Deployment View: Shop - Live", else its name.
fn environment_of(diagram: &Map<String, Value>) -> String {
    if let Some(own) = diagram
        .get("structurizrView")
        .and_then(|v| v.get("environment"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|e| !e.is_empty())
    {
        return own.to_owned();
    }
    let elements = list(diagram, "elements");
    for e in elements {
        if let Some(kept) = e
            .get("properties")
            .and_then(|p| p.get(ENVIRONMENT_PROPERTY))
            .and_then(Value::as_str)
            .filter(|k| !k.is_empty())
        {
            return kept.to_owned();
        }
    }
    for e in elements {
        if let Some(rest) = e
            .get("modelId")
            .and_then(Value::as_str)
            .and_then(|m| m.strip_prefix("DeploymentNode://"))
            && let Some((environment, _)) = rest.split_once('/')
            && !environment.is_empty()
        {
            return environment.to_owned();
        }
    }
    let name = text(diagram, "name").unwrap_or_default();
    if let Some(rest) = name.strip_prefix("Deployment View: ") {
        let rest = without_suffix(rest);
        let environment = rest.rsplit_once(" - ").map_or(rest, |(_, e)| e);
        if !environment.is_empty() {
            return environment.to_owned();
        }
    }
    name.to_owned()
}

/// Compares two steps' orders as Structurizr numbers them, such as "2" and "10", or "2.1" and
/// "2.10": part by part, numbers as numbers. A step without one comes after those with one.
fn compare_step_orders(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (a, b) = (a.filter(|x| !x.is_empty()), b.filter(|x| !x.is_empty()));
    let (Some(a), Some(b)) = (a, b) else {
        return a.is_none().cmp(&b.is_none());
    };
    let (pa, pb): (Vec<&str>, Vec<&str>) = (a.split('.').collect(), b.split('.').collect());
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (
            pa.get(i).copied().unwrap_or(""),
            pb.get(i).copied().unwrap_or(""),
        );
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        let order = if digits(x) && digits(y) {
            x.parse::<u64>()
                .unwrap_or(0)
                .cmp(&y.parse::<u64>().unwrap_or(0))
        } else {
            x.cmp(y)
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_environments_and_systems() {
        let named = |name: &str| {
            let mut m = Map::new();
            m.insert("name".into(), json!(name));
            m
        };
        assert_eq!(
            environment_of(&named("Deployment View: Shop - Live")),
            "Live"
        );
        assert_eq!(
            environment_of(&named("Deployment View: Live (Prod)")),
            "Live"
        );
        assert_eq!(environment_of(&named("Hosting")), "Hosting");
        assert_eq!(
            context_title("System Context View: Shop (Key)").as_deref(),
            Some("Shop")
        );
        assert_eq!(context_title("Shop"), None);
        use std::cmp::Ordering::{Greater, Less};
        assert_eq!(compare_step_orders(Some("2"), Some("10")), Less);
        assert_eq!(compare_step_orders(Some("2.10"), Some("2.1")), Greater);
        assert_eq!(compare_step_orders(None, Some("1")), Greater);
    }
}

mod model;
mod views;
mod workspace;
