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

    // The model.

    fn entry(
        &mut self,
        kind: EntryType,
        name: &str,
        parent: Option<usize>,
        model_id: Option<&str>,
        environment: Option<&str>,
    ) -> usize {
        if let Some(&known) = model_id.and_then(|m| self.by_model_id.get(m)) {
            return known;
        }
        let place = parent.map_or_else(
            || environment.unwrap_or_default().to_owned(),
            |p| self.entries[p].id.clone(),
        );
        let path = format!("{kind:?}\u{0}{place}\u{0}{}", name.trim().to_lowercase());
        let at = if let Some(&e) = self.by_path.get(&path) {
            e
        } else {
            let id = self.new_id();
            let at = self.entries.len();
            self.entries.push(Entry {
                id,
                kind,
                name: name.trim().to_owned(),
                parent,
                children: Vec::new(),
                description: None,
                technology: None,
                metadata: None,
                group: None,
                tags: Vec::new(),
                url: None,
                properties: Vec::new(),
                perspectives: Vec::new(),
                environment: environment.map(str::to_owned),
                instances: None,
                instance_of: None,
                type_name: None,
                relationships: Vec::new(),
            });
            if let Some(p) = parent {
                self.entries[p].children.push(at);
            }
            self.by_path.insert(path, at);
            at
        };
        if let Some(m) = model_id {
            self.by_model_id.insert(m.to_owned(), at);
        }
        at
    }

    /// The element of `kind` named `name` anywhere, if there's one.
    fn named(&self, kind: EntryType, name: &str) -> Option<usize> {
        let lower = name.trim().to_lowercase();
        self.entries
            .iter()
            .position(|e| e.kind == kind && e.name.to_lowercase() == lower)
    }

    fn is_ancestor(&self, ancestor: usize, of: usize) -> bool {
        let mut at = self.entries[of].parent;
        while let Some(a) = at {
            if a == ancestor {
                return true;
            }
            at = self.entries[a].parent;
        }
        false
    }

    /// Whether Structurizr allows a relationship from `source` to `destination`.
    fn permitted(&self, source: usize, destination: usize) -> bool {
        use EntryType as T;
        let (s, d) = (&self.entries[source], &self.entries[destination]);
        s.kind == T::CustomElement
            || d.kind == T::CustomElement
            || (s.kind.is_static() && d.kind.is_static())
            || (s.kind == T::DeploymentNode
                && matches!(d.kind, T::DeploymentNode | T::InfrastructureNode))
            || (s.kind == T::InfrastructureNode && !d.kind.is_static())
            || (s.instance_of.is_some() && d.kind == T::InfrastructureNode)
    }

    #[allow(clippy::too_many_lines)]
    fn c4_diagram(&mut self, diagram: &Map<String, Value>) {
        let elements: Vec<Map<String, Value>> =
            list(diagram, "elements").iter().map(object).collect();
        let by_id: HashMap<String, usize> = elements
            .iter()
            .enumerate()
            .map(|(i, e)| (text(e, "id").unwrap_or_default().to_owned(), i))
            .collect();
        let diagram_id = text(diagram, "id").unwrap_or_default().to_owned();
        let diagram_name = text(diagram, "name").unwrap_or_default().to_owned();
        let environment = environment_of(diagram);
        let mut resolved: HashMap<String, Option<usize>> = HashMap::new();
        for i in 0..elements.len() {
            self.resolve(
                i,
                &elements,
                &by_id,
                &mut resolved,
                &diagram_id,
                &diagram_name,
                &environment,
            );
        }

        // A dynamic diagram's answer is a step back along the relationship it answers.
        let dynamic = text(diagram, "subtype") == Some("dynamic");
        let steps: Vec<(Map<String, Value>, Option<usize>)> = list(diagram, "connections")
            .iter()
            .map(object)
            .map(|connection| {
                let relationship = if dynamic && text(&connection, "kind") == Some("return") {
                    self.answered(&connection, &resolved)
                } else {
                    self.relationship(&connection, &resolved)
                };
                (connection, relationship)
            })
            .collect();
        if dynamic {
            self.dynamic_view(diagram, &elements, &resolved, &steps);
        } else {
            self.view(diagram, &elements, &resolved, &steps);
        }
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn resolve(
        &mut self,
        i: usize,
        elements: &[Map<String, Value>],
        by_id: &HashMap<String, usize>,
        resolved: &mut HashMap<String, Option<usize>>,
        diagram_id: &str,
        diagram_name: &str,
        environment: &str,
    ) -> Option<usize> {
        let element = &elements[i];
        let id = text(element, "id").unwrap_or_default().to_owned();
        if let Some(r) = resolved.get(&id) {
            return *r;
        }
        resolved.insert(id.clone(), None);
        let model_id = text(element, "modelId").map(str::to_owned);
        let model_id = model_id.as_deref();
        let label = text(element, "label").unwrap_or_default().to_owned();
        let kind = text(element, "kind").unwrap_or_default().to_owned();
        let boundary_type =
            |e: &Map<String, Value>| text(e, "boundaryType").unwrap_or("system").to_owned();
        let enclosing = |wanted: &str| -> Option<usize> {
            let mut at = text(element, "parentId")
                .and_then(|p| by_id.get(p))
                .copied();
            while let Some(a) = at {
                let b = &elements[a];
                if text(b, "kind") == Some("boundary") && boundary_type(b) == wanted {
                    return Some(a);
                }
                at = text(b, "parentId").and_then(|p| by_id.get(p)).copied();
            }
            None
        };
        let node = enclosing("deployment-node");
        let system_boundary = enclosing("system");
        let container_boundary = enclosing("container");
        let opener = |this: &Self, kind: EntryType| {
            this.opened_by
                .get(diagram_id)
                .and_then(|list| list.iter().copied().find(|&e| this.entries[e].kind == kind))
        };
        let fallback_system = |this: &mut Self| {
            let system = this.entry(EntryType::SoftwareSystem, diagram_name, None, None, None);
            this.report.add(
                "Containers drawn outside a system were put in a system named after their diagram",
                Some(diagram_name),
            );
            system
        };
        let system_of = |this: &mut Self, resolved: &mut HashMap<String, Option<usize>>| {
            system_boundary
                .and_then(|b| {
                    this.resolve(
                        b,
                        elements,
                        by_id,
                        resolved,
                        diagram_id,
                        diagram_name,
                        environment,
                    )
                })
                .or_else(|| opener(this, EntryType::SoftwareSystem))
        };
        let entry = match kind.as_str() {
            "person" => self.entry(EntryType::Person, &label, None, model_id, None),
            "element" => {
                let e = self.entry(EntryType::CustomElement, &label, None, model_id, None);
                if self.entries[e].metadata.is_none() {
                    self.entries[e].metadata = trimmed(element, "typeName");
                }
                e
            }
            "system" | "container" => {
                if let Some(node) = node {
                    let node = self.resolve(
                        node,
                        elements,
                        by_id,
                        resolved,
                        diagram_id,
                        diagram_name,
                        environment,
                    )?;
                    self.instance(element, node, diagram_name)
                } else if kind == "system" {
                    self.entry(EntryType::SoftwareSystem, &label, None, model_id, None)
                } else {
                    let system = match system_of(self, resolved) {
                        Some(s) => s,
                        None => match self
                            .named(EntryType::Container, &label)
                            .and_then(|c| self.entries[c].parent)
                        {
                            Some(s) => s,
                            None => fallback_system(self),
                        },
                    };
                    self.entry(EntryType::Container, &label, Some(system), model_id, None)
                }
            }
            "component" => {
                let container = container_boundary
                    .and_then(|b| {
                        self.resolve(
                            b,
                            elements,
                            by_id,
                            resolved,
                            diagram_id,
                            diagram_name,
                            environment,
                        )
                    })
                    .or_else(|| opener(self, EntryType::Container))
                    .or_else(|| {
                        self.named(EntryType::Component, &label)
                            .and_then(|c| self.entries[c].parent)
                    });
                let container = match container {
                    Some(c) => c,
                    None => {
                        let system = match system_of(self, resolved) {
                            Some(s) => s,
                            None => fallback_system(self),
                        };
                        let c = self.entry(
                            EntryType::Container,
                            diagram_name,
                            Some(system),
                            None,
                            None,
                        );
                        self.report.add(
                            "Components drawn outside a container were put in a container named after their diagram",
                            Some(diagram_name),
                        );
                        c
                    }
                };
                self.entry(
                    EntryType::Component,
                    &label,
                    Some(container),
                    model_id,
                    None,
                )
            }
            "infrastructure-node" => {
                let Some(node) = node else {
                    self.report.add(
                        "Infrastructure nodes outside a deployment node were left out",
                        Some(&label),
                    );
                    return None;
                };
                let parent = self.resolve(
                    node,
                    elements,
                    by_id,
                    resolved,
                    diagram_id,
                    diagram_name,
                    environment,
                );
                self.entry(
                    EntryType::InfrastructureNode,
                    &label,
                    parent,
                    model_id,
                    Some(environment),
                )
            }
            "boundary" => match boundary_type(element).as_str() {
                "system" => self.entry(EntryType::SoftwareSystem, &label, None, model_id, None),
                "container" => {
                    let system = match system_of(self, resolved) {
                        Some(s) => s,
                        None => match self
                            .named(EntryType::Container, &label)
                            .and_then(|c| self.entries[c].parent)
                        {
                            Some(s) => s,
                            None => fallback_system(self),
                        },
                    };
                    self.entry(EntryType::Container, &label, Some(system), model_id, None)
                }
                "deployment-node" => {
                    let parent = node.and_then(|n| {
                        self.resolve(
                            n,
                            elements,
                            by_id,
                            resolved,
                            diagram_id,
                            diagram_name,
                            environment,
                        )
                    });
                    let e = self.entry(
                        EntryType::DeploymentNode,
                        &label,
                        parent,
                        model_id,
                        Some(environment),
                    );
                    if let Some(count) = element
                        .get("instanceCount")
                        .and_then(|c| serde_json::from_value::<InstanceCount>(c.clone()).ok())
                        && self.entries[e].instances.is_none()
                    {
                        match count {
                            InstanceCount::Exactly(n) => {
                                self.entries[e].instances = Some(n.to_string());
                            }
                            InstanceCount::Between(low, high) => {
                                self.entries[e].instances = Some(format!("{low}..{high}"));
                            }
                            InstanceCount::AtLeast(_) => self.report.add(
                                "Instance counts Structurizr can’t hold were left out",
                                Some(&count.to_string()),
                            ),
                        }
                    }
                    e
                }
                // Groups and enterprises are what's in them.
                _ => return None,
            },
            _ => {
                self.report.add(
                    "Elements of kinds Structurizr doesn’t have were left out",
                    Some(&label),
                );
                return None;
            }
        };
        resolved.insert(id, Some(entry));
        self.details(entry, element);
        let group = group_path(element, elements, by_id);
        if !group.is_empty()
            && self.entries[entry].group.is_none()
            && self.entries[entry].kind != EntryType::DeploymentNode
        {
            self.nested_groups |= group.len() > 1;
            self.entries[entry].group = Some(group.join(GROUP_SEPARATOR));
        }
        if let Some(sub) = text(element, "subDiagramId") {
            self.opened_by
                .entry(sub.to_owned())
                .or_default()
                .push(entry);
        }
        Some(entry)
    }

    /// The relationship an answer on a dynamic diagram answers: the one from where it ends to
    /// where it starts, made when there's none.
    fn answered(
        &mut self,
        answer: &Map<String, Value>,
        resolved: &HashMap<String, Option<usize>>,
    ) -> Option<usize> {
        let source = resolved
            .get(text(answer, "targetId").unwrap_or_default())
            .copied()
            .flatten();
        let destination = resolved
            .get(text(answer, "sourceId").unwrap_or_default())
            .copied()
            .flatten();
        if let Some(r) = self
            .relationships
            .iter()
            .position(|r| Some(r.source) == source && Some(r.destination) == destination)
        {
            return Some(r);
        }
        let mut swapped = answer.clone();
        swapped.insert(
            "sourceId".into(),
            answer.get("targetId").cloned().unwrap_or(Value::Null),
        );
        swapped.insert(
            "targetId".into(),
            answer.get("sourceId").cloned().unwrap_or(Value::Null),
        );
        swapped.remove("kind");
        self.relationship(&swapped, resolved)
    }

    /// A dynamic diagram as a dynamic view: of the container its components are in, or the
    /// system its containers are in, or of neither, unless the diagram says what it's of, with
    /// its steps in order, each with its own description when it differs from its
    /// relationship's.
    fn dynamic_view(
        &mut self,
        diagram: &Map<String, Value>,
        elements: &[Map<String, Value>],
        resolved: &HashMap<String, Option<usize>>,
        steps: &[(Map<String, Value>, Option<usize>)],
    ) {
        let entry_of = |e: &Map<String, Value>| {
            resolved
                .get(text(e, "id").unwrap_or_default())
                .copied()
                .flatten()
        };
        let shown: Vec<(&Map<String, Value>, usize)> = elements
            .iter()
            .filter(|e| text(e, "kind") != Some("boundary"))
            .filter_map(|e| Some((e, entry_of(e)?)))
            .collect();
        let own = diagram
            .get("structurizrView")
            .and_then(|v| v.get("scopeId"))
            .and_then(Value::as_str)
            .and_then(|id| resolved.get(id).copied().flatten());
        let parents = |kind: EntryType| -> Vec<usize> {
            let mut out: Vec<usize> = Vec::new();
            for &(_, e) in &shown {
                if self.entries[e].kind == kind
                    && let Some(p) = self.entries[e].parent
                    && !out.contains(&p)
                {
                    out.push(p);
                }
            }
            out
        };
        let (components, containers) =
            (parents(EntryType::Component), parents(EntryType::Container));
        let scope = own
            .filter(|&o| {
                matches!(
                    self.entries[o].kind,
                    EntryType::SoftwareSystem | EntryType::Container
                )
            })
            .or_else(|| (components.len() == 1).then(|| components[0]))
            .or_else(|| (components.is_empty() && containers.len() == 1).then(|| containers[0]));
        use EntryType as T;
        let allowed = |t: EntryType| match scope.map(|s| self.entries[s].kind) {
            Some(T::Container) => matches!(
                t,
                T::Person | T::SoftwareSystem | T::Container | T::Component | T::CustomElement
            ),
            Some(_) => matches!(
                t,
                T::Person | T::SoftwareSystem | T::Container | T::CustomElement
            ),
            None => matches!(t, T::Person | T::SoftwareSystem | T::CustomElement),
        };
        let diagram_name = text(diagram, "name").unwrap_or_default().to_owned();
        let mut ids: Vec<String> = Vec::new();
        let mut placed: Vec<Value> = Vec::new();
        for &(element, entry) in &shown {
            let e = &self.entries[entry];
            if ids.contains(&e.id) || Some(entry) == scope {
                continue;
            }
            if !allowed(e.kind) || scope.and_then(|s| self.entries[s].parent) == Some(entry) {
                let what = format!("{} ({diagram_name})", e.name);
                self.report.add(
                    "Elements a Structurizr view of their diagram’s kind can’t show were left out of it",
                    Some(&what),
                );
                continue;
            }
            ids.push(e.id.clone());
            placed.push(
                json!({"id": e.id, "x": position(element, "x"), "y": position(element, "y")}),
            );
        }
        let mut ordered: Vec<(usize, &Map<String, Value>, usize)> = steps
            .iter()
            .enumerate()
            .filter_map(|(i, (c, r))| {
                let r = (*r)?;
                let rel = &self.relationships[r];
                (ids.contains(&self.entries[rel.source].id)
                    && ids.contains(&self.entries[rel.destination].id))
                .then_some((i, c, r))
            })
            .collect();
        ordered.sort_by(|a, b| {
            compare_step_orders(text(a.1, "order"), text(b.1, "order")).then(a.0.cmp(&b.0))
        });
        let relationships: Vec<Value> = ordered
            .iter()
            .enumerate()
            .map(|(n, (_, connection, r))| {
                let rel = &self.relationships[*r];
                let mut m = Map::new();
                m.insert("id".into(), json!(rel.id));
                if let Some(d) = trimmed(connection, "description")
                    && Some(&d) != rel.description.as_ref()
                {
                    m.insert("description".into(), json!(d));
                }
                m.insert(
                    "order".into(),
                    json!(trimmed(connection, "order").unwrap_or_else(|| (n + 1).to_string())),
                );
                if text(connection, "kind") == Some("return") {
                    m.insert("response".into(), json!(true));
                }
                route_fields(&mut m, connection);
                Value::Object(m)
            })
            .collect();
        let key = self.key_of(diagram);
        let mut view = Map::new();
        view.insert("key".into(), json!(key));
        view.insert("title".into(), json!(diagram_name));
        if let Some(d) = trimmed(diagram, "description") {
            view.insert("description".into(), json!(d));
        }
        if let Some(s) = scope {
            view.insert("elementId".into(), json!(self.entries[s].id));
        }
        if let Some(layout) = automatic_layout_of(diagram, self.auto_layout) {
            view.insert("automaticLayout".into(), layout);
        }
        view.insert("elements".into(), Value::Array(placed));
        view.insert("relationships".into(), Value::Array(relationships));
        self.push_view("dynamicViews", Value::Object(view));
        if self.is_top(diagram) {
            self.top_key = Some(key);
        }
    }

    /// An instance, on `node`, of the system or container `element` is drawn as.
    fn instance(&mut self, element: &Map<String, Value>, node: usize, diagram_name: &str) -> usize {
        let system = text(element, "kind") == Some("system");
        let label = text(element, "label").unwrap_or_default().to_owned();
        let of = match self.named(
            if system {
                EntryType::SoftwareSystem
            } else {
                EntryType::Container
            },
            &label,
        ) {
            Some(of) => of,
            None => {
                let of = if system {
                    self.entry(EntryType::SoftwareSystem, &label, None, None, None)
                } else {
                    let parent =
                        self.entry(EntryType::SoftwareSystem, diagram_name, None, None, None);
                    self.entry(EntryType::Container, &label, Some(parent), None, None)
                };
                self.report.add(
                    "Deployed systems and containers drawn on no other diagram were added to the model",
                    Some(&label),
                );
                of
            }
        };
        let model_id = text(element, "modelId").map(str::to_owned);
        if let Some(&known) = model_id.as_ref().and_then(|m| self.by_model_id.get(m)) {
            return known;
        }
        // Copies without ids, on several diagrams, are one instance; those with ids are their
        // own, as a node can hold several instances of the same thing.
        let kind = if system {
            EntryType::SoftwareSystemInstance
        } else {
            EntryType::ContainerInstance
        };
        let name = model_id
            .clone()
            .unwrap_or_else(|| self.entries[of].id.clone());
        let environment = self.entries[node].environment.clone();
        let instance = self.entry(
            kind,
            &name,
            Some(node),
            model_id.as_deref(),
            environment.as_deref(),
        );
        self.entries[instance].instance_of = Some(of);
        instance
    }

    /// What `element` says about `entry`, where it says nothing else has.
    fn details(&mut self, entry: usize, element: &Map<String, Value>) {
        let description = trimmed(element, "description");
        let instance_description = self.entries[entry]
            .instance_of
            .and_then(|o| self.entries[o].description.clone());
        // An instance is drawn with what it's an instance of's description, which it needn't
        // repeat.
        if let Some(description) = description.filter(|d| Some(d) != instance_description.as_ref())
        {
            match &self.entries[entry].description {
                None => self.entries[entry].description = Some(description),
                Some(existing) if *existing != description => {
                    let name = self.entries[entry].name.clone();
                    self.report.add(
                        "Elements described differently on different diagrams kept the first description",
                        Some(&name),
                    );
                }
                Some(_) => {}
            }
        }
        // An instance is drawn with what it's an instance of's perspectives too, which it
        // needn't repeat.
        let inherited: Vec<Value> = self.entries[entry]
            .instance_of
            .map(|o| self.entries[o].perspectives.clone())
            .unwrap_or_default();
        let e = &mut self.entries[entry];
        if e.technology.is_none() {
            e.technology = trimmed(element, "technology");
        }
        if matches!(e.kind, EntryType::Person | EntryType::SoftwareSystem) && e.type_name.is_none()
        {
            e.type_name = trimmed(element, "typeName");
        }
        for label in list(element, "labels").iter().filter_map(Value::as_str) {
            add_tag(&mut e.tags, label);
        }
        if e.url.is_none() {
            e.url = text(element, "url").map(str::to_owned);
        }
        for (k, v) in element
            .get("properties")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if k != ENVIRONMENT_PROPERTY && !e.properties.iter().any(|(n, _)| n == k) {
                e.properties.push((k.clone(), v.clone()));
            }
        }
        for p in list(element, "perspectives") {
            if inherited.contains(p) {
                continue;
            }
            if !e
                .perspectives
                .iter()
                .any(|q| q.get("name") == p.get("name"))
            {
                e.perspectives.push(p.clone());
            }
        }
        self.look(entry, element);
    }

    fn style(&mut self, entry: usize, tag: &str, fields: Map<String, Value>) {
        let mut style = Map::new();
        style.insert("tag".into(), json!(tag));
        style.extend(fields);
        match self.styles.iter_mut().find(|(t, _)| t == tag) {
            Some(existing) => existing.1 = style,
            None => self.styles.push((tag.to_owned(), style)),
        }
        add_tag(&mut self.entries[entry].tags, tag);
    }

    /// `element`'s color and shape, as tags with styles.
    fn look(&mut self, entry: usize, element: &Map<String, Value>) {
        if text(element, "kind") == Some("boundary")
            && self.entries[entry].kind != EntryType::DeploymentNode
        {
            return;
        }
        let shape = |shape: &str| -> Map<String, Value> {
            let mut m = Map::new();
            m.insert("shape".into(), json!(shape));
            m
        };
        if let Some((tag, s)) = text(element, "containerType").and_then(container_shape) {
            self.style(entry, tag, shape(s));
        }
        if let Some((tag, s)) = text(element, "c4Shape").and_then(extra_shape) {
            self.style(entry, tag, shape(s));
        }
        if let Some(icon) = text(element, "icon") {
            // One tag for each icon, however many elements have it.
            let same = self
                .styles
                .iter()
                .find(|(t, s)| t.starts_with("ArchHiero Icon ") && text(s, "icon") == Some(icon))
                .map(|(t, _)| t.clone());
            let numbered = self
                .styles
                .iter()
                .filter(|(t, _)| t.starts_with("ArchHiero Icon "))
                .count();
            let tag = same.unwrap_or_else(|| format!("ArchHiero Icon {}", numbered + 1));
            let mut fields = Map::new();
            fields.insert("icon".into(), json!(icon));
            self.style(entry, &tag, fields);
        }
        let color = match text(element, "color") {
            Some("green") => Some(("Green", GREEN)),
            Some("orange") => Some(("Orange", ORANGE)),
            Some("red") => Some(("Red", RED)),
            _ => None,
        };
        if let Some((label, colors)) = color {
            let mut fields = Map::new();
            fields.insert("background".into(), json!(colors.fill));
            fields.insert("stroke".into(), json!(colors.border));
            fields.insert("color".into(), json!(DARK_TEXT));
            self.style(entry, &format!("ArchHiero {label}"), fields);
        }
        let mut own = Map::new();
        for (from, to) in [
            ("fillColor", "background"),
            ("strokeColor", "stroke"),
            ("fontColor", "color"),
        ] {
            if let Some(v) = text(element, from) {
                own.insert(to.into(), json!(v));
            }
        }
        match text(element, "borderStyle") {
            Some("dashed") => {
                own.insert("border".into(), json!("Dashed"));
            }
            Some("dotted") => {
                own.insert("border".into(), json!("Dotted"));
            }
            _ => {}
        }
        if let Some(opacity) = element.get("opacity").and_then(Value::as_f64)
            && opacity != 100.0
        {
            own.insert("opacity".into(), element["opacity"].clone());
        }
        if !own.is_empty() {
            let same = self
                .styles
                .iter()
                .find(|(t, s)| {
                    t.starts_with("ArchHiero Style ") && {
                        let mut s = s.clone();
                        s.remove("tag");
                        s == own
                    }
                })
                .map(|(t, _)| t.clone());
            let numbered = self
                .styles
                .iter()
                .filter(|(t, _)| t.starts_with("ArchHiero Style "))
                .count();
            let tag = same.unwrap_or_else(|| format!("ArchHiero Style {}", numbered + 1));
            self.style(entry, &tag, own);
        }
    }

    fn relationship(
        &mut self,
        connection: &Map<String, Value>,
        resolved: &HashMap<String, Option<usize>>,
    ) -> Option<usize> {
        let source = resolved
            .get(text(connection, "sourceId").unwrap_or_default())
            .copied()
            .flatten();
        let destination = resolved
            .get(text(connection, "targetId").unwrap_or_default())
            .copied()
            .flatten();
        let description =
            trimmed(connection, "description").or_else(|| trimmed(connection, "label"));
        let shown = description.clone().unwrap_or_default();
        let (Some(source), Some(destination)) = (source, destination) else {
            self.report
                .add("Arrows to or from a group were left out", Some(&shown));
            return None;
        };
        if source == destination
            || self.is_ancestor(source, destination)
            || self.is_ancestor(destination, source)
        {
            self.report.add(
                "Arrows between an element and what it’s in were left out",
                Some(&shown),
            );
            return None;
        }
        let instances = self.entries[source].instance_of.is_some()
            && self.entries[destination].instance_of.is_some();
        if !instances && !self.permitted(source, destination) {
            self.report.add(
                "Arrows Structurizr doesn’t allow between those kinds of element were left out",
                Some(&shown),
            );
            return None;
        }
        let model_id = text(connection, "modelId").map(str::to_owned);
        let technology = trimmed(connection, "technology");
        let known = model_id
            .as_ref()
            .and_then(|m| self.relationships_by_model_id.get(m))
            .copied();
        // Between instances, Structurizr only has copies of the relationship between what
        // they're instances of, so that's made too, and the copy linked to it.
        let linked = if instances {
            let (s, d) = (
                self.entries[source].instance_of.unwrap_or(source),
                self.entries[destination].instance_of.unwrap_or(destination),
            );
            Some(self.relate(s, d, description.as_deref(), technology.as_deref(), None))
        } else {
            None
        };
        let r = match known {
            Some(r) => r,
            None => self.relate(
                source,
                destination,
                description.as_deref(),
                technology.as_deref(),
                linked,
            ),
        };
        if let Some(m) = model_id {
            self.relationships_by_model_id.insert(m, r);
        }
        let rel = &mut self.relationships[r];
        for label in list(connection, "labels").iter().filter_map(Value::as_str) {
            add_tag(&mut rel.tags, label);
        }
        if text(connection, "kind") == Some("async") {
            add_tag(&mut rel.tags, built_in_tags::ASYNCHRONOUS);
        }
        if rel.url.is_none() {
            rel.url = text(connection, "url").map(str::to_owned);
        }
        for (k, v) in connection
            .get("properties")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if !rel.properties.iter().any(|(n, _)| n == k) {
                rel.properties.push((k.clone(), v.clone()));
            }
        }
        for p in list(connection, "perspectives") {
            if !rel
                .perspectives
                .iter()
                .any(|q| q.get("name") == p.get("name"))
            {
                rel.perspectives.push(p.clone());
            }
        }
        Some(r)
    }

    /// The relationship from `source` to `destination` described so, made when there's none.
    fn relate(
        &mut self,
        source: usize,
        destination: usize,
        description: Option<&str>,
        technology: Option<&str>,
        linked: Option<usize>,
    ) -> usize {
        if let Some(existing) = self.relationships.iter().position(|r| {
            r.source == source
                && r.destination == destination
                && r.description.as_deref().unwrap_or_default() == description.unwrap_or_default()
        }) {
            return existing;
        }
        let id = self.new_id();
        let at = self.relationships.len();
        self.relationships.push(Relationship {
            id,
            source,
            destination,
            linked,
            description: description.filter(|d| !d.is_empty()).map(str::to_owned),
            technology: technology
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned),
            tags: Vec::new(),
            url: None,
            properties: Vec::new(),
            perspectives: Vec::new(),
        });
        self.entries[source].relationships.push(at);
        at
    }

    // Views.

    /// `diagram`'s view key: its own, when it has one no other view has taken, else one made
    /// from its name.
    fn key_of(&mut self, diagram: &Map<String, Value>) -> String {
        if let Some(own) = diagram
            .get("structurizrView")
            .and_then(|v| v.get("key"))
            .and_then(Value::as_str)
            .filter(|k| !k.is_empty())
            && !self.keys.contains(&own.to_lowercase())
        {
            self.keys.insert(own.to_lowercase());
            return own.to_owned();
        }
        self.key(text(diagram, "name").unwrap_or_default())
    }

    fn key(&mut self, name: &str) -> String {
        let folded = fold_accents(name);
        let mut base = String::new();
        let mut dash = false;
        for c in folded.chars() {
            if c.is_ascii_alphanumeric() {
                if dash && !base.is_empty() {
                    base.push('-');
                }
                dash = false;
                base.push(c);
            } else {
                dash = true;
            }
        }
        if base.is_empty() {
            base = "View".into();
        }
        let mut key = base.clone();
        let mut n = 2;
        while self.keys.contains(&key.to_lowercase()) {
            key = format!("{base}-{n}");
            n += 1;
        }
        self.keys.insert(key.to_lowercase());
        key
    }

    #[allow(clippy::too_many_lines)]
    fn view(
        &mut self,
        diagram: &Map<String, Value>,
        elements: &[Map<String, Value>],
        resolved: &HashMap<String, Option<usize>>,
        steps: &[(Map<String, Value>, Option<usize>)],
    ) {
        let entry_of = |e: &Map<String, Value>| {
            resolved
                .get(text(e, "id").unwrap_or_default())
                .copied()
                .flatten()
        };
        let shown: Vec<(&Map<String, Value>, usize)> = elements
            .iter()
            .filter_map(|e| Some((e, entry_of(e)?)))
            .collect();
        let subtype = text(diagram, "subtype").unwrap_or("context");
        let diagram_id = text(diagram, "id").unwrap_or_default().to_owned();
        let diagram_name = text(diagram, "name").unwrap_or_default().to_owned();
        let boundaries = |kind: &str| -> Vec<(&Map<String, Value>, usize)> {
            shown
                .iter()
                .filter(|(e, _)| {
                    text(e, "kind") == Some("boundary")
                        && text(e, "boundaryType").unwrap_or("system") == kind
                })
                .copied()
                .collect()
        };
        // Of several boundaries, the one round the most elements of `kind`.
        let holding = |list: Vec<(&Map<String, Value>, usize)>, kind: &str| -> Option<usize> {
            let count = |b: &Map<String, Value>| {
                shown
                    .iter()
                    .filter(|(e, _)| {
                        text(e, "kind") == Some(kind) && text(e, "parentId") == text(b, "id")
                    })
                    .count()
            };
            let mut list = list;
            list.sort_by_key(|(b, _)| std::cmp::Reverse(count(b)));
            list.first().map(|(_, e)| *e)
        };
        // The element the diagram says it's of, when it's of the kind its view is of.
        let own_scope = diagram
            .get("structurizrView")
            .and_then(|v| v.get("scopeId"))
            .and_then(Value::as_str)
            .and_then(|id| resolved.get(id).copied().flatten());
        let own = |kind: EntryType| own_scope.filter(|&s| self.entries[s].kind == kind);
        let opened = |kind: EntryType| {
            self.opened_by
                .get(&diagram_id)
                .and_then(|list| list.iter().copied().find(|&e| self.entries[e].kind == kind))
        };
        let first_parent = |kind: EntryType| {
            shown
                .iter()
                .map(|(_, e)| *e)
                .find(|&e| self.entries[e].kind == kind)
                .and_then(|e| self.entries[e].parent)
        };
        let (mut kind, mut scope) = match subtype {
            "deployment" => (ViewKind::Deployment, None),
            "container" => (
                ViewKind::Container,
                own(EntryType::SoftwareSystem)
                    .or_else(|| holding(boundaries("system"), "container"))
                    .or_else(|| opened(EntryType::SoftwareSystem))
                    .or_else(|| first_parent(EntryType::Container)),
            ),
            "component" => (
                ViewKind::Component,
                own(EntryType::Container)
                    .or_else(|| holding(boundaries("container"), "component"))
                    .or_else(|| opened(EntryType::Container))
                    .or_else(|| first_parent(EntryType::Component)),
            ),
            "landscape" => (ViewKind::SystemLandscape, None),
            _ if !shown.is_empty()
                && shown
                    .iter()
                    .all(|(_, e)| self.entries[*e].kind == EntryType::CustomElement) =>
            {
                (ViewKind::Custom, None)
            }
            _ => {
                // A context view is of the system it's named after, as Structurizr names them,
                // else the one that opens a container diagram, else the only blue one.
                let systems: Vec<&(&Map<String, Value>, usize)> = shown
                    .iter()
                    .filter(|(e, _)| text(e, "kind") == Some("system"))
                    .collect();
                let title = context_title(&diagram_name);
                let named: Vec<_> = systems
                    .iter()
                    .filter(|(e, _)| {
                        title
                            .as_deref()
                            .is_some_and(|t| text(e, "label") == Some(t))
                    })
                    .collect();
                let detailed: Vec<_> = systems
                    .iter()
                    .filter(|(e, _)| self.opens_containers(e))
                    .collect();
                let blue: Vec<_> = systems
                    .iter()
                    .filter(|(e, _)| matches!(text(e, "color"), None | Some("blue")))
                    .collect();
                let focus = [named, detailed, blue]
                    .into_iter()
                    .find(|l| l.len() == 1)
                    .map(|l| l[0].1);
                let scope = own(EntryType::SoftwareSystem).or(focus);
                (
                    if scope.is_some() {
                        ViewKind::SystemContext
                    } else {
                        ViewKind::SystemLandscape
                    },
                    scope,
                )
            }
        };
        if matches!(kind, ViewKind::Container | ViewKind::Component) && scope.is_none() {
            self.report.add(
                if kind == ViewKind::Container {
                    "Container diagrams with nothing to show they detail became landscape views"
                } else {
                    "Component diagrams with nothing to show they detail became landscape views"
                },
                Some(&diagram_name),
            );
            kind = ViewKind::SystemLandscape;
            scope = None;
        }

        let mut ids: Vec<String> = Vec::new();
        let mut placed: Vec<Value> = Vec::new();
        let mut external_boundaries = false;
        for &(element, entry) in &shown {
            let e = &self.entries[entry];
            if ids.contains(&e.id) || (Some(entry) == scope && kind != ViewKind::SystemContext) {
                continue;
            }
            if text(element, "kind") == Some("boundary") && e.kind != EntryType::DeploymentNode {
                external_boundaries |= Some(entry) != scope;
                continue;
            }
            let not_in_scope = (kind == ViewKind::Container && Some(entry) == scope)
                || (kind == ViewKind::Component
                    && (Some(entry) == scope
                        || scope.and_then(|s| self.entries[s].parent) == Some(entry)));
            if !kind.allows(e.kind) || not_in_scope || self.clashes(entry, &ids) {
                let what = format!("{} ({diagram_name})", e.name);
                self.report.add(
                    "Elements a Structurizr view of their diagram’s kind can’t show were left out of it",
                    Some(&what),
                );
                continue;
            }
            ids.push(e.id.clone());
            placed.push(
                json!({"id": e.id, "x": position(element, "x"), "y": position(element, "y")}),
            );
        }
        if kind == ViewKind::SystemContext
            && let Some(s) = scope
            && !ids.contains(&self.entries[s].id)
        {
            ids.push(self.entries[s].id.clone());
            placed.insert(0, json!({"id": self.entries[s].id, "x": 0, "y": 0}));
        }
        let mut relationship_views: Vec<Value> = Vec::new();
        let mut added: HashSet<String> = HashSet::new();
        for (connection, r) in steps {
            let Some(r) = *r else {
                continue;
            };
            let rel = &self.relationships[r];
            if ids.contains(&self.entries[rel.source].id)
                && ids.contains(&self.entries[rel.destination].id)
                && added.insert(rel.id.clone())
            {
                let mut m = Map::new();
                m.insert("id".into(), json!(rel.id));
                route_fields(&mut m, connection);
                relationship_views.push(Value::Object(m));
            }
        }
        let key = self.key_of(diagram);
        let mut view = Map::new();
        view.insert("key".into(), json!(key));
        view.insert("title".into(), json!(diagram_name));
        if let Some(d) = trimmed(diagram, "description") {
            view.insert("description".into(), json!(d));
        }
        if let Some(s) = scope {
            let field = if kind == ViewKind::Component {
                "containerId"
            } else {
                "softwareSystemId"
            };
            view.insert(field.into(), json!(self.entries[s].id));
        }
        if kind == ViewKind::Deployment {
            view.insert("environment".into(), json!(environment_of(diagram)));
        }
        if kind == ViewKind::Container && external_boundaries {
            view.insert(
                "externalSoftwareSystemBoundariesVisible".into(),
                json!(true),
            );
        }
        if kind == ViewKind::Component && external_boundaries {
            view.insert("externalContainerBoundariesVisible".into(), json!(true));
        }
        if let Some(layout) = automatic_layout_of(diagram, self.auto_layout) {
            view.insert("automaticLayout".into(), layout);
        }
        view.insert("elements".into(), Value::Array(placed));
        view.insert("relationships".into(), Value::Array(relationship_views));
        if let Some(animations) = self.animations(diagram, elements, resolved, &ids) {
            view.insert("animations".into(), animations);
        }
        self.push_view(kind.list(), Value::Object(view));
        if self.is_top(diagram) {
            self.top_key = Some(key);
        }
        self.view_of.insert(
            diagram_id,
            ViewOf {
                ids: ids.into_iter().collect(),
            },
        );
    }

    /// Whether `element`, a system, opens a container diagram.
    fn opens_containers(&self, element: &Map<String, Value>) -> bool {
        let Some(sub) = text(element, "subDiagramId") else {
            return false;
        };
        self.all
            .iter()
            .any(|d| text(d, "id") == Some(sub) && text(d, "subtype") == Some("container"))
    }

    /// Whether `entry`'s parent or child is already among `ids`, which Structurizr doesn't
    /// allow.
    fn clashes(&self, entry: usize, ids: &[String]) -> bool {
        let e = &self.entries[entry];
        if matches!(
            e.kind,
            EntryType::DeploymentNode | EntryType::InfrastructureNode
        ) || e.instance_of.is_some()
        {
            return false;
        }
        let mut parent = e.parent;
        while let Some(p) = parent {
            if ids.contains(&self.entries[p].id) {
                return true;
            }
            parent = self.entries[p].parent;
        }
        (0..self.entries.len())
            .any(|o| ids.contains(&self.entries[o].id) && self.is_ancestor(entry, o))
    }

    /// A diagram's scenes as animation steps: each shows what the scene shows that none before
    /// did.
    fn animations(
        &mut self,
        diagram: &Map<String, Value>,
        elements: &[Map<String, Value>],
        resolved: &HashMap<String, Option<usize>>,
        ids: &[String],
    ) -> Option<Value> {
        let scenes = list(diagram, "scenes");
        if scenes.is_empty() {
            return None;
        }
        let mut seen: Vec<String> = Vec::new();
        let mut steps: Vec<Vec<String>> = Vec::new();
        for (i, scene) in scenes.iter().enumerate() {
            let scene_tags: Vec<&str> = scene
                .get("tags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let shown: Vec<String> = elements
                .iter()
                .filter(|e| {
                    let tags = list(e, "tags");
                    tags.is_empty()
                        || tags
                            .iter()
                            .filter_map(Value::as_str)
                            .any(|t| scene_tags.contains(&t))
                })
                .filter_map(|e| {
                    resolved
                        .get(text(e, "id").unwrap_or_default())
                        .copied()
                        .flatten()
                })
                .map(|e| self.entries[e].id.clone())
                .filter(|id| ids.contains(id))
                .collect();
            if i > 0 && seen.iter().any(|id| !shown.contains(id)) {
                self.report.add(
                    "Scenes that hide what an earlier scene showed became steps that only add",
                    text(diagram, "name"),
                );
            }
            let mut step: Vec<String> = Vec::new();
            for id in shown {
                if !seen.contains(&id) {
                    seen.push(id.clone());
                    step.push(id);
                }
            }
            if !step.is_empty() {
                steps.push(step);
            }
        }
        Some(Value::Array(
            steps
                .into_iter()
                .enumerate()
                .map(|(i, elements)| json!({"order": i + 1, "elements": elements}))
                .collect(),
        ))
    }

    /// A sequence diagram as a dynamic view, of the elements its participants are named after.
    #[allow(clippy::too_many_lines)]
    fn sequence_diagram(&mut self, diagram: &Map<String, Value>, parent_id: Option<&str>) {
        let parent_ids: HashSet<String> = parent_id
            .and_then(|p| self.view_of.get(p))
            .map(|v| v.ids.clone())
            .unwrap_or_default();
        let mut participants: HashMap<String, usize> = HashMap::new();
        for element in list(diagram, "elements").iter().map(object) {
            let label = text(&element, "label").unwrap_or_default().to_owned();
            use EntryType as T;
            let types: &[EntryType] = if text(&element, "kind") == Some("actor") {
                &[T::Person]
            } else {
                &[
                    T::Component,
                    T::Container,
                    T::SoftwareSystem,
                    T::Person,
                    T::CustomElement,
                ]
            };
            let lower = label.trim().to_lowercase();
            let matches: Vec<usize> = (0..self.entries.len())
                .filter(|&e| {
                    types.contains(&self.entries[e].kind)
                        && self.entries[e].name.to_lowercase() == lower
                })
                .collect();
            let entry = matches
                .iter()
                .copied()
                .find(|&e| parent_ids.contains(&self.entries[e].id))
                .or_else(|| matches.first().copied());
            let entry = match entry {
                Some(e) => e,
                None => {
                    let kind = if text(&element, "kind") == Some("actor") {
                        T::Person
                    } else {
                        T::SoftwareSystem
                    };
                    let e = self.entry(kind, &label, None, None, None);
                    self.report.add(
                        "Participants named after nothing on a C4 diagram became people or systems",
                        Some(&label),
                    );
                    e
                }
            };
            participants.insert(text(&element, "id").unwrap_or_default().to_owned(), entry);
        }
        // In scope: the container of its components, else the system of its containers.
        let used: Vec<usize> = participants.values().copied().collect();
        let parents = |kind: EntryType| -> Vec<usize> {
            let mut out = Vec::new();
            for &e in &used {
                if self.entries[e].kind == kind
                    && let Some(p) = self.entries[e].parent
                    && !out.contains(&p)
                {
                    out.push(p);
                }
            }
            out
        };
        let (components, containers) =
            (parents(EntryType::Component), parents(EntryType::Container));
        let scope = if components.len() == 1 {
            Some(components[0])
        } else if !components.is_empty() {
            None
        } else if containers.len() == 1 {
            Some(containers[0])
        } else {
            None
        };
        let fits = |this: &Self, entry: usize| {
            let kind = this.entries[entry].kind;
            if matches!(kind, EntryType::Person | EntryType::CustomElement) {
                return true;
            }
            let Some(scope) = scope else {
                return kind == EntryType::SoftwareSystem;
            };
            if entry == scope || Some(entry) == this.entries[scope].parent {
                return false;
            }
            this.entries[scope].kind == EntryType::Container || kind != EntryType::Component
        };
        let diagram_name = text(diagram, "name").unwrap_or_default().to_owned();
        let mut steps: Vec<Value> = Vec::new();
        let mut step_ids: Vec<String> = Vec::new();
        let mut ids: Vec<String> = Vec::new();
        for message in list(diagram, "connections").iter().map(object) {
            let source = participants
                .get(text(&message, "sourceId").unwrap_or_default())
                .copied();
            let destination = participants
                .get(text(&message, "targetId").unwrap_or_default())
                .copied();
            let label = trimmed(&message, "label");
            let what = label.clone().unwrap_or_else(|| diagram_name.clone());
            let (Some(source), Some(destination)) = (source, destination) else {
                self.report.add(
                    "Messages a Structurizr dynamic view can’t show were left out",
                    Some(&what),
                );
                continue;
            };
            if source == destination
                || !fits(self, source)
                || !fits(self, destination)
                || self.is_ancestor(source, destination)
                || self.is_ancestor(destination, source)
            {
                self.report.add(
                    "Messages a Structurizr dynamic view can’t show were left out",
                    Some(&what),
                );
                continue;
            }
            if text(&message, "kind") == Some("return")
                && let Some(call) = self
                    .relationships
                    .iter()
                    .find(|r| r.source == destination && r.destination == source)
                    .map(|r| r.id.clone())
                && step_ids.contains(&call)
            {
                let mut m = Map::new();
                m.insert("id".into(), json!(call));
                if let Some(label) = &label {
                    m.insert("description".into(), json!(label));
                }
                m.insert("order".into(), json!((steps.len() + 1).to_string()));
                m.insert("response".into(), json!(true));
                steps.push(Value::Object(m));
                continue;
            }
            let wanted = label.clone().unwrap_or_default();
            let found = self
                .relationships
                .iter()
                .position(|r| {
                    r.source == source
                        && r.destination == destination
                        && r.description.as_deref().unwrap_or_default() == wanted
                })
                .or_else(|| {
                    self.relationships
                        .iter()
                        .position(|r| r.source == source && r.destination == destination)
                });
            let r = match found {
                Some(r) => r,
                None => {
                    if !self.permitted(source, destination) {
                        self.report.add(
                            "Messages a Structurizr dynamic view can’t show were left out",
                            Some(&what),
                        );
                        continue;
                    }
                    let r = self.relate(source, destination, label.as_deref(), None, None);
                    self.report.add(
                        "Messages with no matching relationship added one to the model",
                        Some(&wanted),
                    );
                    r
                }
            };
            for e in [source, destination] {
                let id = self.entries[e].id.clone();
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            let rel = &self.relationships[r];
            let mut m = Map::new();
            m.insert("id".into(), json!(rel.id));
            if let Some(label) = label.filter(|l| Some(l) != rel.description.as_ref()) {
                m.insert("description".into(), json!(label));
            }
            m.insert("order".into(), json!((steps.len() + 1).to_string()));
            step_ids.push(rel.id.clone());
            steps.push(Value::Object(m));
        }
        let key = self.key(&diagram_name);
        let mut view = Map::new();
        view.insert("key".into(), json!(key));
        view.insert("title".into(), json!(diagram_name));
        if let Some(d) = trimmed(diagram, "description") {
            view.insert("description".into(), json!(d));
        }
        if let Some(s) = scope {
            view.insert("elementId".into(), json!(self.entries[s].id));
        }
        // Its steps are in order, but have nowhere drawn for Structurizr to place them.
        view.insert("automaticLayout".into(), auto_layout());
        view.insert(
            "elements".into(),
            Value::Array(
                ids.iter()
                    .map(|id| json!({"id": id, "x": 0, "y": 0}))
                    .collect(),
            ),
        );
        view.insert("relationships".into(), Value::Array(steps));
        self.push_view("dynamicViews", Value::Object(view));
    }

    /// Types of people and systems, such as "Customer": the word Structurizr uses for them
    /// all, when all of them have the same one, else a tag on each.
    fn terminology(&mut self) -> Map<String, Value> {
        let mut terms = Map::new();
        for (kind, term) in [
            (EntryType::Person, "person"),
            (EntryType::SoftwareSystem, "softwareSystem"),
        ] {
            let all: Vec<usize> = (0..self.entries.len())
                .filter(|&e| self.entries[e].kind == kind)
                .collect();
            let mut names: Vec<Option<String>> = Vec::new();
            for &e in &all {
                let name = self.entries[e].type_name.clone();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            if let [Some(only)] = names.as_slice() {
                terms.insert(term.into(), json!(only));
                continue;
            }
            for e in all {
                if let Some(type_name) = self.entries[e].type_name.clone() {
                    add_tag(&mut self.entries[e].tags, &type_name);
                    self.report.add(
                        "Types of people and systems, such as [Customer], became tags",
                        Some(&type_name),
                    );
                }
            }
        }
        terms
    }

    // The workspace.

    fn relationship_json(&self, r: usize) -> Value {
        let rel = &self.relationships[r];
        let mut m = Map::new();
        m.insert("id".into(), json!(rel.id));
        m.insert("sourceId".into(), json!(self.entries[rel.source].id));
        m.insert(
            "destinationId".into(),
            json!(self.entries[rel.destination].id),
        );
        if let Some(d) = &rel.description {
            m.insert("description".into(), json!(d));
        }
        if let Some(t) = &rel.technology {
            m.insert("technology".into(), json!(t));
        }
        if rel.tags.iter().any(|t| t == built_in_tags::ASYNCHRONOUS) {
            m.insert("interactionStyle".into(), json!("Asynchronous"));
        } else if rel.tags.iter().any(|t| t == built_in_tags::SYNCHRONOUS) {
            m.insert("interactionStyle".into(), json!("Synchronous"));
        }
        // A copy between instances has no tags of its own, as Structurizr makes it.
        let tags = match rel.linked {
            Some(linked) => {
                m.insert(
                    "linkedRelationshipId".into(),
                    json!(self.relationships[linked].id),
                );
                rel.tags.join(",")
            }
            None => tags_with(&["Relationship"], &rel.tags),
        };
        m.insert("tags".into(), json!(tags));
        if let Some(u) = &rel.url {
            m.insert("url".into(), json!(u));
        }
        if !rel.properties.is_empty() {
            m.insert(
                "properties".into(),
                Value::Object(rel.properties.iter().cloned().collect()),
            );
        }
        if !rel.perspectives.is_empty() {
            m.insert(
                "perspectives".into(),
                Value::Array(rel.perspectives.clone()),
            );
        }
        Value::Object(m)
    }

    fn base_json(&self, e: usize) -> Map<String, Value> {
        let entry = &self.entries[e];
        let mut m = Map::new();
        m.insert("id".into(), json!(entry.id));
        if entry.instance_of.is_none() {
            m.insert("name".into(), json!(entry.name));
        }
        if let Some(d) = &entry.description {
            m.insert("description".into(), json!(d));
        }
        m.insert(
            "tags".into(),
            json!(tags_with(entry.kind.built_in(), &entry.tags)),
        );
        if let Some(u) = &entry.url {
            m.insert("url".into(), json!(u));
        }
        if !entry.properties.is_empty() {
            m.insert(
                "properties".into(),
                Value::Object(entry.properties.iter().cloned().collect()),
            );
        }
        if !entry.perspectives.is_empty() {
            m.insert(
                "perspectives".into(),
                Value::Array(entry.perspectives.clone()),
            );
        }
        if let Some(g) = &entry.group {
            m.insert("group".into(), json!(g));
        }
        if let Some(t) = &entry.technology
            && !matches!(entry.kind, EntryType::Person | EntryType::SoftwareSystem)
        {
            m.insert("technology".into(), json!(t));
        }
        if !entry.relationships.is_empty() {
            m.insert(
                "relationships".into(),
                Value::Array(
                    entry
                        .relationships
                        .iter()
                        .map(|&r| self.relationship_json(r))
                        .collect(),
                ),
            );
        }
        m
    }

    fn of(&self, kind: EntryType, parent: Option<usize>) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&e| self.entries[e].kind == kind && self.entries[e].parent == parent)
            .collect()
    }

    fn node_json(&self, n: usize) -> Value {
        let mut m = self.base_json(n);
        m.insert("environment".into(), json!(self.entries[n].environment));
        m.insert(
            "instances".into(),
            json!(
                self.entries[n]
                    .instances
                    .clone()
                    .unwrap_or_else(|| "1".into())
            ),
        );
        let children = self.of(EntryType::DeploymentNode, Some(n));
        if !children.is_empty() {
            m.insert(
                "children".into(),
                Value::Array(children.into_iter().map(|c| self.node_json(c)).collect()),
            );
        }
        let infrastructure = self.of(EntryType::InfrastructureNode, Some(n));
        if !infrastructure.is_empty() {
            m.insert(
                "infrastructureNodes".into(),
                Value::Array(
                    infrastructure
                        .into_iter()
                        .map(|i| {
                            let mut b = self.base_json(i);
                            b.insert("environment".into(), json!(self.entries[i].environment));
                            Value::Object(b)
                        })
                        .collect(),
                ),
            );
        }
        for (kind, key, of_key) in [
            (
                EntryType::SoftwareSystemInstance,
                "softwareSystemInstances",
                "softwareSystemId",
            ),
            (
                EntryType::ContainerInstance,
                "containerInstances",
                "containerId",
            ),
        ] {
            let instances = self.of(kind, Some(n));
            if !instances.is_empty() {
                m.insert(
                    key.into(),
                    Value::Array(
                        instances
                            .into_iter()
                            .map(|i| {
                                let mut b = self.base_json(i);
                                b.insert("environment".into(), json!(self.entries[i].environment));
                                b.insert("instanceId".into(), json!(1));
                                let of = self.entries[i]
                                    .instance_of
                                    .map(|o| self.entries[o].id.clone());
                                b.insert(of_key.into(), json!(of));
                                Value::Object(b)
                            })
                            .collect(),
                    ),
                );
            }
        }
        Value::Object(m)
    }

    fn workspace(&mut self) -> Value {
        let used: HashSet<EntryType> = self.entries.iter().map(|e| e.kind).collect();
        let mut element_styles: Vec<Value> = [
            ("Person", EntryType::Person),
            ("Software System", EntryType::SoftwareSystem),
            ("Container", EntryType::Container),
            ("Component", EntryType::Component),
        ]
        .into_iter()
        .filter(|(_, kind)| used.contains(kind))
        .map(|(tag, _)| {
            let mut s = json!({
                "tag": tag,
                "background": hiero_core::palette::BLUE.fill,
                "stroke": hiero_core::palette::BLUE.border,
                "color": DARK_TEXT,
            });
            if tag == "Person" {
                s["shape"] = json!("Person");
            }
            s
        })
        .collect();
        let terminology = self.terminology();
        element_styles.extend(self.styles.iter().map(|(_, s)| Value::Object(s.clone())));
        let main = self.all.first().cloned().unwrap_or_default();
        let mut model = Map::new();
        if self.nested_groups {
            model.insert(
                "properties".into(),
                json!({"structurizr.groupSeparator": GROUP_SEPARATOR}),
            );
        }
        let people: Vec<Value> = self
            .of(EntryType::Person, None)
            .into_iter()
            .map(|e| Value::Object(self.base_json(e)))
            .collect();
        if !people.is_empty() {
            model.insert("people".into(), Value::Array(people));
        }
        let custom: Vec<Value> = self
            .of(EntryType::CustomElement, None)
            .into_iter()
            .map(|e| {
                let mut b = self.base_json(e);
                if let Some(m) = &self.entries[e].metadata {
                    b.insert("metadata".into(), json!(m));
                }
                Value::Object(b)
            })
            .collect();
        if !custom.is_empty() {
            model.insert("customElements".into(), Value::Array(custom));
        }
        let systems: Vec<Value> = self
            .of(EntryType::SoftwareSystem, None)
            .into_iter()
            .map(|s| {
                let mut b = self.base_json(s);
                let containers = self.of(EntryType::Container, Some(s));
                if !containers.is_empty() {
                    b.insert(
                        "containers".into(),
                        Value::Array(
                            containers
                                .into_iter()
                                .map(|c| {
                                    let mut cb = self.base_json(c);
                                    let components = self.of(EntryType::Component, Some(c));
                                    if !components.is_empty() {
                                        cb.insert(
                                            "components".into(),
                                            Value::Array(
                                                components
                                                    .into_iter()
                                                    .map(|x| Value::Object(self.base_json(x)))
                                                    .collect(),
                                            ),
                                        );
                                    }
                                    Value::Object(cb)
                                })
                                .collect(),
                        ),
                    );
                }
                Value::Object(b)
            })
            .collect();
        if !systems.is_empty() {
            model.insert("softwareSystems".into(), Value::Array(systems));
        }
        let nodes: Vec<Value> = self
            .of(EntryType::DeploymentNode, None)
            .into_iter()
            .map(|n| self.node_json(n))
            .collect();
        if !nodes.is_empty() {
            model.insert("deploymentNodes".into(), Value::Array(nodes));
        }
        let mut views: Map<String, Value> = self
            .views
            .iter()
            .map(|(l, v)| ((*l).to_owned(), Value::Array(v.clone())))
            .collect();
        let mut configuration = Map::new();
        // The diagram exported, which the others are under: the top again when imported.
        if let Some(top) = &self.top_key {
            configuration.insert("defaultView".into(), json!(top));
        }
        if !element_styles.is_empty() {
            configuration.insert("styles".into(), json!({"elements": element_styles}));
        }
        if !terminology.is_empty() {
            configuration.insert("terminology".into(), Value::Object(terminology));
        }
        views.insert("configuration".into(), Value::Object(configuration));
        let mut workspace = Map::new();
        workspace.insert(
            "name".into(),
            json!(text(&main, "name").unwrap_or_default()),
        );
        if let Some(d) = trimmed(&main, "description") {
            workspace.insert("description".into(), json!(d));
        }
        workspace.insert("model".into(), Value::Object(model));
        workspace.insert("views".into(), Value::Object(views));
        Value::Object(workspace)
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
