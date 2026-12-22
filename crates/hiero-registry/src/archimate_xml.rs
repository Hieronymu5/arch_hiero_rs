//! Open Group ArchiMate 3 Model Exchange files (`.xml`), as Archi and other tools export them,
//! read as diagrams, following the prototype's `archimate-xml-import.ts`: a model with one view
//! is one ArchiMate 4 diagram; a model with more is a Conceptual - High Level overview, with a
//! block for each view in a group for its folder (or, without folders, for the domain most of
//! its elements are in), each block opening its view's diagram, a sub diagram of the overview.
//!
//! What has no ArchiMate 4 kind of its own becomes the nearest, as ArchiMate 4 merged them:
//! business, application, and technology processes, functions, interactions, events, and
//! services become the common ones, a constraint a requirement, a contract or representation a
//! business object, and a gap an assessment. A view's notes and groups become groupings.

use std::collections::{BTreeMap, BTreeSet};

use hiero_archimate::model::{ArchimateKind, Domain};
use hiero_core::file::{DIAGRAM_FILE_FORMAT, DIAGRAM_FILE_VERSION};
use roxmltree::{Document, Node};
use serde_json::{Value, json};

use crate::DiagramFile;

const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

/// What a model exchange file reads as: its diagrams, and what wasn't imported as it was, a
/// sentence each.
#[derive(Debug, Clone, PartialEq)]
pub struct XmlImport {
    pub file: DiagramFile,
    pub warnings: Vec<String>,
}

/// Whether `text` looks like an Open Group ArchiMate Model Exchange file: a `<model>` in the
/// Open Group's ArchiMate namespace, near its start.
pub fn is_archimate_xml(text: &str) -> bool {
    let head: String = text.chars().take(1024).collect::<String>().to_lowercase();
    head.contains("<model") && head.contains("http://www.opengroup.org/xsd/archimate/")
}

/// The diagrams in the model exchange file `text`, made at `now`, or why it can't be read, as a
/// sentence to show.
pub fn read_archimate_xml(text: &str, now: &str) -> Result<XmlImport, String> {
    let doc =
        Document::parse(text).map_err(|_| "The XML file isn’t well-formed XML.".to_owned())?;
    let root = doc.root_element();
    if root.tag_name().name() != "model" {
        return Err(
            "The XML file isn’t an Open Group ArchiMate Model Exchange file (missing <model> root)."
                .into(),
        );
    }
    if root
        .tag_name()
        .namespace()
        .is_some_and(|ns| !ns.contains("opengroup.org/xsd/archimate"))
    {
        return Err("The XML file isn’t an Open Group ArchiMate Model Exchange file.".into());
    }
    let model_id = root
        .attribute("identifier")
        .filter(|i| !i.is_empty())
        .unwrap_or("model");
    let model_name = Some(child_text(root, "name"))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "ArchiMate Model".into());
    let elements = model_elements(root);
    let relationships = model_relationships(root);
    let folders = view_folders(root);
    let views = find_views(root);
    if views.is_empty() {
        return Err("The ArchiMate XML file has no diagram views in it.".into());
    }
    let model = Model {
        elements: &elements,
        relationships: &relationships,
        now,
    };
    let mut warnings = Vec::new();
    let converted: Vec<View> = views
        .iter()
        .enumerate()
        .map(|(index, view)| convert_view(*view, index, model_id, &model, &mut warnings))
        .collect();
    let wrap = |diagram: Value, parent: Option<&str>| {
        let mut file = json!({
            "format": DIAGRAM_FILE_FORMAT,
            "version": DIAGRAM_FILE_VERSION,
            "diagram": diagram,
        });
        if let Some(parent) = parent {
            file["parentId"] = json!(parent);
        }
        file
    };
    let containers = |view: View| view.subs.into_iter().map(|(p, d)| wrap(d, Some(&p)));
    let file = if converted.len() == 1 {
        let only = converted.into_iter().next().expect("one view");
        let top = wrap(only.diagram.clone(), None);
        crate::diagram_files_from(&top, &containers(only).collect::<Vec<_>>())
    } else {
        let overview = overview(model_id, &model_name, &converted, &folders, now);
        let parent = overview["id"].as_str().unwrap_or_default().to_owned();
        let mut subs = Vec::new();
        for view in converted {
            subs.push(wrap(view.diagram.clone(), Some(&parent)));
            subs.extend(containers(view));
        }
        crate::diagram_files_from(&wrap(overview, None), &subs)
    }
    .map_err(|e| e.0)?;
    Ok(XmlImport { file, warnings })
}

/// An element of the model: its type, as `xsi:type` names it, and its name.
struct ModelElement {
    xsi_type: String,
    name: String,
}

/// A relationship of the model.
struct ModelRelationship {
    xsi_type: String,
    name: String,
    access_type: Option<String>,
    modifier: Option<String>,
    directed: bool,
}

/// A view as a diagram, with the view's id, and the diagrams of its collapsed containers, each
/// with the id of the diagram it's under.
struct View {
    id: String,
    diagram: Value,
    subs: Vec<(String, Value)>,
}

/// The model's elements and relationships, and the time the diagrams are made at.
struct Model<'m> {
    elements: &'m BTreeMap<String, ModelElement>,
    relationships: &'m BTreeMap<String, ModelRelationship>,
    now: &'m str,
}

/// The ArchiMate 4 kind an exchange file's element type is drawn as, and a junction's type.
fn kind_of(xsi_type: &str) -> Option<(&'static str, Option<&'static str>)> {
    let kind = match xsi_type {
        "Resource" => "resource",
        "Capability" => "capability",
        "ValueStream" => "value-stream",
        "CourseOfAction" => "course-of-action",
        "Stakeholder" => "stakeholder",
        "Driver" => "driver",
        "Assessment" | "Gap" => "assessment",
        "Goal" => "goal",
        "Outcome" => "outcome",
        "Principle" => "principle",
        "Requirement" | "Constraint" => "requirement",
        "Meaning" => "meaning",
        "Value" => "value",
        "BusinessActor" => "business-actor",
        "BusinessRole" => "role",
        "BusinessCollaboration" | "ApplicationCollaboration" | "TechnologyCollaboration" => {
            "collaboration"
        }
        "BusinessInterface" => "business-interface",
        "BusinessProcess"
        | "BusinessInteraction"
        | "ApplicationInteraction"
        | "ApplicationProcess"
        | "TechnologyProcess"
        | "TechnologyInteraction" => "process",
        "BusinessFunction" | "ApplicationFunction" | "TechnologyFunction" => "function",
        "BusinessEvent" | "ApplicationEvent" | "TechnologyEvent" | "ImplementationEvent" => "event",
        "BusinessService" | "ApplicationService" | "TechnologyService" => "service",
        "BusinessObject" | "Contract" | "Representation" => "business-object",
        "Product" => "product",
        "ApplicationComponent" => "application-component",
        "ApplicationInterface" => "application-interface",
        "DataObject" => "data-object",
        "Node" => "node",
        "Device" => "device",
        "SystemSoftware" => "system-software",
        "TechnologyInterface" => "technology-interface",
        "Path" => "path",
        "CommunicationNetwork" => "communication-network",
        "Artifact" => "artifact",
        "Equipment" => "equipment",
        "Facility" => "facility",
        "DistributionNetwork" => "distribution-network",
        "Material" => "material",
        "WorkPackage" => "work-package",
        "Deliverable" => "deliverable",
        "Plateau" => "plateau",
        "Grouping" => "grouping",
        "Location" => "location",
        "AndJunction" | "Junction" => return Some(("junction", Some("and"))),
        "OrJunction" => return Some(("junction", Some("or"))),
        _ => return None,
    };
    Some((kind, None))
}

/// The relationship an exchange file's relationship type is.
fn relation_of(xsi_type: &str) -> &'static str {
    match xsi_type {
        "Composition" => "composition",
        "Aggregation" => "aggregation",
        "Assignment" => "assignment",
        "Realization" => "realization",
        "Serving" => "serving",
        "Access" => "access",
        "Influence" => "influence",
        "Triggering" => "triggering",
        "Flow" => "flow",
        "Specialization" => "specialization",
        _ => "association",
    }
}

/// How much bigger than in the file a view is drawn, so its usual 120 × 55 boxes read well.
/// Boxes are at least 40 × 32, so slim stacked ones keep their spacing.
const SCALE: f64 = 1.2;

fn model_elements(root: Node) -> BTreeMap<String, ModelElement> {
    let Some(container) = child(root, "elements") else {
        return BTreeMap::new();
    };
    children(container, "element")
        .filter_map(|e| {
            let id = e.attribute("identifier").filter(|i| !i.is_empty())?;
            Some((
                id.to_owned(),
                ModelElement {
                    xsi_type: xsi_type(e),
                    name: child_text(e, "name"),
                },
            ))
        })
        .collect()
}

fn model_relationships(root: Node) -> BTreeMap<String, ModelRelationship> {
    let Some(container) = child(root, "relationships") else {
        return BTreeMap::new();
    };
    children(container, "relationship")
        .filter_map(|r| {
            let id = r.attribute("identifier").filter(|i| !i.is_empty())?;
            Some((
                id.to_owned(),
                ModelRelationship {
                    xsi_type: Some(xsi_type(r))
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| "Association".into()),
                    name: child_text(r, "name"),
                    access_type: r.attribute("accessType").map(str::to_owned),
                    modifier: r.attribute("modifier").map(str::to_owned),
                    directed: r.attribute("isDirected") == Some("true"),
                },
            ))
        })
        .collect()
}

/// Each view's folder under the organisation's Views, as "Folder / Subfolder", by view id.
fn view_folders(root: Node) -> BTreeMap<String, String> {
    fn find_views<'a, 'i>(parent: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
        children(parent, "item").find_map(|item| {
            if child_text(item, "label").eq_ignore_ascii_case("views") {
                Some(item)
            } else {
                find_views(item)
            }
        })
    }
    fn walk(item: Node, path: &[String], folders: &mut BTreeMap<String, String>) {
        for child_item in children(item, "item") {
            if let Some(view) = child_item.attribute("identifierRef") {
                if !path.is_empty() {
                    folders.insert(view.to_owned(), path.join(" / "));
                }
            } else {
                let label = child_text(child_item, "label");
                let mut deeper = path.to_vec();
                if !label.is_empty() {
                    deeper.push(label);
                }
                walk(child_item, &deeper, folders);
            }
        }
    }
    let mut folders = BTreeMap::new();
    if let Some(views) = child(root, "organizations").and_then(find_views) {
        walk(views, &[], &mut folders);
    }
    folders
}

fn find_views<'a, 'i>(root: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    let Some(views) = child(root, "views") else {
        return Vec::new();
    };
    children(child(views, "diagrams").unwrap_or(views), "view").collect()
}

/// A view's node, as read.
struct RawNode<'a> {
    id: String,
    xsi_type: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    element_ref: Option<&'a str>,
    label: String,
    children: Vec<RawNode<'a>>,
}

/// How far (in the file's pixels) a node can reach outside its container before the container
/// is taken as collapsed.
const COLLAPSED_OVERFLOW: f64 = 8.0;

impl RawNode<'_> {
    /// Whether the node is a collapsed container, as BiZZdesign exports them: a small box whose
    /// children are still in the file, where they'd be with the box open, outside it.
    fn collapsed(&self) -> bool {
        let t = COLLAPSED_OVERFLOW;
        self.children.iter().any(|c| {
            c.x < self.x - t
                || c.y < self.y - t
                || c.x + c.w > self.x + self.w + t
                || c.y + c.h > self.y + self.h + t
                || c.w >= self.w
                || c.h >= self.h
        })
    }
}

/// The nodes in `parent`, each with those inside it. Nodes without an identifier are numbered
/// with `unnamed`.
fn read_nodes<'a>(parent: Node<'a, '_>, unnamed: &mut usize) -> Vec<RawNode<'a>> {
    children(parent, "node")
        .map(|n| {
            let id = n
                .attribute("identifier")
                .filter(|i| !i.is_empty())
                .map_or_else(
                    || {
                        *unnamed += 1;
                        format!("node-{unnamed}")
                    },
                    str::to_owned,
                );
            let number = |name: &str, default: f64| {
                n.attribute(name)
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(default)
            };
            RawNode {
                id,
                xsi_type: Some(xsi_type(n))
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| "Element".into()),
                x: number("x", 0.0),
                y: number("y", 0.0),
                w: number("w", 120.0),
                h: number("h", 55.0),
                element_ref: n.attribute("elementRef"),
                label: child_text(n, "label"),
                children: read_nodes(n, unnamed),
            }
        })
        .collect()
}

fn convert_view(
    view: Node,
    index: usize,
    model_id: &str,
    model: &Model,
    warnings: &mut Vec<String>,
) -> View {
    let view_id = view
        .attribute("identifier")
        .filter(|i| !i.is_empty())
        .map_or_else(|| format!("view-{}", index + 1), str::to_owned);
    let name = Some(child_text(view, "name"))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| view_id.clone());
    let documentation = child_text(view, "documentation");
    let nodes = read_nodes(view, &mut 0);
    let connections: Vec<Node> = children(view, "connection").collect();
    let id = format!("archimate-xml-{}-{}", slug(model_id), slug(&view_id));
    let (diagram, subs) = build_diagram(
        model,
        &id,
        &name,
        &documentation,
        &nodes,
        &connections,
        warnings,
    );
    View {
        id: view_id,
        diagram,
        subs,
    }
}

/// The ArchiMate diagram `id` of the nodes `roots`, and those inside them, with the
/// `xml_connections` between them; and the diagrams of the collapsed containers among them, which
/// their boxes open, each with the id of the diagram it's under.
#[expect(
    clippy::too_many_lines,
    reason = "one view, step by step, as the prototype's"
)]
fn build_diagram(
    model: &Model,
    id: &str,
    name: &str,
    documentation: &str,
    roots: &[RawNode],
    xml_connections: &[Node],
    warnings: &mut Vec<String>,
) -> (Value, Vec<(String, Value)>) {
    // Each node with its container's id, and whether it's collapsed: a collapsed container's
    // nodes go in a diagram of their own, which it opens.
    fn flatten<'n, 'a>(
        nodes: &'n [RawNode<'a>],
        parent: Option<&'n str>,
        out: &mut Vec<(&'n RawNode<'a>, Option<&'n str>, bool)>,
    ) {
        for n in nodes {
            let collapsed = n.collapsed();
            out.push((n, parent, collapsed));
            if !collapsed {
                flatten(&n.children, Some(&n.id), out);
            }
        }
    }
    let model_elements = model.elements;
    let model_relationships = model.relationships;
    let now = model.now;
    let mut nodes = Vec::new();
    flatten(roots, None, &mut nodes);
    let min = |f: fn(&RawNode) -> f64| {
        let m = nodes.iter().map(|n| f(n.0)).fold(f64::INFINITY, f64::min);
        if m.is_finite() { m } else { 0.0 }
    };
    let (min_x, min_y) = (min(|n| n.x), min(|n| n.y));
    let map_x = |v: f64| ((v - min_x) * SCALE + 20.0).round();
    let map_y = |v: f64| ((v - min_y) * SCALE + 20.0).round();
    let size = |v: f64, least: f64| (v * SCALE).round().max(least);

    let mut kinds: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut labels: BTreeMap<String, String> = BTreeMap::new();
    let mut elements: Vec<Value> = Vec::new();
    let mut subs: Vec<(String, Value)> = Vec::new();
    for &(n, parent_id, collapsed) in &nodes {
        let (kind, junction, label) = if n.xsi_type == "Label" || n.xsi_type == "Container" {
            let fallback = if n.xsi_type == "Label" {
                "Note"
            } else {
                "Group"
            };
            let label = if n.label.is_empty() {
                fallback.to_owned()
            } else {
                n.label.clone()
            };
            ("grouping", None, label)
        } else {
            let Some(element) = n.element_ref.and_then(|r| model_elements.get(r)) else {
                warnings.push(format!(
                    "View “{name}”: skipped node {} with missing element reference.",
                    n.id
                ));
                continue;
            };
            let (kind, junction) = kind_of(&element.xsi_type).unwrap_or_else(|| {
                warnings.push(format!(
                    "View “{name}”: mapped unsupported type “{}” to Grouping.",
                    element.xsi_type
                ));
                ("grouping", None)
            });
            let label = if element.name.is_empty() {
                element.xsi_type.clone()
            } else {
                element.name.clone()
            };
            (kind, junction, label)
        };
        let junction_kind = kind == "junction";
        let parent = parent_id.filter(|p| {
            kinds
                .get(*p)
                .is_some_and(|parent| can_contain(parent, kind))
        });
        let label = if label.is_empty() {
            "Element".to_owned()
        } else {
            label
        };
        let mut element = json!({
            "id": n.id,
            "kind": kind,
            "label": clamp(&label, hiero_core::engine::LABEL_MAX),
            "x": map_x(n.x),
            "y": map_y(n.y),
            "width": if junction_kind { 20.0 } else { size(n.w, 40.0) },
            "height": if junction_kind { 20.0 } else { size(n.h, 32.0) },
        });
        if collapsed {
            let sub_id = format!("{id}-{}", slug(&n.id));
            let (sub, deeper) = build_diagram(
                model,
                &sub_id,
                &label,
                &format!("Contents of {label} from {name}."),
                &n.children,
                xml_connections,
                warnings,
            );
            element["subDiagramId"] = json!(sub_id);
            subs.push((id.to_owned(), sub));
            subs.extend(deeper);
        }
        if let Some(parent) = parent {
            element["parentId"] = json!(parent);
        }
        if junction == Some("or") {
            element["junctionType"] = json!("or");
        }
        kinds.insert(n.id.clone(), kind);
        labels.insert(n.id.clone(), label);
        elements.push(element);
    }

    let mut connections: Vec<Value> = Vec::new();
    let mut pairs: BTreeSet<(String, String)> = BTreeSet::new();
    let mut ids: BTreeSet<String> = kinds.keys().cloned().collect();
    for &c in xml_connections {
        let mut id = c
            .attribute("identifier")
            .filter(|i| !i.is_empty())
            .map_or_else(|| format!("rel-{}", connections.len() + 1), str::to_owned);
        while ids.contains(&id) {
            id.push_str("-c");
        }
        let source = c.attribute("source").unwrap_or_default();
        let target = c.attribute("target").unwrap_or_default();
        if !kinds.contains_key(source) || !kinds.contains_key(target) {
            continue;
        }
        if source == target {
            warnings.push(format!(
                "View “{name}”: skipped self-referencing relationship."
            ));
            continue;
        }
        if !pairs.insert((source.to_owned(), target.to_owned())) {
            warnings.push(format!(
                "View “{name}”: skipped duplicate relationship from “{}” to “{}”.",
                labels[source], labels[target]
            ));
            continue;
        }
        ids.insert(id.clone());
        let relationship = c
            .attribute("relationshipRef")
            .and_then(|r| model_relationships.get(r));
        let relation = relationship.map_or("association", |r| relation_of(&r.xsi_type));
        let mut connection = json!({ "id": id, "sourceId": source, "targetId": target });
        if let Some(r) = relationship.filter(|r| !r.name.is_empty()) {
            connection["label"] = json!(clamp(&r.name, hiero_archimate::model::LABEL_MAX));
        }
        if relation != "association" {
            connection["relationType"] = json!(relation);
        }
        match relation {
            "access" => {
                let access = match relationship.and_then(|r| r.access_type.as_deref()) {
                    Some("Read") => Some("read"),
                    Some("ReadWrite") => Some("read-write"),
                    Some("Access") => Some("none"),
                    _ => None,
                };
                if let Some(access) = access {
                    connection["accessType"] = json!(access);
                }
            }
            "influence" => {
                if let Some(strength) = relationship
                    .and_then(|r| r.modifier.as_deref())
                    .map(|m| clamp(m, hiero_archimate::model::INFLUENCE_MAX))
                    .filter(|m| !m.is_empty())
                {
                    connection["influenceStrength"] = json!(strength);
                }
            }
            "association" if relationship.is_some_and(|r| r.directed) => {
                connection["directed"] = json!(true);
            }
            _ => {}
        }
        let bends: Vec<Value> = children(c, "bendpoint")
            .filter_map(|b| {
                let at = |name: &str| {
                    b.attribute(name)
                        .unwrap_or("0")
                        .trim()
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                };
                Some(json!({ "x": map_x(at("x")?), "y": map_y(at("y")?) }))
            })
            .collect();
        if !bends.is_empty() {
            connection["routing"] = json!("elbow");
            connection["vertices"] = json!(bends);
        }
        connections.push(connection);
    }

    let mut diagram = json!({
        "id": id,
        "name": clamp(name, hiero_core::model::NAME_MAX),
        "type": "archimate",
        "lineWeight": "medium",
        "showDomainLetters": true,
        "createdAt": now,
        "updatedAt": now,
        "elements": elements,
        "connections": connections,
    });
    if !documentation.is_empty() {
        diagram["description"] = json!(clamp(documentation, hiero_core::model::DESCRIPTION_MAX));
    }
    (diagram, subs)
}

/// The overview's group a view goes in: its folder, else the domain at least 60% of its
/// elements (other than groupings, junctions, and the common ones) are in; its order among the
/// groups, and the colour of its blocks.
fn group_of(view: &View, folders: &BTreeMap<String, String>) -> (String, u8, &'static str) {
    if let Some(folder) = folders.get(&view.id) {
        return (folder.clone(), 0, "blue");
    }
    let overview = || ("Cross-Layer & Overview".to_owned(), 1, "blue");
    let named = |domain: Domain| {
        let (title, order, color) = domain_group(domain);
        (title.to_owned(), order, color)
    };
    let mut counts: Vec<(Domain, usize)> = Vec::new();
    let (mut total, mut common) = (0, 0);
    for element in view.diagram["elements"].as_array().into_iter().flatten() {
        let Some(kind) = element["kind"]
            .as_str()
            .and_then(|k| serde_json::from_value::<ArchimateKind>(json!(k)).ok())
            .filter(|k| !matches!(k, ArchimateKind::Grouping | ArchimateKind::Junction))
        else {
            continue;
        };
        match kind.domain() {
            Domain::Common => common += 1,
            domain => {
                match counts.iter_mut().find(|(d, _)| *d == domain) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((domain, 1)),
                }
                total += 1;
            }
        }
    }
    if total == 0 {
        return if common > 0 {
            named(Domain::Common)
        } else {
            overview()
        };
    }
    // At most one domain can have 60% of them.
    counts
        .into_iter()
        .find(|(_, count)| count * 10 >= total * 6)
        .map_or_else(overview, |(domain, _)| named(domain))
}

/// A domain's group in the overview: its title, its order, and its blocks' colour.
const fn domain_group(domain: Domain) -> (&'static str, u8, &'static str) {
    match domain {
        Domain::Motivation => ("Motivation", 2, "red"),
        Domain::Strategy => ("Strategy", 3, "yellow"),
        Domain::Business => ("Business", 4, "yellow"),
        Domain::Application => ("Application", 5, "blue"),
        Domain::Technology => ("Technology", 6, "green"),
        Domain::Implementation => ("Implementation & Migration", 7, "red"),
        Domain::Common => ("General & Common", 8, "grey"),
    }
}

/// The Conceptual - High Level diagram over `views`: their groups in two columns, each
/// group's blocks three to a row, each opening its view.
fn overview(
    model_id: &str,
    model_name: &str,
    views: &[View],
    folders: &BTreeMap<String, String>,
    now: &str,
) -> Value {
    const COLUMNS: usize = 3;
    const BLOCK_W: f64 = 240.0;
    const BLOCK_H: f64 = 100.0;
    const GAP: f64 = 20.0;
    const PAD: f64 = 20.0;
    const HEADER: f64 = 60.0;
    const GROUP_GAP: f64 = 40.0;
    const GROUP_W: f64 = PAD * 2.0 + COLUMNS as f64 * BLOCK_W + (COLUMNS - 1) as f64 * GAP;
    // Groups by title, in the order they're first met.
    let mut groups: Vec<(String, u8, &'static str, Vec<&View>)> = Vec::new();
    for view in views {
        let (title, order, color) = group_of(view, folders);
        match groups.iter_mut().find(|g| g.0 == title) {
            Some(group) => group.3.push(view),
            None => groups.push((title, order, color, vec![view])),
        }
    }
    groups.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    let single = groups.len() == 1;
    let mut elements = Vec::new();
    let mut column_y = [20.0, 20.0];
    for (g, (title, _, color, items)) in groups.iter().enumerate() {
        let rows = items.len().div_ceil(COLUMNS).max(1) as f64;
        let height = HEADER + rows * BLOCK_H + (rows - 1.0) * GAP + PAD;
        let column = usize::from(!(single || column_y[0] <= column_y[1]));
        let (x, y) = (
            20.0 + column as f64 * (GROUP_W + GROUP_GAP),
            column_y[column],
        );
        let group_id = format!("hl-group-{}", g + 1);
        elements.push(json!({
            "id": group_id,
            "kind": "group",
            "label": clamp(title, hiero_core::engine::LABEL_MAX),
            "x": x,
            "y": y,
            "width": GROUP_W,
            "height": height,
        }));
        for (i, view) in items.iter().enumerate() {
            let (col, row) = ((i % COLUMNS) as f64, (i / COLUMNS) as f64);
            let count = view.diagram["elements"].as_array().map_or(0, Vec::len);
            let arrows = view.diagram["connections"].as_array().map_or(0, Vec::len);
            let plural = |n: usize, one: &str, many: &str| {
                format!("{n} {}", if n == 1 { one } else { many })
            };
            let mut block = json!({
                "id": format!("hl-view-{}-{}", slug(&view.id), i + 1),
                "kind": "block",
                "label": view.diagram["name"],
                "description": format!(
                    "{} · {}",
                    plural(count, "element", "elements"),
                    plural(arrows, "relationship", "relationships")
                ),
                "x": x + PAD + col * (BLOCK_W + GAP),
                "y": y + HEADER + row * (BLOCK_H + GAP),
                "width": BLOCK_W,
                "height": BLOCK_H,
                "parentId": group_id,
                "subDiagramId": view.diagram["id"],
                "fontSize": 12,
            });
            if *color != "blue" {
                block["color"] = json!(color);
            }
            elements.push(block);
        }
        column_y[column] += height + GROUP_GAP;
    }
    json!({
        "id": format!("archimate-xml-root-{}", slug(model_id)),
        "name": clamp(model_name, hiero_core::model::NAME_MAX),
        "type": "high-level-conceptual",
        "description": clamp(
            &format!(
                "Overview of {} ArchiMate diagrams imported from {model_name}. Click any block to open its diagram.",
                views.len()
            ),
            hiero_core::model::DESCRIPTION_MAX,
        ),
        "lineWeight": "medium",
        "createdAt": now,
        "updatedAt": now,
        "elements": elements,
        "connections": [],
    })
}

/// Whether an element of kind `parent` can hold one of kind `child`, as ArchiMate 4's rules
/// say: nothing holds a grouping, a junction holds nothing, and only a grouping, a location,
/// or a plateau holds a junction.
fn can_contain(parent: &str, child: &str) -> bool {
    if parent == "junction" || child == "grouping" {
        return false;
    }
    child != "junction" || matches!(parent, "grouping" | "location" | "plateau")
}

/// `e`'s `xsi:type`, without a namespace prefix.
fn xsi_type(e: Node) -> String {
    e.attribute((XSI, "type"))
        .map(|t| t.rsplit(':').next().unwrap_or(t).to_owned())
        .unwrap_or_default()
}

fn child<'a, 'i>(parent: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    children(parent, name).next()
}

fn children<'a, 'i>(parent: Node<'a, 'i>, name: &str) -> impl Iterator<Item = Node<'a, 'i>> {
    parent
        .children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

/// The text in `parent`'s first `name` child, trimmed.
fn child_text(parent: Node, name: &str) -> String {
    child(parent, name)
        .map(|c| {
            c.descendants()
                .filter(Node::is_text)
                .filter_map(|t| t.text())
                .collect::<String>()
                .trim()
                .to_owned()
        })
        .unwrap_or_default()
}

/// `text` trimmed, with Windows line ends made plain, and cut to `max` characters with an
/// ellipsis when it's longer.
fn clamp(text: &str, max: usize) -> String {
    let cleaned = text.replace("\r\n", "\n");
    let cleaned = cleaned.trim();
    if cleaned.chars().count() <= max {
        return cleaned.to_owned();
    }
    let cut: String = cleaned.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

/// `raw` lower case, with runs of anything but letters, digits, and dashes made one dash, and
/// none at either end, at most 48 characters: "item" when nothing's left.
fn slug(raw: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in raw.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
            if dash {
                out.push('-');
                dash = false;
            }
            out.push(c);
        } else {
            dash = true;
        }
    }
    let out = out.trim_matches('-');
    let out: String = out.chars().take(48).collect();
    if out.is_empty() { "item".into() } else { out }
}

#[cfg(test)]
mod tests;
