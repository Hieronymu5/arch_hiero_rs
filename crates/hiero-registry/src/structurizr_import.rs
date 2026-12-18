//! A Structurizr workspace as diagrams: a diagram for each of its views, in a tree that follows
//! the C4 model's levels, following the prototype's `workspace-to-diagrams.ts` and
//! `view-to-diagram.ts`. The system landscape is at the top, each system's context view under
//! it, its container view under that, and each container's component view under that, with
//! each element linking to the diagram that details it. Dynamic views go under the view of
//! what they're about, and filtered views become scenes on the view they filter, or diagrams
//! under it. Deployment views go under the container view of the system they deploy. Image
//! views aren't imported, and what else couldn't be brought over is said in the report.
//!
//! Each view is made as a diagram file's JSON, as the prototype makes it, and read as an
//! imported file is, so the type's own rules check every diagram an import makes.

use std::collections::{HashMap, HashSet};

use hiero_c4::model::{
    C4Kind, COMPONENT_SIZE, ExtraShape, MAX_INSTANCE_COUNT, PERSON_SIZE, SYSTEM_SIZE, natural_size,
};
use hiero_core::auto_layout::{
    LayoutDirection, LayoutEdge, LayoutNode, LayoutOptions, NODE_SEPARATION, ORIGIN,
    RANK_SEPARATION, layered_layout,
};
use hiero_core::c4::BOUNDARY_FOOTER;
use hiero_core::count::InstanceCount;
use hiero_core::file::{DIAGRAM_FILE_FORMAT, DIAGRAM_FILE_VERSION, DiagramFileError, SubDiagram};
use hiero_core::geometry::{GRID, Rect, Size};
use hiero_core::layout::CONTAINER_PADDING;
use hiero_core::model::DiagramId;
use hiero_core::stored::StoredDiagram;
use hiero_core::structurizr::index::{ModelEntry, ModelIndex, ModelType, index_model};
use hiero_core::structurizr::report::ImportReport;
use hiero_core::structurizr::style::{
    arrow_routing, c4_shape_by_shape, container_type_by_shape, element_style, hex_color,
    label_position, nearest_c4_color, relationship_style,
};
use hiero_core::structurizr::workspace::{
    AnimationStep, ColorScheme, DSL_IDENTIFIER_PROPERTY, ENVIRONMENT_PROPERTY, ElementStyle,
    FilterMode, GROUP_SEPARATOR_PROPERTY, InteractionStyle, LineStyle, ModelView, Perspective,
    Properties, RelationshipView, View, Workspace, built_in_tags,
};
use serde_json::{Map, Value, json};

use crate::{DiagramFile, diagram_from_file, ops};

/// How much smaller the canvas's elements are than Structurizr's, which are 450 by 300.
pub const JSON_SCALE: f64 = 0.55;

/// A C4 boundary's header, the height above what it holds.
const BOUNDARY_HEADER: f64 = 20.0;

/// A boundary that holds nothing, such as a container with no components yet in its component
/// view: as wide as a system's box, with room for its name, type, and description below.
const EMPTY_BOUNDARY: Size = Size::new(
    SYSTEM_SIZE.width + CONTAINER_PADDING * 2.0,
    BOUNDARY_HEADER + CONTAINER_PADDING * 2.0 + BOUNDARY_FOOTER,
);

/// The most characters each kind of text can have, as the file rules say.
mod limits {
    pub const NAME: usize = 100;
    pub const DIAGRAM_DESCRIPTION: usize = 1000;
    pub const C4_DESCRIPTION: usize = 500;
    pub const SEQUENCE_DESCRIPTION: usize = 500;
    pub const TECHNOLOGY: usize = 60;
    pub const TYPE_NAME: usize = 40;
    pub const RELATIONSHIP_DESCRIPTION: usize = 150;
    pub const LABEL: usize = 100;
    pub const URL: usize = 2000;
    pub const PROPERTY_NAME: usize = 200;
    pub const PROPERTY_VALUE: usize = 2000;
    pub const PERSPECTIVE_NAME: usize = 100;
    pub const PERSPECTIVE_DESCRIPTION: usize = 1000;
    pub const PERSPECTIVE_VALUE: usize = 200;
    pub const ICON: usize = 60_000;
    pub const VIEW_KEY: usize = 100;
    pub const STEP_ORDER: usize = 20;
    pub const MESSAGE_LABEL: usize = 100;
    pub const TAG_NAME: usize = 40;
    /// The most a Structurizr view's rank or node separation can be, in its pixels.
    pub const MAX_SEPARATION: f64 = 2000.0;
}

/// The kinds of view, as diagrams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    Landscape,
    Context,
    Container,
    Component,
    Custom,
    Deployment,
    Dynamic,
    Filtered,
}

impl ViewKind {
    /// Such as "System context".
    pub const fn label(self) -> &'static str {
        match self {
            Self::Landscape => "System landscape",
            Self::Context => "System context",
            Self::Container => "Container",
            Self::Component => "Component",
            Self::Custom => "Custom",
            Self::Deployment => "Deployment",
            Self::Dynamic => "Dynamic",
            Self::Filtered => "Filtered",
        }
    }

    /// The C4 sub type a static view of this kind is drawn as.
    const fn subtype(self) -> Option<&'static str> {
        match self {
            Self::Landscape => Some("landscape"),
            Self::Container => Some("container"),
            Self::Component => Some("component"),
            Self::Deployment => Some("deployment"),
            Self::Dynamic => Some("dynamic"),
            Self::Context | Self::Custom | Self::Filtered => None,
        }
    }
}

/// A view that can be imported, for choosing which are.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportableView {
    pub key: String,
    /// Its title, else the name Structurizr gives it, else its key.
    pub name: String,
    pub kind: ViewKind,
}

/// Makes the id of the diagram a view, by its key, becomes, of a type ("c4" or "sequence").
pub type NewId<'a> = Box<dyn FnMut(&str, &str) -> String + 'a>;

/// How to import a workspace.
pub struct ImportOptions<'a> {
    /// When the diagrams were made, as RFC 3339.
    pub now: String,
    /// Makes the id of the diagram a view, by its key, becomes, of a type ("c4" or
    /// "sequence"). Unset, each gets a new id.
    pub new_id: Option<NewId<'a>>,
    /// The keys of the views to import, all of them when unset. A system landscape of the
    /// whole model is made for the top when no landscape view is among them.
    pub views: Option<Vec<String>>,
    /// Filtered views as diagrams of their own, rather than scenes on what they filter.
    pub filtered_as_diagrams: bool,
    /// Dynamic views as C4 diagrams with numbered steps, rather than sequence diagrams.
    pub dynamic_as_c4: bool,
    /// Elements placed where the workspace put them, when it put them anywhere, rather than
    /// laid out automatically.
    pub layout_from_json: bool,
    /// What reading the workspace's JSON left out, to say in the report.
    pub ignored: Vec<String>,
}

impl ImportOptions<'_> {
    /// Every view, filtered views as scenes, dynamic views as sequence diagrams, placed as
    /// the workspace placed them, and new ids.
    pub fn new(now: String) -> Self {
        Self {
            now,
            new_id: None,
            views: None,
            filtered_as_diagrams: false,
            dynamic_as_c4: false,
            layout_from_json: true,
            ignored: Vec::new(),
        }
    }
}

/// What importing a workspace made.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceImport {
    /// The diagrams: the top one, and the others, each after the one it's under.
    pub files: DiagramFile,
    /// What wasn't imported, or was imported differently, a sentence each.
    pub report: Vec<String>,
}

/// The views of `workspace` that can be imported, in the workspace's order, with their keys
/// after the names of those that share one. Image views can't be imported.
pub fn importable_views(workspace: &Workspace) -> Vec<ImportableView> {
    let mut all: Vec<(ImportableView, f64)> = Vec::new();
    let mut add = |view: &View, kind: ViewKind| {
        all.push((
            ImportableView {
                key: view.key.clone(),
                name: view_name(view),
                kind,
            },
            view.order.unwrap_or(f64::MAX),
        ));
    };
    if let Some(views) = &workspace.views {
        for v in views.system_landscape_views.iter().flatten() {
            add(&v.view.view, ViewKind::Landscape);
        }
        for v in views.system_context_views.iter().flatten() {
            add(&v.view.view, ViewKind::Context);
        }
        for v in views.container_views.iter().flatten() {
            add(&v.view.view, ViewKind::Container);
        }
        for v in views.component_views.iter().flatten() {
            add(&v.view.view, ViewKind::Component);
        }
        for v in views.custom_views.iter().flatten() {
            add(&v.view, ViewKind::Custom);
        }
        for v in views.dynamic_views.iter().flatten() {
            add(&v.view.view, ViewKind::Dynamic);
        }
        for v in views.deployment_views.iter().flatten() {
            add(&v.view.view, ViewKind::Deployment);
        }
        for v in views.filtered_views.iter().flatten() {
            add(&v.view, ViewKind::Filtered);
        }
    }
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    // Views that share a name, as Structurizr names them, are told apart by their keys.
    let mut count: HashMap<String, usize> = HashMap::new();
    for (view, _) in &all {
        *count.entry(view.name.clone()).or_default() += 1;
    }
    all.into_iter()
        .map(|(mut view, _)| {
            if count[&view.name] > 1 {
                view.name = format!("{} ({})", view.name, view.key);
            }
            view
        })
        .collect()
}

/// A view's title, else the name Structurizr gives it, else its key.
fn view_name(view: &View) -> String {
    [&view.title, &view.name]
        .into_iter()
        .flatten()
        .map(|t| t.trim())
        .find(|t| !t.is_empty())
        .map_or_else(|| view.key.clone(), str::to_owned)
}

// The conversion of each view.

/// A diagram being made, as a diagram file's JSON, and which model element each of its
/// elements stands for, by the element's id, in the order they were added.
#[derive(Debug, Clone)]
struct Converted {
    diagram: Map<String, Value>,
    model_ids: Vec<(String, String)>,
}

impl Converted {
    fn model_id_of(&self, element_id: &str) -> Option<&str> {
        self.model_ids
            .iter()
            .find(|(e, _)| e == element_id)
            .map(|(_, m)| m.as_str())
    }

    fn elements(&self) -> &[Value] {
        self.diagram
            .get("elements")
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    fn name(&self) -> &str {
        self.diagram
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }
}

/// A view, whichever kind it is, with what each kind adds to a view of the model's elements.
#[derive(Debug, Clone, Default)]
struct ViewIn {
    model: ModelView,
    /// A component view's container.
    container_id: Option<String>,
    /// A deployment view's environment.
    environment: Option<String>,
    /// Whether a container or component view shows the boundaries of other systems or
    /// containers.
    shows_other_boundaries: bool,
}

impl ViewIn {
    fn key(&self) -> &str {
        &self.model.view.key
    }
}

/// What every view's conversion needs.
struct Context<'w, 'f> {
    workspace: &'w Workspace,
    index: ModelIndex,
    report: ImportReport,
    layout_from_json: bool,
    now: String,
    new_id: NewId<'f>,
}

impl Context<'_, '_> {
    fn configuration(&self) -> Option<&hiero_core::structurizr::workspace::ViewConfiguration> {
        self.workspace
            .views
            .as_ref()
            .and_then(|v| v.configuration.as_ref())
    }

    fn style_of(&self, tags: &[String]) -> ElementStyle {
        element_style(self.configuration(), tags, ColorScheme::Light)
    }

    /// `text`, trimmed, shortened to `max` characters with an ellipsis when it's longer.
    fn fit(&mut self, text: &str, max: usize) -> String {
        let trimmed = text.trim();
        if trimmed.chars().count() <= max {
            return trimmed.to_owned();
        }
        self.report
            .add("Text longer than ArchHiero keeps was shortened", None);
        let mut cut: String = trimmed.chars().take(max - 1).collect();
        cut.push('…');
        cut
    }

    /// Sets `key` to `text`, fitted to `max`, when there's text.
    fn optional(
        &mut self,
        map: &mut Map<String, Value>,
        key: &str,
        text: Option<&str>,
        max: usize,
    ) {
        if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
            let fitted = self.fit(text, max);
            map.insert(key.into(), Value::String(fitted));
        }
    }

    /// `url` when it's a web address, which is all an element may link to.
    fn web_url(&mut self, url: Option<&str>) -> Option<String> {
        let trimmed = url?.trim();
        if trimmed.is_empty() {
            return None;
        }
        let lower = trimmed.to_ascii_lowercase();
        let rest = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"));
        if rest.is_none_or(|r| r.is_empty() || r.chars().any(char::is_whitespace))
            || trimmed.chars().count() > limits::URL
        {
            self.report.add(
                "Links that aren’t web addresses were left out",
                Some(trimmed),
            );
            return None;
        }
        Some(trimmed.to_owned())
    }

    /// A style's icon, kept when it's an image as a data URI small enough to keep. Icons on
    /// the web aren't fetched.
    fn icon_of(&mut self, map: &mut Map<String, Value>, icon: Option<&str>) {
        let Some(icon) = icon.filter(|i| !i.is_empty()) else {
            return;
        };
        let lower = icon.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            self.report
                .add("Icons on the web weren’t fetched", Some(icon));
            return;
        }
        let head: String = icon.chars().take(40).collect();
        if !is_drawable_icon(icon) {
            self.report
                .add("Icons ArchHiero can’t draw were left out", Some(&head));
            return;
        }
        if icon.len() > limits::ICON {
            self.report
                .add("Icons too large to keep were left out", Some(&head));
            return;
        }
        map.insert("icon".into(), Value::String(icon.to_owned()));
    }

    /// What a model element or relationship carries besides what's drawn: its id in the
    /// model, its tags other than the built-in ones, its link, properties, and perspectives.
    fn details(
        &mut self,
        map: &mut Map<String, Value>,
        tags: &[String],
        model_id: Option<&str>,
        url: Option<&str>,
        properties: &Properties,
        perspectives: &[Perspective],
    ) {
        if let Some(id) = model_id {
            map.insert("modelId".into(), json!(id));
        }
        let mut labels: Vec<String> = Vec::new();
        for tag in tags {
            let tag = tag.trim();
            if is_built_in(tag) || tag.contains(',') || labels.iter().any(|l| l == tag) {
                continue;
            }
            if tag.chars().count() > limits::LABEL {
                self.report
                    .add("Tags too long to keep were left out", Some(tag));
                continue;
            }
            labels.push(tag.to_owned());
        }
        if !labels.is_empty() {
            map.insert("labels".into(), json!(labels));
        }
        if let Some(url) = self.web_url(url) {
            map.insert("url".into(), json!(url));
        }
        let mut own = Map::new();
        for (name, value) in properties {
            if name == DSL_IDENTIFIER_PROPERTY || name.trim().is_empty() || value.trim().is_empty()
            {
                continue;
            }
            let name = self.fit(name.trim(), limits::PROPERTY_NAME);
            let value = self.fit(value, limits::PROPERTY_VALUE);
            own.insert(name, Value::String(value));
        }
        if !own.is_empty() {
            map.insert("properties".into(), Value::Object(own));
        }
        let mut names: HashSet<String> = HashSet::new();
        let mut kept: Vec<Value> = Vec::new();
        for p in perspectives {
            let name = p.name.trim();
            if name.is_empty() || !names.insert(name.to_owned()) {
                continue;
            }
            let mut perspective = Map::new();
            perspective.insert(
                "name".into(),
                json!(self.fit(name, limits::PERSPECTIVE_NAME)),
            );
            self.optional(
                &mut perspective,
                "description",
                p.description.as_deref(),
                limits::PERSPECTIVE_DESCRIPTION,
            );
            self.optional(
                &mut perspective,
                "value",
                p.value.as_deref(),
                limits::PERSPECTIVE_VALUE,
            );
            if let Some(url) = self.web_url(p.url.as_deref()) {
                perspective.insert("url".into(), json!(url));
            }
            kept.push(Value::Object(perspective));
        }
        if !kept.is_empty() {
            map.insert("perspectives".into(), Value::Array(kept));
        }
    }
}

/// The tags Structurizr gives everything of a kind, which styles use but aren't worth keeping.
/// "Synchronous" and "Asynchronous" are written by people, in the DSL, so are kept.
fn is_built_in(tag: &str) -> bool {
    [
        built_in_tags::ELEMENT,
        built_in_tags::RELATIONSHIP,
        built_in_tags::PERSON,
        built_in_tags::SOFTWARE_SYSTEM,
        built_in_tags::CONTAINER,
        built_in_tags::COMPONENT,
        built_in_tags::DEPLOYMENT_NODE,
        built_in_tags::INFRASTRUCTURE_NODE,
        built_in_tags::SOFTWARE_SYSTEM_INSTANCE,
        built_in_tags::CONTAINER_INSTANCE,
    ]
    .contains(&tag)
}

/// Whether `icon` is an image as a data URI a C4 element can draw.
fn is_drawable_icon(icon: &str) -> bool {
    let Some(rest) = icon.strip_prefix("data:image/") else {
        return false;
    };
    let Some((format, data)) = rest.split_once(";base64,") else {
        return false;
    };
    let body = data.trim_end_matches('=');
    ["png", "jpeg", "gif", "webp", "svg+xml"].contains(&format)
        && !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/')
}

fn boundary_id(model_id: &str) -> String {
    format!("b-{model_id}")
}

/// A boundary's look from a style: its line and text in the style's text color, or stroke.
fn boundary_look(map: &mut Map<String, Value>, style: &ElementStyle) {
    let line = hex_color(style.stroke.as_deref()).or_else(|| hex_color(style.color.as_deref()));
    if let Some(line) = line {
        map.insert("strokeColor".into(), json!(line));
    }
    if let Some(text) = hex_color(style.color.as_deref()) {
        map.insert("fontColor".into(), json!(text));
    }
    border_and_opacity(map, style);
}

fn border_and_opacity(map: &mut Map<String, Value>, style: &ElementStyle) {
    match style.border {
        Some(LineStyle::Dashed) => {
            map.insert("borderStyle".into(), json!("dashed"));
        }
        Some(LineStyle::Dotted) => {
            map.insert("borderStyle".into(), json!("dotted"));
        }
        _ => {}
    }
    if let Some(opacity) = style.opacity {
        let opacity = js_round(opacity.clamp(0.0, 100.0));
        if opacity < 100.0 {
            map.insert("opacity".into(), json!(opacity as i64));
        }
    }
}

/// JavaScript's `Math.round`: halves go up.
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

fn snap(v: f64) -> f64 {
    js_round(v / GRID) * GRID
}

/// The C4 kind each kind of model element is drawn as; anything else is drawn as a system.
fn c4_kind(model_type: ModelType) -> &'static str {
    match model_type {
        ModelType::Person => "person",
        ModelType::Container => "container",
        ModelType::Component => "component",
        ModelType::CustomElement => "element",
        ModelType::InfrastructureNode => "infrastructure-node",
        _ => "system",
    }
}

/// The shape an element of `kind`, and for a container `container_type`, is drawn in without
/// a shape of its own.
fn native_shape(kind: &str, container_type: Option<&str>) -> &'static str {
    match kind {
        "person" => "person",
        "component" => "component",
        "container" => match container_type {
            Some("web-application") => "browser",
            Some("static-content") => "folder",
            Some("backend") => "terminal",
            Some("service") => "hexagon",
            Some("queue" | "topic") => "pipe",
            Some("store") => "bucket",
            Some("database") => "cylinder",
            _ => "box",
        },
        _ => "box",
    }
}

fn text<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(Value::as_str)
}

fn object(value: &Value) -> &Map<String, Value> {
    static EMPTY: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    value.as_object().unwrap_or(&EMPTY)
}

/// The size an element starts at: its own shape's, else its kind's or container type's, as
/// [`natural_size`] gives it.
fn size_of(element: &Map<String, Value>) -> Size {
    let parse = |key: &str| element.get(key).cloned();
    let kind = parse("kind")
        .and_then(|k| serde_json::from_value::<C4Kind>(k).ok())
        .unwrap_or(C4Kind::System);
    let kind_size = match kind {
        C4Kind::Person => PERSON_SIZE,
        C4Kind::Component => COMPONENT_SIZE,
        _ => SYSTEM_SIZE,
    };
    natural_size(
        kind,
        parse("containerType").and_then(|t| serde_json::from_value(t).ok()),
        parse("c4Shape").and_then(|s| serde_json::from_value(s).ok()),
        kind_size,
    )
}

/// Whether an element's own shape has a size of its own, which it's then given.
fn has_shape_size(element: &Map<String, Value>) -> bool {
    element
        .get("c4Shape")
        .cloned()
        .and_then(|s| serde_json::from_value::<ExtraShape>(s).ok())
        .and_then(ExtraShape::size)
        .is_some()
}

/// A boundary round a model element: a system's, a container's, or a deployment node's, with
/// the node's technology, how many there are, and its style's border and text colors.
fn boundary_of(entry: &ModelEntry, context: &mut Context<'_, '_>) -> Map<String, Value> {
    let node = entry.model_type == ModelType::DeploymentNode;
    let mut map = Map::new();
    let mut properties = entry.properties.clone();
    // A top-level node keeps its environment, for the deployment view to be exported again.
    if node
        && entry.parent_id.is_none()
        && let Some(environment) = entry.environment.as_deref().filter(|e| !e.is_empty())
    {
        properties.insert(ENVIRONMENT_PROPERTY.into(), environment.into());
    }
    context.details(
        &mut map,
        &entry.tags,
        entry.model_id.as_deref(),
        entry.url.as_deref(),
        &properties,
        &entry.perspectives,
    );
    map.insert("id".into(), json!(boundary_id(&entry.id)));
    map.insert("kind".into(), json!("boundary"));
    map.insert(
        "label".into(),
        json!(context.fit(&entry.name, limits::NAME)),
    );
    if entry.model_type == ModelType::Container {
        map.insert("boundaryType".into(), json!("container"));
    }
    if node {
        map.insert("boundaryType".into(), json!("deployment-node"));
    }
    context.optional(
        &mut map,
        "description",
        entry.description.as_deref(),
        limits::C4_DESCRIPTION,
    );
    if node {
        context.optional(
            &mut map,
            "technology",
            entry.technology.as_deref(),
            limits::TECHNOLOGY,
        );
        if let Some(instances) = entry
            .instances
            .as_deref()
            .map(str::trim)
            .filter(|i| !i.is_empty())
        {
            match InstanceCount::parse(&instances.replacen("..", "-", 1), MAX_INSTANCE_COUNT) {
                Ok(count) if !count.is_one() => {
                    map.insert("instanceCount".into(), json!(count));
                }
                Ok(_) => {}
                Err(_) if instances == "1" => {}
                Err(_) => context.report.add(
                    "Instance counts ArchHiero can’t show were left out",
                    Some(instances),
                ),
            }
        }
        let style = context.style_of(&entry.tags);
        boundary_look(&mut map, &style);
        context.icon_of(&mut map, style.icon.as_deref());
    }
    map.insert("x".into(), json!(0));
    map.insert("y".into(), json!(0));
    map
}

/// A model element as a C4 element, not yet placed, in its style's shape and colors. An
/// instance in a deployment is drawn as what it's an instance of: its name, description,
/// technology, and look, with its own tags as well, and its own perspectives, then those of
/// what it's an instance of that it hasn't, as Structurizr's deployment views show them.
fn c4_element(entry: &ModelEntry, context: &mut Context<'_, '_>) -> Map<String, Value> {
    let instance_of = entry
        .instance_of
        .as_deref()
        .and_then(|id| context.index.element(id))
        .cloned();
    let base = instance_of.as_ref().unwrap_or(entry);
    let tags: Vec<String> = match &instance_of {
        Some(of) => of.tags.iter().chain(&entry.tags).cloned().collect(),
        None => entry.tags.clone(),
    };
    // Its own first, so they win over the same names from what it's an instance of.
    let perspectives: Vec<_> = match &instance_of {
        Some(of) => entry
            .perspectives
            .iter()
            .chain(&of.perspectives)
            .cloned()
            .collect(),
        None => entry.perspectives.clone(),
    };
    let style = context.style_of(&tags);
    let kind = c4_kind(base.model_type);
    let container_type = style
        .shape
        .filter(|_| kind == "container")
        .and_then(container_type_by_shape);
    // A shape of its own, where its kind, or its container type, draws it in another.
    let c4_shape = style
        .shape
        .map(c4_shape_by_shape)
        .filter(|shape| *shape != native_shape(kind, container_type));
    let color = nearest_c4_color(style.background.as_deref());
    let mut map = Map::new();
    context.details(
        &mut map,
        &tags,
        entry.model_id.as_deref(),
        entry.url.as_deref(),
        &entry.properties,
        &perspectives,
    );
    map.insert("id".into(), json!(format!("e-{}", entry.id)));
    map.insert("kind".into(), json!(kind));
    map.insert("label".into(), json!(context.fit(&base.name, limits::NAME)));
    context.optional(
        &mut map,
        "description",
        base.description.as_deref(),
        limits::C4_DESCRIPTION,
    );
    if let Some(color) = color {
        map.insert("color".into(), json!(color));
    }
    if let Some(container_type) = container_type {
        map.insert("containerType".into(), json!(container_type));
    }
    if let Some(shape) = c4_shape {
        map.insert("c4Shape".into(), json!(shape));
    }
    for (key, value) in [
        ("fillColor", &style.background),
        ("strokeColor", &style.stroke),
        ("fontColor", &style.color),
    ] {
        if let Some(color) = hex_color(value.as_deref()) {
            map.insert(key.into(), json!(color));
        }
    }
    border_and_opacity(&mut map, &style);
    context.icon_of(&mut map, style.icon.as_deref());
    let terminology = context
        .configuration()
        .and_then(|c| c.terminology.clone())
        .unwrap_or_default();
    let type_name = match base.model_type {
        ModelType::CustomElement => base.metadata.clone(),
        ModelType::Person => terminology.person,
        ModelType::SoftwareSystem => terminology.software_system,
        _ => None,
    };
    if matches!(kind, "person" | "system" | "element") {
        context.optional(
            &mut map,
            "typeName",
            type_name.as_deref(),
            limits::TYPE_NAME,
        );
    }
    if matches!(kind, "container" | "component" | "infrastructure-node") {
        context.optional(
            &mut map,
            "technology",
            base.technology.as_deref(),
            limits::TECHNOLOGY,
        );
    }
    map.insert("x".into(), json!(0));
    map.insert("y".into(), json!(0));
    map
}

/// A model element as a sequence diagram's participant, not yet placed.
fn participant(entry: &ModelEntry, context: &mut Context<'_, '_>) -> Map<String, Value> {
    let style = context.style_of(&entry.tags);
    let color = nearest_c4_color(style.background.as_deref());
    let storage = match style.shape {
        Some(hiero_core::structurizr::workspace::Shape::Cylinder) => Some("database"),
        Some(hiero_core::structurizr::workspace::Shape::Bucket) => Some("storage"),
        _ => None,
    };
    let kind = if entry.model_type == ModelType::Person {
        "actor"
    } else if entry.model_type == ModelType::Component || storage.is_some() {
        "component"
    } else {
        "application"
    };
    let mut map = Map::new();
    map.insert("kind".into(), json!(kind));
    map.insert(
        "label".into(),
        json!(context.fit(&entry.name, limits::NAME)),
    );
    if kind != "actor" {
        context.optional(
            &mut map,
            "description",
            entry.description.as_deref(),
            limits::SEQUENCE_DESCRIPTION,
        );
    }
    if let Some(storage) = storage {
        map.insert("componentType".into(), json!(storage));
    }
    // Sequence diagrams have yellow where C4 diagrams have orange.
    if let Some(color) = color {
        map.insert(
            "color".into(),
            json!(if color == "orange" { "yellow" } else { color }),
        );
    }
    map
}

/// The model elements a deployment view shows, besides people and systems.
const fn is_deployed(model_type: ModelType) -> bool {
    matches!(
        model_type,
        ModelType::DeploymentNode
            | ModelType::InfrastructureNode
            | ModelType::SoftwareSystemInstance
            | ModelType::ContainerInstance
    )
}

/// A static or deployment view as a C4 diagram, or, given `steps`, a dynamic view as a
/// dynamic one. A container or component view has a boundary round the system or container in
/// scope, and round other systems' containers or other containers' components when the view
/// shows their boundaries. A deployment view's deployment nodes are boundaries round what's
/// deployed on them. Elements in a group are in a boundary round the group, inside any
/// boundary they're in.
fn static_view_to_diagram(
    view: &ViewIn,
    kind: ViewKind,
    context: &mut Context<'_, '_>,
    steps: Option<&[RelationshipView]>,
) -> Converted {
    let deployment = kind == ViewKind::Deployment;
    let scope_id = if kind == ViewKind::Component {
        view.container_id.clone()
    } else {
        view.model.software_system_id.clone()
    };
    let entries: Vec<ModelEntry> = view
        .model
        .elements
        .iter()
        .flatten()
        .filter_map(|placed| context.index.element(&placed.id))
        .filter(|e| e.model_type.is_static() || (deployment && is_deployed(e.model_type)))
        .cloned()
        .collect();

    let mut boundary_ids: Vec<String> = Vec::new();
    let mut add_boundary = |id: &str| {
        if !boundary_ids.iter().any(|b| b == id) {
            boundary_ids.push(id.to_owned());
        }
    };
    if deployment {
        for e in entries
            .iter()
            .filter(|e| e.model_type == ModelType::DeploymentNode)
        {
            add_boundary(&e.id);
        }
    } else if matches!(kind, ViewKind::Container | ViewKind::Component)
        && let Some(scope) = &scope_id
    {
        add_boundary(scope);
        let child_type = if kind == ViewKind::Container {
            ModelType::Container
        } else {
            ModelType::Component
        };
        for entry in &entries {
            if entry.model_type == child_type
                && let Some(parent) = &entry.parent_id
                && (parent == scope || view.shows_other_boundaries)
            {
                add_boundary(parent);
            }
        }
    }

    let mut elements: Vec<Map<String, Value>> = Vec::new();
    let mut model_ids: Vec<(String, String)> = Vec::new();
    let parent_of = |entry: &ModelEntry| {
        entry
            .parent_id
            .as_ref()
            .filter(|p| boundary_ids.contains(p))
            .map(|p| boundary_id(p))
    };
    for id in &boundary_ids {
        let Some(entry) = context.index.element(id).cloned() else {
            continue;
        };
        let mut boundary = boundary_of(&entry, context);
        if deployment && let Some(parent) = parent_of(&entry) {
            boundary.insert("parentId".into(), json!(parent));
        }
        elements.push(boundary);
        model_ids.push((boundary_id(id), id.clone()));
    }
    for entry in &entries {
        // An element shown as a boundary isn't shown again.
        if boundary_ids.contains(&entry.id) {
            continue;
        }
        let mut element = c4_element(entry, context);
        if let Some(parent) = parent_of(entry) {
            element.insert("parentId".into(), json!(parent));
        }
        let id = text(&element, "id").unwrap_or_default().to_owned();
        elements.push(element);
        model_ids.push((id, entry.id.clone()));
    }
    let grouped = if deployment {
        elements
    } else {
        with_groups(elements, &model_ids, context)
    };
    if entries.iter().any(|e| e.has_health_checks) {
        context
            .report
            .add("Health checks aren’t imported", Some(view.key()));
    }

    // A dynamic view's steps, else the view's relationships.
    let mut connections = match steps {
        Some(steps) => dynamic_connections(steps, &grouped, &model_ids, context, view.key()),
        None => c4_connections(view, &grouped, &model_ids, context),
    };
    let (placed, offset) = laid_out(view, grouped, &connections, context);
    placed_vertices(&mut connections, offset);
    let (tags, scenes, tagged) = animation_tags(
        view.model.animations.as_deref().unwrap_or_default(),
        &model_ids,
        &placed,
    );
    let with_tags: Vec<Value> = placed
        .into_iter()
        .map(|mut element| {
            if let Some(t) = text(&element, "id").and_then(|id| tagged.get(id)) {
                element.insert("tags".into(), json!(t));
            }
            Value::Object(element)
        })
        .collect();
    let scope_element = scope_id.as_ref().and_then(|scope| {
        model_ids
            .iter()
            .find(|(_, m)| m == scope)
            .map(|(e, _)| e.clone())
    });
    let mut content = Map::new();
    content.insert("elements".into(), Value::Array(with_tags));
    content.insert("connections".into(), Value::Array(connections));
    if !tags.is_empty() {
        content.insert("tags".into(), json!(tags));
        content.insert("scenes".into(), json!(scenes));
    }
    if let Some(settings) = view_settings(view, deployment, scope_element) {
        content.insert("structurizrView".into(), Value::Object(settings));
    }
    let subtype = if steps.is_some() {
        Some("dynamic")
    } else {
        kind.subtype()
    };
    Converted {
        diagram: diagram_of(&view.model, "c4", subtype, content, context),
        model_ids,
    }
}

/// A static or deployment view of `workspace`, of `kind`, as a C4 diagram with the id `id`,
/// arranged by the C4 type's rules, and which model element each of its elements stands for,
/// by the element's id. With `from_json`, each element is where the view places it, as
/// Structurizr's units. A component view is of `container_id`, and a deployment view of
/// `environment`. For the C4 Model type, whose views are drawn from its model.
#[allow(clippy::too_many_arguments)]
pub fn model_view_diagram(
    workspace: &Workspace,
    kind: ViewKind,
    view: ModelView,
    container_id: Option<String>,
    environment: Option<String>,
    from_json: bool,
    now: &str,
    id: &str,
) -> Result<(StoredDiagram, Vec<(String, String)>), String> {
    let owned = id.to_owned();
    let mut context = Context {
        workspace,
        index: index_model(workspace),
        report: ImportReport::default(),
        layout_from_json: from_json,
        now: now.to_owned(),
        new_id: Box::new(move |_: &str, _: &str| owned.clone()),
    };
    let view = ViewIn {
        model: view,
        container_id,
        environment,
        shows_other_boundaries: false,
    };
    let converted = static_view_to_diagram(&view, kind, &mut context, None);
    let name = converted.name().to_owned();
    let file = json!({
        "format": DIAGRAM_FILE_FORMAT,
        "version": DIAGRAM_FILE_VERSION,
        "diagram": Value::Object(converted.diagram),
    });
    let mut stored = diagram_from_file(&file)
        .map_err(|DiagramFileError(e)| format!("“{name}” couldn’t be made into a diagram: {e}"))?;
    if let Ok(arranged) = ops(stored.meta.diagram_type).arranged(&stored.content, &stored.colors) {
        stored.content = arranged;
    }
    Ok((stored, converted.model_ids))
}

/// How `view` is exported again, kept on its diagram: its key, a deployment view's
/// environment, the element it's of, by its id on the diagram, and how it lays itself out.
fn view_settings(
    view: &ViewIn,
    deployment: bool,
    scope_element: Option<String>,
) -> Option<Map<String, Value>> {
    let mut settings = Map::new();
    let key = view.key();
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && key.chars().count() <= limits::VIEW_KEY
    {
        settings.insert("key".into(), json!(key));
    }
    if deployment {
        let environment: String = view
            .environment
            .as_deref()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(limits::NAME)
            .collect();
        if !environment.is_empty() {
            settings.insert("environment".into(), json!(environment));
        }
    }
    if let Some(scope) = scope_element {
        settings.insert("scopeId".into(), json!(scope));
    }
    if let Some(auto) = &view.model.automatic_layout {
        let gap = |value: Option<f64>| {
            value
                .filter(|v| v.is_finite())
                .map(|v| js_round(v.clamp(0.0, limits::MAX_SEPARATION)) as i64)
        };
        let mut layout = Map::new();
        layout.insert(
            "rankDirection".into(),
            json!(auto.rank_direction.map_or("TopBottom", |d| d.as_str())),
        );
        if let Some(gap) = gap(auto.rank_separation) {
            layout.insert("rankSeparation".into(), json!(gap));
        }
        if let Some(gap) = gap(auto.node_separation) {
            layout.insert("nodeSeparation".into(), json!(gap));
        }
        settings.insert("automaticLayout".into(), Value::Object(layout));
    }
    (!settings.is_empty()).then_some(settings)
}

/// `elements` with a boundary round each group of them, and round each group in a group, when
/// the model's group separator nests them, such as "Voyago/Digital". A group's boundary is in
/// the boundary its elements are in, and an element in a group is in the group's.
fn with_groups(
    elements: Vec<Map<String, Value>>,
    model_ids: &[(String, String)],
    context: &mut Context<'_, '_>,
) -> Vec<Map<String, Value>> {
    let separator = context
        .workspace
        .model
        .as_ref()
        .and_then(|m| m.properties.as_ref())
        .and_then(|p| p.get(GROUP_SEPARATOR_PROPERTY))
        .cloned();
    let mut groups: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut result = Vec::with_capacity(elements.len());
    for mut element in elements {
        let model_id = model_ids
            .iter()
            .find(|(e, _)| Some(e.as_str()) == text(&element, "id"))
            .map(|(_, m)| m.clone());
        let group = if text(&element, "kind") == Some("boundary") {
            None
        } else {
            model_id
                .and_then(|m| context.index.element(&m))
                .and_then(|e| e.group.as_deref())
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .map(str::to_owned)
        };
        let Some(group) = group else {
            result.push(element);
            continue;
        };
        let names: Vec<String> = match separator.as_deref().filter(|s| !s.is_empty()) {
            Some(separator) => group
                .split(separator)
                .map(str::trim)
                .map(str::to_owned)
                .collect(),
            None => vec![group.clone()],
        }
        .into_iter()
        .filter(|n| !n.is_empty())
        .collect();
        let mut parent_id = text(&element, "parentId").map(str::to_owned);
        for depth in 0..names.len() {
            let path = names[..=depth].join(separator.as_deref().unwrap_or_default());
            let key = format!("{}\u{0}{path}", parent_id.as_deref().unwrap_or_default());
            if !groups.iter().any(|(k, _)| *k == key) {
                let style = element_style(
                    context.configuration(),
                    &["Group".to_owned(), format!("Group:{path}")],
                    ColorScheme::Light,
                );
                let mut boundary = Map::new();
                boundary.insert("id".into(), json!(format!("g-{}", groups.len() + 1)));
                boundary.insert("kind".into(), json!("boundary"));
                boundary.insert("boundaryType".into(), json!("group"));
                boundary.insert(
                    "label".into(),
                    json!(context.fit(&names[depth], limits::NAME)),
                );
                if let Some(parent) = &parent_id {
                    boundary.insert("parentId".into(), json!(parent));
                }
                boundary_look(&mut boundary, &style);
                boundary.insert("x".into(), json!(0));
                boundary.insert("y".into(), json!(0));
                groups.push((key.clone(), boundary));
            }
            parent_id = groups
                .iter()
                .find(|(k, _)| *k == key)
                .and_then(|(_, g)| text(g, "id"))
                .map(str::to_owned);
        }
        match parent_id {
            Some(parent) => {
                element.insert("parentId".into(), json!(parent));
            }
            None => {
                element.remove("parentId");
            }
        }
        result.push(element);
    }
    // Groups before what they hold, as boundaries are drawn behind.
    groups.into_iter().map(|(_, g)| g).chain(result).collect()
}

/// Whether a relationship is asynchronous, by its interaction style or its tags.
fn is_async(entry: &hiero_core::structurizr::index::RelationshipEntry) -> bool {
    entry.relationship.interaction_style == Some(InteractionStyle::Asynchronous)
        || entry.tags.iter().any(|t| t == built_in_tags::ASYNCHRONOUS)
}

/// A relationship's model details, its asynchronous tags left out when it's asynchronous,
/// which its kind says instead.
fn relationship_details(
    entry: &hiero_core::structurizr::index::RelationshipEntry,
    context: &mut Context<'_, '_>,
) -> Map<String, Value> {
    let item = &entry.relationship.item;
    let mut map = Map::new();
    let tags: Vec<String> = if is_async(entry) {
        entry
            .tags
            .iter()
            .filter(|t| *t != built_in_tags::ASYNCHRONOUS && *t != built_in_tags::SYNCHRONOUS)
            .cloned()
            .collect()
    } else {
        entry.tags.clone()
    };
    context.details(
        &mut map,
        &tags,
        entry.model_id.as_deref(),
        item.url.as_deref(),
        &item.properties.clone().unwrap_or_default(),
        item.perspectives.as_deref().unwrap_or_default(),
    );
    map
}

/// A relationship's line on a view: its routing and where its caption sits, each the view's own,
/// else its style's, and the corners it passes through, still in Structurizr's units, which
/// `laid_out` places.
fn route_of(
    map: &mut Map<String, Value>,
    shown: &RelationshipView,
    entry: &hiero_core::structurizr::index::RelationshipEntry,
    context: &Context<'_, '_>,
) {
    let style = relationship_style(
        context
            .workspace
            .views
            .as_ref()
            .and_then(|v| v.configuration.as_ref()),
        &entry.tags,
        ColorScheme::Light,
    );
    let routing = arrow_routing(shown.routing.or(style.routing));
    if !routing.is_straight() {
        map.insert("routing".into(), json!(routing.key()));
    }
    // Where its caption sits along the line: the view's own, else its style's.
    if let Some(position) = label_position(shown.position.or(style.position)) {
        map.insert("labelPosition".into(), json!(position));
    }
    if let Some(vertices) = shown.vertices.as_ref().filter(|v| !v.is_empty()) {
        let points: Vec<Value> = vertices
            .iter()
            .map(|v| json!({"x": v.x, "y": v.y}))
            .collect();
        map.insert("vertices".into(), Value::Array(points));
    }
}

/// `connections`' corners, in Structurizr's units, placed as `laid_out` placed the elements:
/// scaled and moved by `offset` when the elements are where the JSON put them, and else left
/// out, as they'd be nowhere near the elements laid out.
fn placed_vertices(connections: &mut [Value], placed: Option<Offset>) {
    for connection in connections {
        let Value::Object(map) = connection else {
            continue;
        };
        let Some(Value::Array(vertices)) = map.remove("vertices") else {
            continue;
        };
        let Some((dx, dy)) = placed else {
            continue;
        };
        let scaled: Vec<Value> = vertices
            .iter()
            .map(|v| {
                let at = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                json!({
                    "x": js_round(at("x") * JSON_SCALE) + dx,
                    "y": js_round(at("y") * JSON_SCALE) + dy,
                })
            })
            .collect();
        map.insert("vertices".into(), Value::Array(scaled));
    }
}

/// The diagram's element for each model element, the last that stands for it.
fn element_ids(model_ids: &[(String, String)]) -> HashMap<&str, &str> {
    model_ids
        .iter()
        .map(|(e, m)| (m.as_str(), e.as_str()))
        .collect()
}

fn kinds_of(elements: &[Map<String, Value>]) -> HashMap<String, String> {
    elements
        .iter()
        .filter_map(|e| Some((text(e, "id")?.to_owned(), text(e, "kind")?.to_owned())))
        .collect()
}

/// The view's relationships as C4 relationships between the diagram's elements. One to or
/// from a boundary, one from an element to itself, and a second one the same way between two
/// elements are left out, as C4 diagrams can't draw them.
fn c4_connections(
    view: &ViewIn,
    elements: &[Map<String, Value>],
    model_ids: &[(String, String)],
    context: &mut Context<'_, '_>,
) -> Vec<Value> {
    let element_id_of = element_ids(model_ids);
    let kind_of = kinds_of(elements);
    let mut connections = Vec::new();
    let mut joined: HashSet<(String, String)> = HashSet::new();
    for shown in view.model.relationships.iter().flatten() {
        let Some(entry) = context.index.relationship(&shown.id).cloned() else {
            continue;
        };
        let relationship = &entry.relationship;
        let (Some(source), Some(target)) = (
            element_id_of.get(relationship.source_id.as_str()),
            element_id_of.get(relationship.destination_id.as_str()),
        ) else {
            continue;
        };
        if kind_of.get(*source).map(String::as_str) == Some("boundary")
            || kind_of.get(*target).map(String::as_str) == Some("boundary")
        {
            context.report.add(
                "Relationships to or from a boundary were left out",
                Some(view.key()),
            );
            continue;
        }
        if source == target {
            context.report.add(
                "Relationships from an element to itself were left out",
                Some(view.key()),
            );
            continue;
        }
        if !joined.insert(((*source).to_owned(), (*target).to_owned())) {
            context.report.add(
                "Where two elements had more than one relationship the same way, only the first was kept",
                Some(view.key()),
            );
            continue;
        }
        // Asynchronous is kept as the relationship's own, not as a tag, which export adds
        // back. Structurizr tags every relationship Synchronous at first, so that tag goes
        // with it.
        let mut map = relationship_details(&entry, context);
        if is_async(&entry) {
            map.insert("kind".into(), json!("async"));
        }
        map.insert("id".into(), json!(format!("r-{}", relationship.item.id)));
        map.insert("sourceId".into(), json!(source));
        map.insert("targetId".into(), json!(target));
        context.optional(
            &mut map,
            "description",
            shown
                .description
                .as_deref()
                .or(relationship.description.as_deref()),
            limits::RELATIONSHIP_DESCRIPTION,
        );
        context.optional(
            &mut map,
            "technology",
            relationship.technology.as_deref(),
            limits::TECHNOLOGY,
        );
        route_of(&mut map, shown, &entry, context);
        connections.push(Value::Object(map));
    }
    connections
}

/// A dynamic view's steps in order, with their entries, those whose relationships aren't in
/// the model left out.
fn ordered_steps<'a>(
    steps: &'a [RelationshipView],
    context: &Context<'_, '_>,
) -> Vec<(
    &'a RelationshipView,
    hiero_core::structurizr::index::RelationshipEntry,
)> {
    let mut found: Vec<(usize, &RelationshipView, _)> = steps
        .iter()
        .enumerate()
        .filter_map(|(i, step)| Some((i, step, context.index.relationship(&step.id)?.clone())))
        .collect();
    found.sort_by(|a, b| {
        compare_orders(a.1.order.as_deref(), b.1.order.as_deref()).then(a.0.cmp(&b.0))
    });
    found.into_iter().map(|(_, s, e)| (s, e)).collect()
}

/// A dynamic view's steps as a dynamic C4 diagram's relationships, in order, one each, with the
/// step's own description, else its relationship's. An answer runs from the relationship's
/// destination back to its source. Steps to or from a boundary, or from an element to itself,
/// are left out, as C4 diagrams can't draw them.
fn dynamic_connections(
    steps: &[RelationshipView],
    elements: &[Map<String, Value>],
    model_ids: &[(String, String)],
    context: &mut Context<'_, '_>,
    key: &str,
) -> Vec<Value> {
    let element_id_of = element_ids(model_ids);
    let kind_of = kinds_of(elements);
    let mut connections = Vec::new();
    for (n, (step, entry)) in ordered_steps(steps, context).into_iter().enumerate() {
        let relationship = &entry.relationship;
        let response = step.response == Some(true);
        let (from, to) = if response {
            (&relationship.destination_id, &relationship.source_id)
        } else {
            (&relationship.source_id, &relationship.destination_id)
        };
        let (Some(source), Some(target)) = (
            element_id_of.get(from.as_str()),
            element_id_of.get(to.as_str()),
        ) else {
            continue;
        };
        if kind_of.get(*source).map(String::as_str) == Some("boundary")
            || kind_of.get(*target).map(String::as_str) == Some("boundary")
        {
            context.report.add(
                "Relationships to or from a boundary were left out",
                Some(key),
            );
            continue;
        }
        if source == target {
            context.report.add(
                "Relationships from an element to itself were left out",
                Some(key),
            );
            continue;
        }
        let mut map = relationship_details(&entry, context);
        if response {
            map.insert("kind".into(), json!("return"));
        } else if is_async(&entry) {
            map.insert("kind".into(), json!("async"));
        }
        map.insert(
            "id".into(),
            json!(format!("r-{}-{}", relationship.item.id, n + 1)),
        );
        map.insert("sourceId".into(), json!(source));
        map.insert("targetId".into(), json!(target));
        context.optional(
            &mut map,
            "description",
            step.description
                .as_deref()
                .or(relationship.description.as_deref()),
            limits::RELATIONSHIP_DESCRIPTION,
        );
        context.optional(
            &mut map,
            "technology",
            relationship.technology.as_deref(),
            limits::TECHNOLOGY,
        );
        let order = step.order.as_deref().map(str::trim).filter(|o| {
            !o.is_empty()
                && o.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                && o.chars().count() <= limits::STEP_ORDER
        });
        map.insert(
            "order".into(),
            json!(order.map_or_else(|| (n + 1).to_string(), str::to_owned)),
        );
        route_of(&mut map, step, &entry, context);
        connections.push(Value::Object(map));
    }
    connections
}

/// How far elements placed where the JSON put them were moved, across and down.
type Offset = (f64, f64);

/// `elements` placed: where the workspace's JSON put them, scaled, when it put them anywhere
/// and that's wanted, or else by the automatic layout, the way the view's automatic layout
/// says. Boundaries are sized to hold what's in them. With the elements, how far they were moved
/// from where the JSON put them, scaled, when they're there, and else none.
fn laid_out(
    view: &ViewIn,
    elements: Vec<Map<String, Value>>,
    connections: &[Value],
    context: &Context<'_, '_>,
) -> (Vec<Map<String, Value>>, Option<Offset>) {
    let positions: HashMap<&str, (f64, f64)> = view
        .model
        .elements
        .iter()
        .flatten()
        .map(|e| (e.id.as_str(), (e.x.unwrap_or(0.0), e.y.unwrap_or(0.0))))
        .collect();
    let id_of = |e: &Map<String, Value>| text(e, "id").unwrap_or_default().to_owned();
    let parent_of = |e: &Map<String, Value>| text(e, "parentId").map(str::to_owned);
    let is_boundary = |e: &Map<String, Value>| text(e, "kind") == Some("boundary");
    // A view with automatic layout is laid out when it's drawn, whatever positions it has.
    let distinct: HashSet<String> = view
        .model
        .elements
        .iter()
        .flatten()
        .map(|e| format!("{},{}", e.x.unwrap_or(0.0), e.y.unwrap_or(0.0)))
        .collect();
    let placed_in_json =
        context.layout_from_json && view.model.automatic_layout.is_none() && distinct.len() > 1;
    let holds_nothing = |id: &str| !elements.iter().any(|e| text(e, "parentId") == Some(id));

    let mut rects: HashMap<String, Rect> = HashMap::new();
    let mut offset = None;
    if placed_in_json {
        // Where the workspace put each, scaled, so a diagram exported from here comes back
        // where it was.
        for element in elements.iter().filter(|e| !is_boundary(e)) {
            let id = id_of(element);
            let model_id = id
                .strip_prefix("e-")
                .or_else(|| id.strip_prefix("b-"))
                .unwrap_or(&id);
            let (x, y) = positions.get(model_id).copied().unwrap_or((0.0, 0.0));
            let size = size_of(element);
            rects.insert(
                id.clone(),
                Rect::new(
                    snap(x * JSON_SCALE),
                    snap(y * JSON_SCALE),
                    size.width,
                    size.height,
                ),
            );
        }
        // Boundaries round what they hold, the innermost first, as an outer one holds them too.
        let depth = |element: &Map<String, Value>| {
            let mut depth = 0;
            let mut at = parent_of(element);
            while let Some(parent) = at {
                depth += 1;
                at = elements
                    .iter()
                    .find(|e| text(e, "id") == Some(parent.as_str()))
                    .and_then(parent_of);
                if depth > elements.len() {
                    break;
                }
            }
            depth
        };
        let mut containers: Vec<&Map<String, Value>> =
            elements.iter().filter(|e| is_boundary(e)).collect();
        containers.sort_by_key(|e| std::cmp::Reverse(depth(e)));
        for container in containers {
            let id = id_of(container);
            let inside: Vec<Rect> = elements
                .iter()
                .filter(|e| parent_of(e).as_deref() == Some(id.as_str()))
                .filter_map(|e| rects.get(&id_of(e)).copied())
                .collect();
            if inside.is_empty() {
                // Under everything placed, as nothing in it says where it goes.
                let bottom = rects.values().map(Rect::bottom).fold(ORIGIN.y, f64::max);
                rects.insert(
                    id,
                    Rect::new(
                        ORIGIN.x,
                        snap(bottom + GRID * 4.0),
                        EMPTY_BOUNDARY.width,
                        EMPTY_BOUNDARY.height,
                    ),
                );
                continue;
            }
            let left = inside.iter().map(|r| r.x).fold(f64::INFINITY, f64::min) - CONTAINER_PADDING;
            let top = inside.iter().map(|r| r.y).fold(f64::INFINITY, f64::min) - BOUNDARY_HEADER;
            let right = inside
                .iter()
                .map(Rect::right)
                .fold(f64::NEG_INFINITY, f64::max)
                + CONTAINER_PADDING;
            let bottom = inside
                .iter()
                .map(Rect::bottom)
                .fold(f64::NEG_INFINITY, f64::max)
                + CONTAINER_PADDING
                + BOUNDARY_FOOTER;
            rects.insert(id, Rect::new(left, top, right - left, bottom - top));
        }
        // Moved only as far as it takes for all of it, boundaries too, to be on the canvas.
        let shift = |least: f64| {
            if least < 0.0 {
                (-least / GRID).ceil() * GRID
            } else {
                0.0
            }
        };
        let dx = shift(rects.values().map(|r| r.x).fold(f64::INFINITY, f64::min));
        let dy = shift(rects.values().map(|r| r.y).fold(f64::INFINITY, f64::min));
        if dx != 0.0 || dy != 0.0 {
            for r in rects.values_mut() {
                r.x += dx;
                r.y += dy;
            }
        }
        offset = Some((dx, dy));
    } else {
        let layout = view.model.automatic_layout.as_ref();
        // People first: where arrows loop, the layout puts first what comes first.
        let ordered = elements
            .iter()
            .filter(|e| text(e, "kind") == Some("person"))
            .chain(
                elements
                    .iter()
                    .filter(|e| text(e, "kind") != Some("person")),
            );
        let nodes: Vec<LayoutNode> = ordered
            .map(|element| {
                let id = id_of(element);
                let parent_id = parent_of(element);
                if is_boundary(element) {
                    if holds_nothing(&id) {
                        // Laid out as a box of its own, as there's nothing in it to size it.
                        LayoutNode {
                            id,
                            width: EMPTY_BOUNDARY.width,
                            height: EMPTY_BOUNDARY.height,
                            parent_id,
                            header: 0.0,
                            padding: 0.0,
                            footer: 0.0,
                        }
                    } else {
                        LayoutNode {
                            id,
                            width: 0.0,
                            height: 0.0,
                            parent_id,
                            header: BOUNDARY_HEADER,
                            padding: CONTAINER_PADDING,
                            footer: BOUNDARY_FOOTER,
                        }
                    }
                } else {
                    let size = size_of(element);
                    LayoutNode {
                        id,
                        width: size.width,
                        height: size.height,
                        parent_id,
                        header: 0.0,
                        padding: 0.0,
                        footer: 0.0,
                    }
                }
            })
            .collect();
        let edges: Vec<LayoutEdge> = connections
            .iter()
            .map(|c| LayoutEdge {
                source_id: text(object(c), "sourceId").unwrap_or_default().to_owned(),
                target_id: text(object(c), "targetId").unwrap_or_default().to_owned(),
            })
            .collect();
        let direction = layout
            .and_then(|l| l.rank_direction)
            .and_then(|d| LayoutDirection::parse(d.as_str()))
            .unwrap_or(LayoutDirection::TopBottom);
        let options = LayoutOptions {
            direction,
            rank_separation: RANK_SEPARATION
                .max(layout.and_then(|l| l.rank_separation).unwrap_or(0.0) * JSON_SCALE),
            node_separation: NODE_SEPARATION
                .max(layout.and_then(|l| l.node_separation).unwrap_or(0.0) * JSON_SCALE),
            origin: ORIGIN,
        };
        rects = layered_layout(&nodes, &edges, options);
    }

    let elements = elements
        .into_iter()
        .map(|mut element| {
            let id = id_of(&element);
            match rects.get(&id) {
                None => {
                    // An empty boundary: placed at the start, at its own size.
                    element.insert("x".into(), json!(ORIGIN.x));
                    element.insert("y".into(), json!(ORIGIN.y));
                }
                Some(rect) => {
                    element.insert("x".into(), json!(rect.x));
                    element.insert("y".into(), json!(rect.y));
                    if is_boundary(&element) || has_shape_size(&element) {
                        element.insert("width".into(), json!(rect.width));
                        element.insert("height".into(), json!(rect.height));
                    }
                }
            }
            element
        })
        .collect();
    (elements, offset)
}

/// A view's animation as diagram tags and scenes: a tag for each step, "Step 1" and so on,
/// holding the elements it adds, and a scene for each, showing it and every step before it.
/// Steps that add nothing on the diagram are left out.
fn animation_tags(
    steps: &[AnimationStep],
    model_ids: &[(String, String)],
    elements: &[Map<String, Value>],
) -> (Vec<Value>, Vec<Value>, HashMap<String, Vec<String>>) {
    let element_id_of = element_ids(model_ids);
    let on_diagram: HashSet<&str> = elements
        .iter()
        .filter(|e| text(e, "kind") != Some("boundary"))
        .filter_map(|e| text(e, "id"))
        .collect();
    let mut tags: Vec<Value> = Vec::new();
    let mut tag_ids: Vec<String> = Vec::new();
    let mut scenes: Vec<Value> = Vec::new();
    let mut tagged: HashMap<String, Vec<String>> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut sorted: Vec<&AnimationStep> = steps.iter().collect();
    sorted.sort_by(|a, b| a.order.total_cmp(&b.order));
    for step in sorted {
        let mut added: Vec<String> = Vec::new();
        for id in step.elements.iter().flatten() {
            if let Some(element) = element_id_of.get(id.as_str())
                && on_diagram.contains(element)
                && !seen.contains(*element)
                && !added.iter().any(|a| a == element)
            {
                added.push((*element).to_owned());
            }
        }
        if added.is_empty() {
            continue;
        }
        let number = tags.len() + 1;
        let id = format!("step-{number}");
        let name = format!("Step {number}");
        tags.push(json!({"id": id, "name": name}));
        tag_ids.push(id.clone());
        scenes.push(json!({"id": format!("scene-step-{number}"), "name": name, "tags": tag_ids}));
        for element in added {
            seen.insert(element.clone());
            tagged.insert(element, vec![id.clone()]);
        }
    }
    (tags, scenes, tagged)
}

/// The diagram file's JSON for a view, of `diagram_type`, with `content`: its elements,
/// connections, tags, scenes, and settings.
fn diagram_of(
    view: &ModelView,
    diagram_type: &str,
    subtype: Option<&str>,
    content: Map<String, Value>,
    context: &mut Context<'_, '_>,
) -> Map<String, Value> {
    let mut diagram = Map::new();
    diagram.insert(
        "id".into(),
        json!((context.new_id)(&view.view.key, diagram_type)),
    );
    let name = view_name(&view.view);
    diagram.insert("name".into(), json!(context.fit(&name, limits::NAME)));
    diagram.insert("type".into(), json!(diagram_type));
    if let Some(subtype) = subtype {
        diagram.insert("subtype".into(), json!(subtype));
    }
    context.optional(
        &mut diagram,
        "description",
        view.view.description.as_deref(),
        limits::DIAGRAM_DESCRIPTION,
    );
    diagram.extend(content);
    diagram
        .entry("connections")
        .or_insert_with(|| Value::Array(Vec::new()));
    diagram.insert("createdAt".into(), json!(context.now));
    diagram.insert("updatedAt".into(), json!(context.now));
    diagram
}

/// Compares step numbers such as "2" and "10", or "2.1" and "2.10", by their numbers.
fn compare_orders(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    let parts = |order: Option<&str>| -> Vec<f64> {
        order
            .unwrap_or_default()
            .split('.')
            .map(|p| {
                let p = p.trim();
                if p.is_empty() {
                    0.0
                } else {
                    p.parse::<f64>().unwrap_or(f64::NAN)
                }
            })
            .collect()
    };
    let (x, y) = (parts(a), parts(b));
    for i in 0..x.len().max(y.len()) {
        let difference = x.get(i).copied().unwrap_or(-1.0) - y.get(i).copied().unwrap_or(-1.0);
        if difference != 0.0 && !difference.is_nan() {
            return difference.total_cmp(&0.0);
        }
    }
    std::cmp::Ordering::Equal
}

/// A system landscape view of the whole model, for a workspace without one: every person,
/// system, and custom element, and the relationships between them.
fn generated_landscape(context: &mut Context<'_, '_>) -> Converted {
    let ids: Vec<String> = context
        .index
        .elements()
        .iter()
        .filter(|e| {
            matches!(
                e.model_type,
                ModelType::Person | ModelType::SoftwareSystem | ModelType::CustomElement
            )
        })
        .map(|e| e.id.clone())
        .collect();
    let relationships: Vec<String> = context
        .index
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .filter(|r| ids.contains(&r.source_id) && ids.contains(&r.destination_id))
        .map(|r| r.item.id.clone())
        .collect();
    let name = context
        .workspace
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("Workspace")
        .to_owned();
    let view = ViewIn {
        model: ModelView {
            view: View {
                key: "Landscape".into(),
                title: Some(format!("{name}: the system landscape")),
                ..View::default()
            },
            elements: Some(
                ids.into_iter()
                    .map(|id| hiero_core::structurizr::workspace::ElementView {
                        id,
                        x: None,
                        y: None,
                    })
                    .collect(),
            ),
            relationships: Some(
                relationships
                    .into_iter()
                    .map(|id| RelationshipView {
                        id,
                        ..RelationshipView::default()
                    })
                    .collect(),
            ),
            ..ModelView::default()
        },
        ..ViewIn::default()
    };
    let from_json = std::mem::replace(&mut context.layout_from_json, false);
    let converted = static_view_to_diagram(&view, ViewKind::Landscape, context, None);
    context.layout_from_json = from_json;
    converted
}

/// A dynamic view as a dynamic C4 diagram, of the containers of the system it's about, the
/// components of the container it's about, or, about neither, the people and systems in it.
fn dynamic_view_to_c4(
    view: &ViewIn,
    element_id: Option<&str>,
    context: &mut Context<'_, '_>,
) -> Converted {
    let scope = element_id
        .and_then(|id| context.index.element(id))
        .map(|e| e.model_type);
    let kind = match scope {
        Some(ModelType::Container) => ViewKind::Component,
        Some(ModelType::SoftwareSystem) => ViewKind::Container,
        _ => ViewKind::Landscape,
    };
    let mut as_static = view.clone();
    match kind {
        ViewKind::Component => as_static.container_id = element_id.map(str::to_owned),
        ViewKind::Container => as_static.model.software_system_id = element_id.map(str::to_owned),
        _ => {}
    }
    let steps = view.model.relationships.clone().unwrap_or_default();
    static_view_to_diagram(&as_static, kind, context, Some(&steps))
}

/// A dynamic view as a sequence diagram: its participants in a row, in the order they first
/// take part, and its steps, in order, as messages. A step against its relationship's way is
/// an answer, and an asynchronous relationship's an asynchronous message. Steps in parallel
/// follow one another.
fn dynamic_view_to_sequence(view: &ViewIn, context: &mut Context<'_, '_>) -> Converted {
    let steps = view.model.relationships.clone().unwrap_or_default();
    let ordered = ordered_steps(&steps, context);
    let orders: Vec<Option<&str>> = ordered.iter().map(|(s, _)| s.order.as_deref()).collect();
    if orders
        .iter()
        .enumerate()
        .any(|(i, o)| o.is_some() && orders[..i].contains(o))
    {
        context.report.add(
            "Parallel steps in dynamic views are shown one after another",
            Some(view.key()),
        );
    }
    let mut participants: Vec<Value> = Vec::new();
    let mut model_ids: Vec<(String, String)> = Vec::new();
    let mut messages: Vec<Value> = Vec::new();
    for (i, (step, entry)) in ordered.iter().enumerate() {
        let relationship = &entry.relationship;
        let response = step.response == Some(true);
        let (from, to) = if response {
            (&relationship.destination_id, &relationship.source_id)
        } else {
            (&relationship.source_id, &relationship.destination_id)
        };
        let mut participant_id = |model_id: &str, context: &mut Context<'_, '_>| -> String {
            let id = format!("p-{model_id}");
            if !model_ids.iter().any(|(e, _)| *e == id)
                && let Some(entry) = context.index.element(model_id).cloned()
            {
                let mut p = participant(&entry, context);
                p.insert("id".into(), json!(id));
                p.insert("x".into(), json!(participants.len() as f64 * 1000.0));
                p.insert("y".into(), json!(0));
                participants.push(Value::Object(p));
                model_ids.push((id.clone(), model_id.to_owned()));
            }
            id
        };
        let source = participant_id(from, context);
        let target = participant_id(to, context);
        let mut message = Map::new();
        message.insert("id".into(), json!(format!("m-{}", i + 1)));
        message.insert("sourceId".into(), json!(source));
        message.insert("targetId".into(), json!(target));
        if response {
            message.insert("kind".into(), json!("return"));
        } else if is_async(entry) {
            message.insert("kind".into(), json!("async"));
        }
        context.optional(
            &mut message,
            "label",
            step.description
                .as_deref()
                .or(relationship.description.as_deref()),
            limits::MESSAGE_LABEL,
        );
        messages.push(Value::Object(message));
    }
    let mut content = Map::new();
    content.insert("elements".into(), Value::Array(participants));
    content.insert("connections".into(), Value::Array(messages));
    Converted {
        diagram: diagram_of(&view.model, "sequence", None, content, context),
        model_ids,
    }
}

// The workspace.

/// A view to import, with what it's about, and the diagram it becomes.
struct Planned {
    key: String,
    order: f64,
    kind: ViewKind,
    /// The element it's about: the system, container, or dynamic view's scope.
    scope_id: Option<String>,
    /// The view it came from, for a filtered view to filter.
    view: Option<ViewIn>,
    /// A filtered view's base, which it goes under.
    parent_key: Option<String>,
    converted: Converted,
}

/// `workspace`'s views as diagrams, with a report of what couldn't be imported, or why it
/// couldn't be imported at all.
pub fn workspace_to_diagrams(
    workspace: &Workspace,
    options: ImportOptions<'_>,
) -> Result<WorkspaceImport, String> {
    let mut report = ImportReport::default();
    for field in &options.ignored {
        report.add("Fields ArchHiero doesn’t read were left out", Some(field));
    }
    let mut context = Context {
        workspace,
        index: index_model(workspace),
        report,
        layout_from_json: options.layout_from_json,
        now: options.now,
        new_id: options
            .new_id
            .unwrap_or_else(|| Box::new(|_: &str, _: &str| DiagramId::new_v4().0)),
    };
    let chosen = |key: &str| {
        options
            .views
            .as_ref()
            .is_none_or(|v| v.iter().any(|k| k == key))
    };
    let mut planned: Vec<Planned> = Vec::new();
    let empty = hiero_core::structurizr::workspace::Views::default();
    let views = workspace.views.as_ref().unwrap_or(&empty);
    let plan = |view: ViewIn,
                kind: ViewKind,
                scope_id: Option<String>,
                context: &mut Context<'_, '_>,
                planned: &mut Vec<Planned>| {
        if !chosen(view.key()) {
            return;
        }
        let converted = match kind {
            ViewKind::Dynamic if options.dynamic_as_c4 => {
                dynamic_view_to_c4(&view, scope_id.as_deref(), context)
            }
            ViewKind::Dynamic => dynamic_view_to_sequence(&view, context),
            _ => static_view_to_diagram(&view, kind, context, None),
        };
        planned.push(Planned {
            key: view.key().to_owned(),
            order: view.model.view.order.unwrap_or(f64::MAX),
            kind,
            scope_id,
            view: Some(view),
            parent_key: None,
            converted,
        });
    };
    let model_view = |model: &ModelView| ViewIn {
        model: model.clone(),
        ..ViewIn::default()
    };
    for v in views.system_landscape_views.iter().flatten() {
        plan(
            model_view(&v.view),
            ViewKind::Landscape,
            None,
            &mut context,
            &mut planned,
        );
    }
    for v in views.system_context_views.iter().flatten() {
        let scope = v.view.software_system_id.clone();
        plan(
            model_view(&v.view),
            ViewKind::Context,
            scope,
            &mut context,
            &mut planned,
        );
    }
    for v in views.container_views.iter().flatten() {
        let mut view = model_view(&v.view);
        view.shows_other_boundaries = v.external_software_system_boundaries_visible == Some(true);
        let scope = v.view.software_system_id.clone();
        plan(view, ViewKind::Container, scope, &mut context, &mut planned);
    }
    for v in views.component_views.iter().flatten() {
        let mut view = model_view(&v.view);
        view.container_id = Some(v.container_id.clone());
        view.shows_other_boundaries = v.external_container_boundaries_visible == Some(true);
        plan(
            view,
            ViewKind::Component,
            Some(v.container_id.clone()),
            &mut context,
            &mut planned,
        );
    }
    for v in views.custom_views.iter().flatten() {
        plan(
            model_view(v),
            ViewKind::Custom,
            None,
            &mut context,
            &mut planned,
        );
    }
    for v in views.dynamic_views.iter().flatten() {
        let scope = v.element_id.clone();
        plan(
            model_view(&v.view),
            ViewKind::Dynamic,
            scope,
            &mut context,
            &mut planned,
        );
    }
    for v in views.deployment_views.iter().flatten() {
        let mut view = model_view(&v.view);
        view.environment = Some(v.environment.clone());
        let scope = v.view.software_system_id.clone();
        plan(
            view,
            ViewKind::Deployment,
            scope,
            &mut context,
            &mut planned,
        );
    }
    let filters: Vec<_> = views
        .filtered_views
        .iter()
        .flatten()
        .filter(|f| chosen(&f.view.key))
        .cloned()
        .collect();
    if options.filtered_as_diagrams {
        let made = filtered_diagrams(&filters, &planned, &mut context);
        planned.extend(made);
    }
    for view in views.image_views.iter().flatten() {
        context
            .report
            .add("Image views aren’t imported", Some(&view.view.key));
    }
    for theme in views
        .configuration
        .iter()
        .flat_map(|c| c.themes.iter().flatten())
    {
        context.report.add(
            "Themes weren’t applied, as their icons weren’t fetched",
            Some(theme),
        );
    }
    if has_documentation(workspace) {
        context
            .report
            .add("Documentation and decision records aren’t imported", None);
    }
    if planned.is_empty() && context.index.elements().is_empty() {
        return Err("The workspace has nothing in it to import.".into());
    }
    planned.sort_by(|a, b| a.order.total_cmp(&b.order));

    // The top: the default view if it's a landscape, else the first landscape, else the
    // default view, else the only view about the whole model or a system as a whole, else the
    // first. A landscape of the whole model is made for the top only when several views would
    // need one.
    let default_key = views
        .configuration
        .as_ref()
        .and_then(|c| c.default_view.clone());
    let is_default = |p: &Planned| Some(&p.key) == default_key.as_ref();
    let landscape_at = |pred: &dyn Fn(&Planned) -> bool| {
        planned
            .iter()
            .position(|p| p.kind == ViewKind::Landscape && pred(p))
    };
    let top_level: Vec<usize> = planned
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            p.parent_key.is_none()
                && (matches!(p.kind, ViewKind::Context | ViewKind::Custom)
                    || (matches!(p.kind, ViewKind::Dynamic | ViewKind::Deployment)
                        && p.scope_id.is_none()))
        })
        .map(|(i, _)| i)
        .collect();
    let root_at = landscape_at(&is_default)
        .or_else(|| landscape_at(&|_| true))
        .or_else(|| {
            planned
                .iter()
                .position(|p| is_default(p) && p.parent_key.is_none())
        })
        .or_else(|| (top_level.len() == 1).then(|| top_level[0]))
        .or_else(|| {
            top_level
                .is_empty()
                .then(|| planned.iter().position(|p| p.parent_key.is_none()))
                .flatten()
        });
    let (mut all, root) = match root_at {
        Some(at) => (planned, at),
        None => {
            let converted = generated_landscape(&mut context);
            let mut all = vec![Planned {
                key: String::new(),
                order: -1.0,
                kind: ViewKind::Landscape,
                scope_id: None,
                view: None,
                parent_key: None,
                converted,
            }];
            all.extend(planned);
            (all, 0)
        }
    };

    distinct_names(&mut all);
    let parent_of = parents(&all, root, &context.index, default_key.as_deref());
    if !options.filtered_as_diagrams {
        add_filtered_scenes(&filters, &mut all, &mut context);
    }
    linked(&mut all, &context.index, default_key.as_deref());

    // Each diagram after the one it's under.
    let mut ordered: Vec<(usize, Option<usize>)> = Vec::new();
    let mut queue = std::collections::VecDeque::from([root]);
    while let Some(at) = queue.pop_front() {
        ordered.push((at, parent_of[at]));
        queue.extend((0..all.len()).filter(|&i| i != root && parent_of[i] == Some(at)));
    }
    let id_of = |i: usize| {
        all[i]
            .converted
            .diagram
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let mut made: Vec<(StoredDiagram, Option<String>)> = Vec::new();
    for (at, parent) in ordered {
        let diagram = &all[at].converted.diagram;
        let name = all[at].converted.name().to_owned();
        let file = json!({
            "format": DIAGRAM_FILE_FORMAT,
            "version": DIAGRAM_FILE_VERSION,
            "diagram": Value::Object(diagram.clone()),
        });
        let mut stored = diagram_from_file(&file).map_err(|DiagramFileError(e)| {
            format!("“{name}” couldn’t be made into a diagram: {e}")
        })?;
        // Arranged as the type arranges it, such as a sequence diagram's participants in a row.
        let ops = ops(stored.meta.diagram_type);
        if let Ok(arranged) = ops.arranged(&stored.content, &stored.colors) {
            stored.content = arranged;
        }
        made.push((stored, parent.map(id_of)));
    }
    let mut made = made.into_iter();
    let (top, _) = made
        .next()
        .ok_or("The workspace has nothing in it to import.")?;
    Ok(WorkspaceImport {
        files: DiagramFile {
            diagram: top,
            sub_diagrams: made
                .map(|(diagram, parent)| SubDiagram {
                    parent: DiagramId(parent.unwrap_or_default()),
                    diagram,
                })
                .collect(),
        },
        report: context.report.lines(),
    })
}

/// The view each view goes under, by index. Of several views of the same kind about the same
/// element, the default one, else the first, is the one the element links to, and the others
/// sit beside it.
fn parents(
    all: &[Planned],
    root: usize,
    index: &ModelIndex,
    default_key: Option<&str>,
) -> Vec<Option<usize>> {
    let primary = primary_views(all, default_key);
    let system_of = |id: Option<&str>| {
        id.and_then(|id| index.element(id))
            .and_then(|e| e.parent_id.clone())
    };
    let view_of = |kind: ViewKind, id: Option<&str>| {
        id.and_then(|id| primary.get(&(kind_key(kind), id.to_owned())).copied())
    };
    all.iter()
        .enumerate()
        .map(|(i, view)| {
            if i == root {
                return None;
            }
            if let Some(parent_key) = &view.parent_key {
                return Some(
                    all.iter()
                        .position(|p| p.key == *parent_key)
                        .unwrap_or(root),
                );
            }
            let scope = view.scope_id.as_deref();
            let parent = match view.kind {
                ViewKind::Container => view_of(ViewKind::Context, scope),
                ViewKind::Component => {
                    let system = system_of(scope);
                    view_of(ViewKind::Container, system.as_deref())
                        .or_else(|| view_of(ViewKind::Context, system.as_deref()))
                }
                ViewKind::Deployment => view_of(ViewKind::Container, scope)
                    .or_else(|| view_of(ViewKind::Context, scope)),
                ViewKind::Dynamic => {
                    match scope.and_then(|s| index.element(s)).map(|e| e.model_type) {
                        Some(ModelType::Container) => {
                            let system = system_of(scope);
                            view_of(ViewKind::Component, scope)
                                .or_else(|| view_of(ViewKind::Container, system.as_deref()))
                                .or_else(|| view_of(ViewKind::Context, system.as_deref()))
                        }
                        Some(ModelType::SoftwareSystem) => view_of(ViewKind::Container, scope)
                            .or_else(|| view_of(ViewKind::Context, scope)),
                        _ => None,
                    }
                }
                _ => None,
            }
            .unwrap_or(root);
            Some(if parent == i { root } else { parent })
        })
        .collect()
}

/// A kind of view as the primary views are keyed by it: a filtered view as a diagram is of
/// its base's kind.
const fn kind_key(kind: ViewKind) -> u8 {
    kind as u8
}

/// The view elements link to, for each kind of view and element, by index.
fn primary_views(all: &[Planned], default_key: Option<&str>) -> HashMap<(u8, String), usize> {
    let mut sorted: Vec<usize> = (0..all.len()).collect();
    sorted.sort_by(|&a, &b| {
        let default = |i: usize| Some(all[i].key.as_str()) == default_key;
        default(b)
            .cmp(&default(a))
            .then(all[a].order.total_cmp(&all[b].order))
    });
    let mut primary = HashMap::new();
    for i in sorted {
        if let Some(scope) = &all[i].scope_id {
            primary
                .entry((kind_key(all[i].kind), scope.clone()))
                .or_insert(i);
        }
    }
    primary
}

/// Each view's diagram with its elements linking to the diagrams that detail them: a system
/// to its context view, or from its context view, to its container view, and a container to
/// its component view.
fn linked(all: &mut [Planned], index: &ModelIndex, default_key: Option<&str>) {
    let primary = primary_views(all, default_key);
    let ids: Vec<String> = all
        .iter()
        .map(|p| {
            text(&p.converted.diagram, "id")
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    let kinds: Vec<ViewKind> = all.iter().map(|p| p.kind).collect();
    let detail_of = |model_id: &str, at: usize| -> Option<usize> {
        let get = |kind: ViewKind| primary.get(&(kind_key(kind), model_id.to_owned())).copied();
        let candidates = match index.element(model_id).map(|e| e.model_type) {
            Some(ModelType::SoftwareSystem) => {
                vec![get(ViewKind::Context), get(ViewKind::Container)]
            }
            Some(ModelType::Container) => vec![get(ViewKind::Component)],
            _ => vec![],
        };
        candidates.into_iter().flatten().find(|&c| {
            c != at && !(kinds[at] == ViewKind::Container && kinds[c] == ViewKind::Context)
        })
    };
    for at in 0..all.len() {
        if all[at].kind == ViewKind::Dynamic {
            continue;
        }
        let links: Vec<(usize, String)> = all[at]
            .converted
            .elements()
            .iter()
            .enumerate()
            .filter(|(_, e)| text(object(e), "kind") != Some("boundary"))
            .filter_map(|(i, e)| {
                let model_id = all[at].converted.model_id_of(text(object(e), "id")?)?;
                Some((i, ids[detail_of(model_id, at)?].clone()))
            })
            .collect();
        if let Some(Value::Array(elements)) = all[at].converted.diagram.get_mut("elements") {
            for (i, id) in links {
                if let Some(element) = elements[i].as_object_mut() {
                    element.insert("subDiagramId".into(), json!(id));
                }
            }
        }
    }
}

/// Each filtered view as a diagram of its own, under the diagram of the view it filters: that
/// view, with the elements the filter keeps, by their tags, and the relationships between
/// them. Deployment nodes are kept, as what's deployed on them is what's filtered.
fn filtered_diagrams(
    filters: &[hiero_core::structurizr::workspace::FilteredView],
    planned: &[Planned],
    context: &mut Context<'_, '_>,
) -> Vec<Planned> {
    let mut made = Vec::new();
    for filter in filters {
        let base = planned.iter().find(|p| p.key == filter.base_view_key);
        let Some((base, base_view)) = base
            .filter(|b| b.kind != ViewKind::Dynamic)
            .and_then(|b| Some((b, b.view.as_ref()?)))
        else {
            context.report.add(
                "Filtered views of views that weren’t imported were left out",
                Some(&filter.view.key),
            );
            continue;
        };
        let wanted: HashSet<&str> = filter.tags.iter().flatten().map(String::as_str).collect();
        let include = filter.mode == FilterMode::Include;
        let kept: HashSet<String> = base_view
            .model
            .elements
            .iter()
            .flatten()
            .filter_map(|placed| context.index.element(&placed.id))
            .filter(|entry| {
                entry.model_type == ModelType::DeploymentNode
                    || entry.tags.iter().any(|t| wanted.contains(t.as_str())) == include
            })
            .map(|entry| entry.id.clone())
            .collect();
        let mut view = base_view.clone();
        view.model.view = View {
            key: filter.view.key.clone(),
            order: filter.view.order,
            title: filter.view.title.clone(),
            name: Some(
                filter
                    .view
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("Filtered: {}", base.converted.name())),
            ),
            description: filter
                .view
                .description
                .clone()
                .or_else(|| base_view.model.view.description.clone()),
            properties: base_view.model.view.properties.clone(),
            generated_key: None,
        };
        view.model.animations = Some(Vec::new());
        view.model.elements = Some(
            base_view
                .model
                .elements
                .iter()
                .flatten()
                .filter(|e| kept.contains(&e.id))
                .cloned()
                .collect(),
        );
        view.model.relationships = Some(
            base_view
                .model
                .relationships
                .iter()
                .flatten()
                .filter(|r| {
                    context.index.relationship(&r.id).is_some_and(|e| {
                        kept.contains(&e.relationship.source_id)
                            && kept.contains(&e.relationship.destination_id)
                    })
                })
                .cloned()
                .collect(),
        );
        let converted = static_view_to_diagram(&view, base.kind, context, None);
        made.push(Planned {
            key: filter.view.key.clone(),
            order: filter.view.order.unwrap_or(f64::MAX),
            kind: base.kind,
            scope_id: None,
            view: None,
            parent_key: Some(base.key.clone()),
            converted,
        });
    }
    made
}

/// Each filtered view as a scene on the diagram of the view it filters: a tag holding the
/// elements it keeps, and a scene showing it. Elements it doesn't keep that are in no other
/// tag are put in a tag of their own, so the scene hides them. A last scene, Everything, shows
/// the whole view, as viewing starts on the last scene.
fn add_filtered_scenes(
    filters: &[hiero_core::structurizr::workspace::FilteredView],
    all: &mut [Planned],
    context: &mut Context<'_, '_>,
) {
    for base in all.iter_mut() {
        let mine: Vec<_> = filters
            .iter()
            .filter(|f| f.base_view_key == base.key)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let diagram = &mut base.converted.diagram;
        let list = |key: &str, diagram: &Map<String, Value>| -> Vec<Value> {
            diagram
                .get(key)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let mut tags = list("tags", diagram);
        let mut scenes = list("scenes", diagram);
        let elements = list("elements", diagram);
        let mut in_tags: Vec<Vec<String>> = elements
            .iter()
            .map(|e| {
                e.get("tags")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .collect();
        for (i, filter) in mine.iter().enumerate() {
            let name = filter
                .view
                .title
                .clone()
                .unwrap_or_else(|| filter.view.key.clone());
            let tag_id = format!("filter-{}", i + 1);
            tags.push(json!({"id": tag_id, "name": unique_name(&name, &tags)}));
            let scene_name = unique_name(&name, &scenes);
            scenes.push(json!({"id": format!("scene-filter-{}", i + 1), "name": scene_name, "tags": [tag_id]}));
            let wanted: HashSet<&str> = filter.tags.iter().flatten().map(String::as_str).collect();
            for (at, element) in elements.iter().enumerate() {
                let element = object(element);
                let model_id = text(element, "id")
                    .and_then(|id| base.converted.model_ids.iter().find(|(e, _)| e == id))
                    .map(|(_, m)| m.as_str());
                if text(element, "kind") == Some("boundary") {
                    continue;
                }
                let Some(model_id) = model_id else {
                    continue;
                };
                let has = context
                    .index
                    .element(model_id)
                    .is_some_and(|e| e.tags.iter().any(|t| wanted.contains(t.as_str())));
                if has == (filter.mode == FilterMode::Include) {
                    in_tags[at].push(tag_id.clone());
                }
            }
        }
        let untagged: Vec<usize> = elements
            .iter()
            .enumerate()
            .filter(|(at, e)| {
                text(object(e), "kind") != Some("boundary") && in_tags[*at].is_empty()
            })
            .map(|(at, _)| at)
            .collect();
        if !untagged.is_empty() {
            let name = unique_name("Filtered out", &tags);
            tags.push(json!({"id": "filter-rest", "name": name}));
            for at in untagged {
                in_tags[at].push("filter-rest".into());
            }
        }
        // Viewing starts on the last scene, which is the whole view again.
        let all_tags: Vec<Value> = tags.iter().filter_map(|t| t.get("id").cloned()).collect();
        let everything = unique_name("Everything", &scenes);
        scenes.push(json!({"id": "scene-filter-all", "name": everything, "tags": all_tags}));
        let elements: Vec<Value> = elements
            .into_iter()
            .zip(in_tags)
            .map(|(mut e, t)| {
                if !t.is_empty()
                    && let Some(e) = e.as_object_mut()
                {
                    e.insert("tags".into(), json!(t));
                }
                e
            })
            .collect();
        diagram.insert("tags".into(), Value::Array(tags));
        diagram.insert("scenes".into(), Value::Array(scenes));
        diagram.insert("elements".into(), Value::Array(elements));
    }
    for filter in filters {
        if !all.iter().any(|p| p.key == filter.base_view_key) {
            context.report.add(
                "Filtered views of views that weren’t imported were left out",
                Some(&filter.view.key),
            );
        }
    }
}

/// Gives diagrams that would share a name, such as two views of the same system's containers
/// named after it by Structurizr, their view's key after it: "Container View: Shop
/// (Payments)".
fn distinct_names(all: &mut [Planned]) {
    let mut count: HashMap<String, usize> = HashMap::new();
    for p in all.iter() {
        *count.entry(p.converted.name().to_lowercase()).or_default() += 1;
    }
    for view in all.iter_mut() {
        let name = view.converted.name().to_owned();
        if !view.key.is_empty() && count[&name.to_lowercase()] > 1 {
            let suffix = format!(" ({})", view.key);
            let room = limits::NAME.saturating_sub(suffix.chars().count());
            let named: String = name.chars().take(room).collect::<String>() + &suffix;
            view.converted.diagram.insert("name".into(), json!(named));
        }
    }
}

/// `name`, cut to a tag's or scene's length, and numbered when another has it, ignoring case.
fn unique_name(name: &str, taken: &[Value]) -> String {
    let cut = |text: &str, max: usize| text.trim().chars().take(max).collect::<String>();
    let used: HashSet<String> = taken
        .iter()
        .filter_map(|t| t.get("name").and_then(Value::as_str))
        .map(str::to_lowercase)
        .collect();
    let mut candidate = cut(name, limits::TAG_NAME);
    if candidate.is_empty() {
        candidate = "Filter".into();
    }
    let mut n = 2;
    while used.contains(&candidate.to_lowercase()) {
        let suffix = format!(" ({n})");
        candidate = cut(name, limits::TAG_NAME - suffix.chars().count()) + &suffix;
        n += 1;
    }
    candidate
}

fn has_documentation(workspace: &Workspace) -> bool {
    let some = |d: Option<&hiero_core::structurizr::workspace::Documentation>| {
        d.is_some_and(|d| {
            d.sections.as_ref().is_some_and(|s| !s.is_empty())
                || d.decisions.as_ref().is_some_and(|s| !s.is_empty())
        })
    };
    some(workspace.documentation.as_ref())
        || workspace
            .model
            .iter()
            .flat_map(|m| m.software_systems.iter().flatten())
            .any(|s| {
                some(s.documentation.as_ref())
                    || s.containers
                        .iter()
                        .flatten()
                        .any(|c| some(c.documentation.as_ref()))
            })
}

/// Ids made from each view's key and the workspace, the same each time it's imported, so
/// importing it again updates its diagrams.
pub fn stable_ids(workspace: &Workspace) -> impl FnMut(&str, &str) -> String + '_ {
    move |key, diagram_type| hiero_core::structurizr::ids::import_id(workspace, key, diagram_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_numbers_compare_by_their_numbers() {
        use std::cmp::Ordering::{Equal, Greater, Less};
        assert_eq!(compare_orders(Some("2"), Some("10")), Less);
        assert_eq!(compare_orders(Some("2.10"), Some("2.1")), Greater);
        assert_eq!(compare_orders(Some("2"), Some("2.1")), Less);
        assert_eq!(compare_orders(Some("a"), Some("b")), Equal);
        assert_eq!(compare_orders(None, Some("1")), Less);
    }

    #[test]
    fn tag_names_are_cut_and_numbered() {
        let taken = vec![json!({"name": "Back end"})];
        assert_eq!(unique_name("back END", &taken), "back END (2)");
        assert_eq!(unique_name("  ", &[]), "Filter");
        assert_eq!(unique_name(&"x".repeat(50), &[]).chars().count(), 40);
    }
}
