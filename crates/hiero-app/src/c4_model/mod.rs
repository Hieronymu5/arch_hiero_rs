//! The C4 Model page: a whole Structurizr workspace, kept as the diagram's `workspace` field.
//! Its model shows as a tree on the left, and beside it, on tabs: the views drawn from the
//! model, where editing arranges them and adds to, changes, and deletes from the model; the
//! properties of what's chosen in the tree, to change; its Structurizr DSL and JSON, which can
//! be replaced; and its styles. Follows the prototype's `c4-model-diagram.ts`.
//!
//! Every change is a new workspace, reported to the app as a change of the diagram's fields, so
//! it's saved, and undone, as any other diagram's changes are.

mod forms;
mod source;
mod styles;

use std::collections::{BTreeMap, BTreeSet};

use egui::{Id, RichText, Ui};
use hiero_c4::C4;
use hiero_core::geometry::{DEFAULT_CANVAS, Size};
use hiero_core::model::{DiagramId, ElementId, LineWeight};
use hiero_core::scene::Scene;
use hiero_core::stored::{ContentError, StoredContent};
use hiero_core::structurizr::Workspace;
use hiero_core::structurizr::index::{ModelType, index_model};
use hiero_core::structurizr::model::WORKSPACE_FIELD;
use hiero_core::structurizr::model::edits::type_label;
use hiero_core::structurizr::model::views::{
    ModelTreeNode, ModelViewChoice, ModelViewKind, TreeKind, choice_of_key, deployment_tree,
    deployment_views_for, environment_of_id, hidden_in_deployment, is_deployment_type, model_tree,
    views_for, with_all_shown_in_deployment,
};
use hiero_core::structurizr::model::{from_stored, to_stored};
use hiero_editor::editor::{Change, DiagramEditor, DiagramRequest, Editor};
use hiero_editor::theme::{page_button, palette};
use hiero_registry::c4_model::{DrawnModelView, apply_view_edit, model_view};
use serde_json::Value;

/// What shows beside the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Views,
    Properties,
    Dsl,
    Json,
    Styles,
}

impl Tab {
    const ALL: [Self; 5] = [
        Self::Views,
        Self::Properties,
        Self::Dsl,
        Self::Json,
        Self::Styles,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Views => "Views",
            Self::Properties => "Properties",
            Self::Dsl => "DSL",
            Self::Json => "JSON",
            Self::Styles => "Styles",
        }
    }

    const fn hint(self) -> &'static str {
        match self {
            Self::Views => "The views drawn from the model",
            Self::Properties => "The properties of what's chosen in the tree",
            Self::Dsl => "The model as Structurizr DSL",
            Self::Json => "The model as a Structurizr workspace.json",
            Self::Styles => "How the views are drawn: the workspace's styles",
        }
    }
}

/// When the views are drawn, for the diagrams they're drawn as: any fixed date will do.
const DRAWN_AT: &str = "2026-01-01T00:00:00.000Z";

const HELP: &str = "• A C4 model keeps a whole Structurizr workspace. Its model is the tree on the left: choose an element to see the views of it, or its properties.\n• Views: each is drawn from the model, with everything at its level. Click a system or container that opens a view to see it. While editing, drag elements to arrange a view, add elements from the palette, draw relationships, and type names: each changes the model. Deleting an element deletes it from the model; on a deployment view, deleting a relationship copied onto instances hides it there.\n• Properties: while editing, change what's chosen in the tree, add to it, or delete it.\n• DSL and JSON: the model as Structurizr writes it. While editing, type or open a workspace and Apply it to replace the model; where elements are in the views is kept.\n• Styles: how the views are drawn, by tag, and whether they're compact.";

/// A C4 model's page, as the app's editor of it.
pub struct ModelEditor {
    workspace: Workspace,
    /// The diagram's name and description, which the workspace's DSL takes when it has none.
    name: String,
    description: Option<String>,
    viewing: bool,
    tab: Tab,
    /// What's chosen in the tree: an element of the model, by id, or an environment (see
    /// `environment_id`). Nothing chooses the whole model.
    selected: Option<String>,
    /// The relationship chosen in the properties, by id.
    selected_relationship: Option<String>,
    /// The view showing.
    view: Option<ModelViewChoice>,
    drawn: Option<DrawnModelView>,
    canvas: Editor<C4>,
    outbox: Vec<Change>,
    notice: Option<String>,
    help: bool,
    announcement: String,
    salt: Id,
    /// The tree's entries showing what they hold.
    expanded: BTreeSet<String>,
    /// Counts the times the workspace was put back from outside, so the forms read it again.
    generation: u64,
    source: source::SourceState,
}

impl ModelEditor {
    pub fn new(diagram: &hiero_core::stored::StoredDiagram) -> Self {
        let salt = Id::unique(("c4-model", diagram.meta.id.as_str()));
        let canvas = Editor::<C4>::from_stored(
            &StoredContent::default(),
            &BTreeMap::new(),
            salt.with("canvas"),
        )
        .expect("an empty diagram opens");
        let mut editor = Self {
            workspace: from_stored(diagram.fields.get(WORKSPACE_FIELD)),
            name: diagram.meta.name.clone(),
            description: diagram.meta.description.clone(),
            viewing: true,
            tab: Tab::Views,
            selected: None,
            selected_relationship: None,
            view: None,
            drawn: None,
            canvas,
            outbox: Vec::new(),
            notice: None,
            help: false,
            announcement: String::new(),
            salt,
            expanded: BTreeSet::new(),
            generation: 0,
            source: source::SourceState::default(),
        };
        editor.canvas.set_viewing(true);
        editor.redraw();
        editor
    }

    fn fields_now(&self) -> BTreeMap<String, Value> {
        let mut fields = BTreeMap::new();
        if self.workspace != Workspace::default() {
            fields.insert(WORKSPACE_FIELD.to_owned(), to_stored(&self.workspace));
        }
        fields
    }

    /// Makes `next` the model, as a change that can be undone. Changes with the same `group` in
    /// a row are undone together, such as typing in a field.
    fn commit(&mut self, next: Workspace, group: Option<String>) {
        if next == self.workspace {
            return;
        }
        let before = self.fields_now();
        self.outbox.push(Change {
            before: StoredContent::default(),
            group,
            fields: Some(before),
        });
        self.workspace = next;
        self.redraw();
    }

    /// The views offered for what's chosen: an environment's, or what's deployed's, its
    /// deployment view; otherwise the context, and the container and component views of it;
    /// and with nothing chosen, each environment's too.
    fn offered(&self) -> Vec<ModelViewChoice> {
        let selected = self.selected.as_deref();
        let index = index_model(&self.workspace);
        let deployed = selected.is_some_and(|id| {
            environment_of_id(id).is_some()
                || index
                    .element(id)
                    .is_some_and(|e| is_deployment_type(e.model_type))
        });
        if deployed {
            return deployment_views_for(&self.workspace, selected);
        }
        let mut views = views_for(&self.workspace, selected);
        if selected.is_none() {
            views.extend(deployment_views_for(&self.workspace, None));
        }
        views
    }

    /// Draws the view showing from the model again: the one chosen, while it's still offered,
    /// else the most detailed one offered.
    fn redraw(&mut self) {
        let offered = self.offered();
        let view = self
            .view
            .clone()
            .filter(|v| offered.contains(v) || model_view(&self.workspace, v, DRAWN_AT).is_some())
            .or_else(|| offered.last().cloned());
        let changed_view = view != self.view;
        self.view = view;
        self.drawn = self
            .view
            .as_ref()
            .and_then(|v| model_view(&self.workspace, v, DRAWN_AT));
        let Some(drawn) = &self.drawn else {
            let _ = self.canvas.replace_content(&StoredContent::default());
            return;
        };
        let diagram = &drawn.diagram;
        let _ = self.canvas.replace_content(&diagram.content);
        self.canvas.set_settings(diagram.settings());
        self.canvas.set_line_weight(diagram.line_weight());
        self.canvas.set_canvas(diagram.canvas());
        let names: BTreeMap<DiagramId, String> = drawn
            .opens
            .iter()
            .map(|(key, _, name)| (DiagramId(key.clone()), name.clone()))
            .collect();
        self.canvas.set_diagram_names(names);
        if changed_view && self.viewing {
            self.canvas.fit_when_first_viewed();
        }
    }

    /// Shows `choice`, with what it's of chosen in the tree.
    fn show_view(&mut self, choice: ModelViewChoice) {
        if let Some(scope) = &choice.scope_id {
            self.selected = Some(scope.clone());
            self.expand_to(scope);
        }
        self.view = Some(choice);
        self.redraw();
    }

    /// Expands the tree down to `id`.
    fn expand_to(&mut self, id: &str) {
        let index = index_model(&self.workspace);
        let mut at = index.element(id).and_then(|e| e.parent_id.clone());
        while let Some(parent) = at {
            at = index.element(&parent).and_then(|e| e.parent_id.clone());
            self.expanded.insert(parent);
        }
    }

    fn choose(&mut self, id: Option<String>) {
        if id != self.selected {
            self.selected = id;
            self.selected_relationship = None;
            self.view = None;
            self.redraw();
        }
    }

    // The page.

    fn tabs_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add_space(f32::from(hiero_editor::theme::CONTENT_INSET) + 8.0);
            for tab in Tab::ALL {
                if ui
                    .selectable_label(self.tab == tab, tab.label())
                    .on_hover_text(tab.hint())
                    .clicked()
                {
                    self.tab = tab;
                }
            }
            if let Some(notice) = &self.notice {
                ui.add_space(16.0);
                ui.label(RichText::new(notice).weak());
            }
        });
    }

    fn tree_ui(&mut self, ui: &mut Ui) {
        let model = model_tree(&self.workspace);
        let deployment = deployment_tree(&self.workspace);
        let mut chose: Option<Option<String>> = None;
        let mut toggled: Option<String> = None;
        if ui
            .selectable_label(self.selected.is_none(), RichText::new("Model").strong())
            .on_hover_text("The whole model: its context, and each environment's deployment")
            .clicked()
        {
            chose = Some(None);
        }
        if model.is_empty() && deployment.is_empty() {
            ui.label(
                RichText::new(if self.viewing {
                    "The model is empty. Choose DSL to paste a workspace’s Structurizr DSL, or Edit to add to it."
                } else {
                    "The model is empty: add a person or a software system to start it."
                })
                .weak(),
            );
        }
        for node in model.iter().chain(&deployment) {
            self.tree_node(ui, node, 0, &mut chose, &mut toggled);
        }
        if let Some(id) = toggled
            && !self.expanded.remove(&id)
        {
            self.expanded.insert(id);
        }
        if let Some(id) = chose {
            self.choose(id);
        }
    }

    fn tree_node(
        &self,
        ui: &mut Ui,
        node: &ModelTreeNode,
        depth: usize,
        chose: &mut Option<Option<String>>,
        toggled: &mut Option<String>,
    ) {
        let expanded = self.expanded.contains(&node.id);
        ui.horizontal(|ui| {
            ui.add_space(depth as f32 * 16.0);
            if node.children.is_empty() {
                ui.add_space(18.0);
            } else {
                let sign = if expanded { "−" } else { "+" };
                let hint = if expanded {
                    format!("Hide what {} holds", node.name)
                } else {
                    format!("Show what {} holds", node.name)
                };
                if ui.small_button(sign).on_hover_text(hint).clicked() {
                    *toggled = Some(node.id.clone());
                }
            }
            let kind = match node.kind {
                TreeKind::Element(t) => type_label(t),
                TreeKind::Environment => "Deployment Environment",
            };
            let selected = self.selected.as_deref() == Some(node.id.as_str());
            let response = ui.selectable_label(selected, &node.name);
            let mut hint = kind.to_owned();
            if let Some(t) = &node.technology {
                hint.push_str(&format!(" · {t}"));
            }
            if let Some(d) = &node.description {
                hint.push('\n');
                hint.push_str(d);
            }
            if response.on_hover_text(hint).clicked() {
                *chose = Some(Some(node.id.clone()));
            }
            ui.label(RichText::new(kind).weak().small());
        });
        if expanded {
            for child in &node.children {
                self.tree_node(ui, child, depth + 1, chose, toggled);
            }
        }
    }

    fn views_ui(&mut self, ui: &mut Ui) {
        let offered = self.offered();
        if offered.is_empty() {
            ui.add_space(12.0);
            ui.label(
                RichText::new(
                    "There's nothing to draw yet: add a person or a software system to the model.",
                )
                .weak(),
            );
            return;
        }
        let mut chosen = None;
        let mut show_hidden = None;
        ui.horizontal(|ui| {
            for choice in &offered {
                let label = match choice.kind {
                    ModelViewKind::Deployment => format!(
                        "Deployment: {}",
                        choice.environment.as_deref().unwrap_or("")
                    ),
                    kind => kind.label().to_owned(),
                };
                let name =
                    hiero_core::structurizr::model::views::view_name(&self.workspace, choice);
                if ui
                    .selectable_label(self.view.as_ref() == Some(choice), label)
                    .on_hover_text(name)
                    .clicked()
                {
                    chosen = Some(choice.clone());
                }
            }
            // A deployment view with what's hidden from it, to show again while editing.
            if !self.viewing
                && let Some(view) = &self.view
                && view.kind == ModelViewKind::Deployment
                && let Some(environment) = &view.environment
            {
                let (elements, relationships) = hidden_in_deployment(&self.workspace, environment);
                let hidden = elements.len() + relationships.len();
                if hidden > 0
                    && page_button(ui, &format!("Show Hidden ({hidden})"), false)
                        .on_hover_text(
                            "Show the elements and relationships hidden from this deployment view",
                        )
                        .clicked()
                {
                    show_hidden = Some(environment.clone());
                }
            }
        });
        if let Some(choice) = chosen {
            self.view = Some(choice);
            self.redraw();
        }
        if let Some(environment) = show_hidden {
            let next = with_all_shown_in_deployment(&self.workspace, &environment);
            self.commit(next, None);
        }
        ui.add_space(4.0);
        self.canvas.set_viewing(self.viewing);
        let rect = ui.available_rect_before_wrap();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect);
            self.canvas.ui(ui);
        });
        // A system or container clicked opens its view.
        if let Some(DiagramRequest::Open { diagram, .. }) = self.canvas.take_request()
            && let Some(choice) = choice_of_key(&diagram.0)
        {
            self.show_view(choice);
        }
        if let Some(notice) = self.canvas.take_notice() {
            self.notice = Some(notice);
        }
        let changes = self.canvas.take_changes();
        if changes.is_empty() || self.viewing {
            return;
        }
        let Some(drawn) = self.drawn.clone() else {
            return;
        };
        let mut after = drawn.diagram.clone();
        after.content = self.canvas.content();
        let edit = apply_view_edit(&self.workspace, &drawn, &after);
        self.notice = edit.notices.last().cloned();
        if let Some(added) = edit.added {
            self.selected = Some(added);
        }
        if edit.workspace == self.workspace {
            // Nothing the model holds changed: the view goes back to how the model draws it.
            self.redraw();
        } else {
            self.commit(edit.workspace, None);
        }
    }
}

/// Whether `t` is an instance, which is shown as what it's an instance of.
pub(crate) const fn is_instance(t: ModelType) -> bool {
    matches!(
        t,
        ModelType::SoftwareSystemInstance | ModelType::ContainerInstance
    )
}

impl DiagramEditor for ModelEditor {
    fn ui(&mut self, ui: &mut Ui) {
        let inset = hiero_editor::theme::CONTENT_INSET + 8;
        if self.help {
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: inset,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(HELP);
                    });
                });
        }
        ui.add_space(4.0);
        self.tabs_ui(ui);
        ui.add_space(2.0);
        let tree_frame = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin {
            left: inset,
            right: 8,
            top: 4,
            bottom: 4,
        });
        let wide = matches!(self.tab, Tab::Dsl | Tab::Json | Tab::Styles);
        if !wide {
            egui::Panel::left(self.salt.with("tree"))
                .frame(tree_frame)
                .resizable(true)
                .default_size(260.0)
                .size_range(180.0..=480.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| self.tree_ui(ui));
                });
        }
        egui::CentralPanel::no_frame().show(ui, |ui| match self.tab {
            Tab::Views => self.views_ui(ui),
            Tab::Properties => {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .show(ui, |ui| self.properties_ui(ui));
                    });
            }
            Tab::Dsl | Tab::Json => {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: inset,
                        right: 16,
                        top: 8,
                        bottom: 8,
                    })
                    .show(ui, |ui| self.source_ui(ui));
            }
            Tab::Styles => {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: inset,
                        right: 16,
                        top: 8,
                        bottom: 8,
                    })
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .show(ui, |ui| self.styles_ui(ui));
                    });
            }
        });
        let _ = palette(ui);
    }

    fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.outbox)
    }

    fn content(&self) -> StoredContent {
        StoredContent::default()
    }

    fn replace_content(&mut self, _: &StoredContent) -> Result<(), ContentError> {
        Ok(())
    }

    fn set_colors(&mut self, _: &BTreeMap<String, String>) {}

    fn set_line_weight(&mut self, _: LineWeight) {}

    fn set_canvas(&mut self, _: Size) {}

    fn set_settings(&mut self, _: hiero_core::engine::DiagramSettings) {}

    fn min_canvas(&self) -> Size {
        DEFAULT_CANVAS
    }

    fn scene(&self) -> Scene {
        self.canvas.scene()
    }

    fn has_content(&self) -> bool {
        self.drawn.is_some()
    }

    fn show_help(&mut self) -> &mut bool {
        &mut self.help
    }

    fn viewing(&self) -> bool {
        self.viewing
    }

    fn set_viewing(&mut self, viewing: bool) {
        self.viewing = viewing;
        self.canvas.set_viewing(viewing);
        self.notice = None;
        self.source.clear();
    }

    fn set_legend_version(&mut self, version: &str) {
        self.canvas.set_legend_version(version);
    }

    fn set_tags(
        &mut self,
        _: &[hiero_core::tags::DiagramTag],
        _: &[hiero_core::tags::DiagramScene],
    ) {
    }

    fn zoom_by(&mut self, steps: i32) {
        self.canvas.zoom_by(steps);
    }

    fn reset_zoom(&mut self) {
        self.canvas.reset_zoom();
    }

    fn set_zoom_percent(&mut self, percent: u32) {
        self.canvas.set_zoom_percent(percent);
    }

    fn tag_names(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn applying_tag(&self) -> Option<String> {
        None
    }

    fn apply_tag(&mut self, _: Option<&str>) {}

    fn zoom_percent(&self) -> u32 {
        self.canvas.zoom_percent()
    }

    fn zoom_to_remember(&self) -> Option<u32> {
        self.canvas.zoom_to_remember()
    }

    fn fit_when_first_viewed(&mut self) {
        self.canvas.fit_when_first_viewed();
    }

    fn can_zoom(&self) -> (bool, bool) {
        if self.tab == Tab::Views {
            self.canvas.can_zoom()
        } else {
            (false, false)
        }
    }

    fn announcement(&self) -> &str {
        &self.announcement
    }

    fn set_announcement(&mut self, text: String) {
        self.announcement = text;
    }

    fn take_notice(&mut self) -> Option<String> {
        None
    }

    fn set_diagram_names(&mut self, _: BTreeMap<DiagramId, String>) {}

    fn take_request(&mut self) -> Option<DiagramRequest> {
        None
    }

    fn link_diagram(&mut self, _: &ElementId, _: Option<DiagramId>) -> bool {
        false
    }

    fn select_by_label(&mut self, label: &str) {
        let index = index_model(&self.workspace);
        if let Some(entry) = index.elements().iter().find(|e| e.name == label) {
            let id = entry.id.clone();
            self.expand_to(&id);
            self.choose(Some(id));
        }
    }

    fn can_lay_out(&self) -> bool {
        !self.viewing && self.tab == Tab::Views && self.drawn.is_some()
    }

    fn lay_out_again(&mut self) {
        self.canvas.lay_out_again();
    }

    fn fields(&self) -> Option<BTreeMap<String, Value>> {
        Some(self.fields_now())
    }

    fn set_fields(&mut self, fields: &BTreeMap<String, Value>) {
        let next = from_stored(fields.get(WORKSPACE_FIELD));
        if next != self.workspace {
            self.workspace = next;
            self.generation += 1;
            self.source.clear();
            self.redraw();
        }
    }

    fn set_meta(&mut self, name: &str, description: Option<&str>) {
        self.name = name.to_owned();
        self.description = description.map(str::to_owned);
    }

    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

impl ModelEditor {
    /// The view showing, drawn, if there's one.
    pub fn drawn(&self) -> Option<&DrawnModelView> {
        self.drawn.as_ref()
    }

    /// The workspace as its DSL and JSON are written: named after the C4 model when it has no
    /// name of its own.
    pub fn source_workspace(&self) -> Workspace {
        hiero_registry::c4_model::source_workspace(
            &self.workspace,
            &self.name,
            self.description.as_deref(),
        )
    }

    /// Shows the tab labelled `label`, such as "DSL", for checking the page.
    pub fn show_tab_named(&mut self, label: &str) {
        if let Some(tab) = Tab::ALL
            .into_iter()
            .find(|t| t.label().eq_ignore_ascii_case(label))
        {
            self.tab = tab;
        }
    }
}
