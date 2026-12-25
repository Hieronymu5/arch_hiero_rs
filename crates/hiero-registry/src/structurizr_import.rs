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

mod elements;
mod layout;
mod views;
mod workspace;

use elements::{
    boundary_id, boundary_look, boundary_of, c4_element, has_shape_size, is_built_in, is_deployed,
    is_drawable_icon, js_round, object, participant, size_of, snap, text,
};
use layout::{
    animation_tags, compare_orders, diagram_of, dynamic_view_to_c4, dynamic_view_to_sequence,
    generated_landscape, laid_out,
};
pub use views::model_view_diagram;
use views::{Offset, element_ids, is_async, ordered_steps, static_view_to_diagram};
pub use workspace::{stable_ids, workspace_to_diagrams};

#[cfg(test)]
mod tests {
    use super::workspace::unique_name;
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
