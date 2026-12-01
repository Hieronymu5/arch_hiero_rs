//! The C4 Model page: a whole Structurizr workspace, kept as the diagram's `workspace` field.
//! Its model shows as a tree on the left, and beside it, on tabs: the views drawn from the
//! model, where editing arranges them and adds to, changes, and deletes from the model, with
//! what's selected's properties and look beside the view; the properties of what's chosen in
//! the tree, to change; its Structurizr DSL and JSON, which can be replaced; its styles; and
//! the snapshots taken of it. What's done to the model as a whole, such as adding a person, is
//! on the toolbar. Follows the prototype's `c4-model-diagram.ts`.
//!
//! Every change is a new workspace, reported to the app as a change of the diagram's fields, so
//! it's saved, and undone, as any other diagram's changes are.

mod forms;
pub mod snapshots;
mod source;
mod styles;

pub use snapshots::SnapshotRow;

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
    relationship_between, view_key, view_name, views_for, with_all_shown_in_deployment,
};
use hiero_core::structurizr::model::{from_stored, to_stored};
use hiero_editor::editor::{Change, DiagramEditor, DiagramRequest, Editor};
use hiero_editor::theme::{choice_tab, page_button, palette, side_panel_icon};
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
    Snapshots,
}

impl Tab {
    const ALL: [Self; 6] = [
        Self::Views,
        Self::Properties,
        Self::Dsl,
        Self::Json,
        Self::Styles,
        Self::Snapshots,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Views => "Views",
            Self::Properties => "Properties",
            Self::Dsl => "DSL",
            Self::Json => "JSON",
            Self::Styles => "Styles",
            Self::Snapshots => "Snapshots",
        }
    }

    /// Whether the model's tree shows beside it.
    const fn has_tree(self) -> bool {
        matches!(self, Self::Views | Self::Properties)
    }

    const fn hint(self) -> &'static str {
        match self {
            Self::Views => "The views drawn from the model",
            Self::Properties => "The properties of what's chosen in the tree",
            Self::Dsl => "The model as Structurizr DSL",
            Self::Json => "The model as a Structurizr workspace.json",
            Self::Styles => "How the views are drawn: the workspace's styles",
            Self::Snapshots => "The diagrams taken from the model's views with Snapshot",
        }
    }
}

/// What shows beside a view being edited, for what's selected in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SideTab {
    Properties,
    Look,
}

/// When the views are drawn, for the diagrams they're drawn as: any fixed date will do.
const DRAWN_AT: &str = "2026-01-01T00:00:00.000Z";

const HELP: &str = "• A C4 model keeps a whole Structurizr workspace. Its model is the tree on the left: choose an element to see the views of it, or its properties; choose it again to see the whole model.\n• Views: each is drawn from the model, with everything at its level. Click a system or container that opens a view to see it. While editing, drag elements to arrange a view, add elements from the palette, draw relationships, and type names: each changes the model. What's selected shows its properties and its look beside the view. Deleting an element deletes it from the model; on a deployment view, deleting a relationship copied onto instances hides it there.\n• Properties: while editing, change what's chosen in the tree, add to it, or delete it; add people, systems, and environments from the toolbar.\n• DSL and JSON: the model as Structurizr writes it. While editing, type a workspace and Apply it, or upload one, to replace the model; where elements are in the views is kept.\n• Styles: how the views are drawn, by tag. Compact and the line thickness are in Settings, under Appearance.\n• Snapshots: the C4 diagrams Snapshot made of the model's views.";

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
    /// What shows beside a view being edited.
    side_tab: SideTab,
    /// The diagrams under the model, such as the snapshots taken of it.
    snapshots: Vec<SnapshotRow>,
    /// What the app is asked to do, such as open a snapshot.
    request: Option<DiagramRequest>,
    /// The model's diagram, whose views' zooms are kept.
    diagram_id: DiagramId,
    /// What the zoom of the view showing is kept as, once it's been restored or fitted.
    zoomed_view: Option<String>,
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
            side_tab: SideTab::Properties,
            snapshots: Vec::new(),
            request: None,
            diagram_id: diagram.meta.id.clone(),
            zoomed_view: None,
        };
        editor.canvas.set_viewing(true);
        // What's selected shows the model's properties, beside the canvas, not the C4 type's.
        editor.canvas.set_properties_panel(false);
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
        // Against the view drawn, as a view chosen is set before it's drawn.
        let changed_view = view.as_ref() != self.drawn.as_ref().map(|d| &d.choice);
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
        self.canvas
            .set_palette_offered(Some(palette_for(drawn.choice.kind)));
        // On a deployment view, what's dragged onto a node is deployed there.
        self.canvas
            .set_rehoming(drawn.choice.kind == ModelViewKind::Deployment);
        // Another view is drawn at its own zoom (see `keep_view_zoom`), from its start.
        if changed_view {
            self.canvas.show_from_start();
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
            ui.spacing_mut().item_spacing.x = 8.0;
            for tab in Tab::ALL {
                if tab == Tab::Snapshots && self.snapshots.is_empty() {
                    continue;
                }
                if choice_tab(ui, tab.label(), self.tab == tab)
                    .on_hover_text(tab.hint())
                    .clicked()
                {
                    self.tab = tab;
                }
            }
            // On Views, the views of what's chosen, after a bar.
            if self.tab == Tab::Views {
                self.view_tabs_ui(ui);
            }
            if let Some(notice) = &self.notice {
                ui.add_space(16.0);
                ui.label(RichText::new(notice).weak());
            }
        });
    }

    /// The views offered for what's chosen, each a tab, after a bar, in the row of the page's
    /// tabs.
    fn view_tabs_ui(&mut self, ui: &mut Ui) {
        let offered = self.offered();
        if offered.is_empty() {
            return;
        }
        ui.add_space(4.0);
        ui.add(egui::Separator::default().vertical().spacing(8.0));
        ui.add_space(4.0);
        let mut chosen = None;
        for choice in &offered {
            let label = match choice.kind {
                ModelViewKind::Deployment => format!(
                    "Deployment: {}",
                    choice.environment.as_deref().unwrap_or("")
                ),
                kind => kind.label().to_owned(),
            };
            let name = view_name(&self.workspace, choice);
            if choice_tab(ui, &label, self.view.as_ref() == Some(choice))
                .on_hover_text(name)
                .clicked()
            {
                chosen = Some(choice.clone());
            }
        }
        if let Some(choice) = chosen {
            self.view = Some(choice);
            self.redraw();
        }
    }

    fn tree_ui(&mut self, ui: &mut Ui) {
        let model = model_tree(&self.workspace);
        let deployment = deployment_tree(&self.workspace);
        let mut chose: Option<String> = None;
        let mut toggled: Option<String> = None;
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
        // Choosing what's chosen again chooses the whole model.
        if let Some(id) = chose {
            let next = (self.selected.as_ref() != Some(&id)).then_some(id);
            self.choose(next);
        }
    }

    fn tree_node(
        &self,
        ui: &mut Ui,
        node: &ModelTreeNode,
        depth: usize,
        chose: &mut Option<String>,
        toggled: &mut Option<String>,
    ) {
        let expanded = self.expanded.contains(&node.id);
        let colors = palette(ui);
        ui.horizontal(|ui| {
            // As the diagram list's tree: each level indented, a boxed + or − that shows or
            // hides what an element holds, and a boxed − beside one that holds nothing.
            ui.add_space(depth as f32 * crate::pages::TREE_INDENT);
            if node.children.is_empty() {
                crate::pages::leaf_marker(ui);
            } else {
                let hint = if expanded {
                    format!("Hide what {} holds", node.name)
                } else {
                    format!("Show what {} holds", node.name)
                };
                if crate::pages::tree_toggle(ui, expanded, &hint).clicked() {
                    *toggled = Some(node.id.clone());
                }
            }
            let kind = match node.kind {
                TreeKind::Element(t) => type_label(t),
                TreeKind::Environment => "Deployment Environment",
            };
            // Chosen, its name is bold in the accent, as the Settings page's tabs are.
            let selected = self.selected.as_deref() == Some(node.id.as_str());
            let name = if selected {
                RichText::new(&node.name)
                    .color(colors.accent)
                    .font(hiero_editor::fonts::bold(15.0))
            } else {
                RichText::new(&node.name).color(colors.text)
            };
            let response = ui
                .add(egui::Label::new(name).sense(egui::Sense::click()))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::TreeItem, true, selected, &node.name)
            });
            let mut hint = kind.to_owned();
            if let Some(t) = &node.technology {
                hint.push_str(&format!(" · {t}"));
            }
            if let Some(d) = &node.description {
                hint.push('\n');
                hint.push_str(d);
            }
            if response.on_hover_text(hint).clicked() {
                *chose = Some(node.id.clone());
            }
            ui.label(RichText::new(kind).weak().small());
        });
        if expanded {
            for child in &node.children {
                self.tree_node(ui, child, depth + 1, chose, toggled);
            }
        }
    }

    /// What's selected in the view being edited, as the model has it.
    fn selected_in_view(&self) -> Option<Selected> {
        let drawn = self.drawn.as_ref()?;
        if let Some(element) = self.canvas.selected_element() {
            return drawn
                .model_id(&element.0)
                .map(|id| Selected::Element(id.to_owned()));
        }
        let arrow = self.canvas.selected_arrow()?;
        let shown = arrow.0.strip_prefix("r-")?;
        relationship_between(&self.workspace, shown).map(Selected::Relationship)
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
        self.keep_view_zoom(ui.ctx());
        // Editing, what's selected in the view shows its properties and look beside it.
        let side = !self.viewing && self.selected_in_view().is_some();
        let salt = self.salt;
        let rect = ui.available_rect_before_wrap();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect);
            if side {
                egui::Panel::right(salt.with("selected"))
                    .resizable(true)
                    .default_size(300.0)
                    .size_range(240.0..=480.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .show(ui, |ui| self.side_ui(ui));
                    });
            }
            egui::CentralPanel::no_frame().show(ui, |ui| self.canvas.ui(ui));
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
        if edit.added.is_some() {
            self.side_tab = SideTab::Properties;
        }
        if edit.workspace == self.workspace {
            // Nothing the model holds changed: the view goes back to how the model draws it.
            self.redraw();
        } else {
            self.commit(edit.workspace, None);
        }
        // What was added is selected in the view, as it's drawn now.
        if let Some(added) = edit.added
            && let Some(shown) = self.drawn.as_ref().and_then(|d| d.element_of(&added))
        {
            let shown = ElementId(shown.to_owned());
            self.canvas.select_element(&shown);
        }
    }

    /// Each view keeps a zoom of its own, between runs: a view shown is drawn at the zoom it was
    /// last drawn at, from its top-left corner, or, the first time, as large as shows as much
    /// of it as can be, from 50% to 100%; and the zoom it's drawn at is kept as it changes.
    fn keep_view_zoom(&mut self, ctx: &egui::Context) {
        let Some(choice) = self.drawn.as_ref().map(|d| d.choice.clone()) else {
            return;
        };
        let kept = crate::zoom_memory::view_key(&self.diagram_id, &view_key(&choice));
        if self.zoomed_view.as_ref() == Some(&kept) {
            if let Some(percent) = self.canvas.zoom_to_remember() {
                crate::zoom_memory::remember_as(ctx, &kept, percent);
            }
            return;
        }
        match crate::zoom_memory::remembered_as(ctx, &kept) {
            Some(percent) => {
                self.canvas.set_zoom_percent(percent);
                self.canvas.show_from_start();
            }
            None => self.canvas.fit_on_next_draw(),
        }
        self.zoomed_view = Some(kept);
    }

    /// Beside a view being edited, what's selected in it: an element's properties and look, on
    /// two tabs, or a relationship's properties.
    fn side_ui(&mut self, ui: &mut Ui) {
        let Some(selected) = self.selected_in_view() else {
            return;
        };
        hiero_editor::theme::form_style(ui);
        let edit = match selected {
            Selected::Relationship(id) => {
                hiero_editor::widgets::panel_title(ui, "Relationship");
                self.relationship_form(ui, &id)
            }
            Selected::Element(id) => {
                // An instance has no look of its own: what it's an instance of has.
                let instance = index_model(&self.workspace)
                    .element(&id)
                    .is_some_and(|e| is_instance(e.model_type));
                if !instance {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (tab, label) in
                            [(SideTab::Properties, "Properties"), (SideTab::Look, "Look")]
                        {
                            if choice_tab(ui, label, self.side_tab == tab).clicked() {
                                self.side_tab = tab;
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
                if !instance && self.side_tab == SideTab::Look {
                    self.look_form(ui, &id)
                } else {
                    self.element_form(ui, &id)
                }
            }
        };
        // Beside the view, what's chosen in the tree, and the view, stay as they are.
        if let Some(mut edit) = edit {
            edit.choose = None;
            self.apply_edit(edit);
        }
        self.take_chosen_relationship(ui.ctx());
    }

    /// While editing, what the toolbar offers for the tab showing: on the Properties, adding
    /// to the model's top; on a deployment view, showing what's hidden from it; on the DSL and
    /// JSON, applying, undoing, and uploading; and on the Styles, loading the default ones.
    fn model_toolbar(&mut self, ui: &mut Ui) {
        if self.viewing {
            return;
        }
        match self.tab {
            Tab::Views => self.hidden_toolbar(ui),
            Tab::Properties => self.adds_toolbar(ui),
            Tab::Dsl | Tab::Json => self.source_toolbar(ui),
            Tab::Styles => self.styles_toolbar(ui),
            Tab::Snapshots => {}
        }
    }

    /// A deployment view with what's hidden from it: a way to show it again.
    fn hidden_toolbar(&mut self, ui: &mut Ui) {
        let Some(environment) = self
            .view
            .as_ref()
            .filter(|v| v.kind == ModelViewKind::Deployment)
            .and_then(|v| v.environment.clone())
        else {
            return;
        };
        let (elements, relationships) = hidden_in_deployment(&self.workspace, &environment);
        let hidden = elements.len() + relationships.len();
        if hidden > 0
            && page_button(ui, &format!("Show Hidden ({hidden})"), false)
                .on_hover_text(
                    "Show the elements and relationships hidden from this deployment view",
                )
                .clicked()
        {
            let next = with_all_shown_in_deployment(&self.workspace, &environment);
            self.commit(next, None);
        }
    }
}

/// How big the button that hides and shows the tree is, square.
const TOGGLE: f32 = 26.0;

/// The button at `at`, in the tree's top-right corner, that hides it, or, when it's `hidden`,
/// shows it again: an icon, muted until it's pointed at.
fn tree_toggle(ui: &mut Ui, at: egui::Rect, hidden: bool) {
    let name = if hidden {
        "Show the model tree"
    } else {
        "Hide the model tree"
    };
    let response = ui
        .interact(
            at,
            Id::unique(("hiero-app.c4-model.tree-toggle", hidden)),
            egui::Sense::click(),
        )
        .on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let colors = palette(ui);
    let color = if response.hovered() {
        colors.accent
    } else {
        colors.text_muted
    };
    if response.hovered() {
        ui.painter().rect_filled(
            at,
            egui::CornerRadius::same(4),
            colors.accent.gamma_multiply(0.12),
        );
    }
    side_panel_icon(ui.painter(), at.center(), color);
    if response.clicked() {
        set_tree_hidden(ui.ctx(), !hidden);
    }
}

/// Where whether the model's tree is hidden while editing is kept, between runs.
fn tree_hidden_key() -> Id {
    Id::unique("hiero-app.c4-model.tree-hidden")
}

/// Whether the model's tree is hidden while editing, as it was last left.
fn tree_hidden(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.get_persisted(tree_hidden_key()))
        .unwrap_or(false)
}

fn set_tree_hidden(ctx: &egui::Context, hidden: bool) {
    ctx.data_mut(|d| d.insert_persisted(tree_hidden_key(), hidden));
    // The tree is drawn before the click is handled: shown, or hidden, on the next frame.
    ctx.request_repaint();
}

/// What's selected in a view, as the model has it.
enum Selected {
    Element(String),
    Relationship(String),
}

/// The palette a view offers, by place in the C4 type's palette, each with the label it's
/// shown with, if not its own: on the context, people, software systems, and elements; on a
/// container view, containers, in its system; on a component view, components; and on a
/// deployment view, deployment and infrastructure nodes, and instances, drawn as containers
/// are. A container's kind, such as a database, is a tag, given on its Look.
fn palette_for(kind: ModelViewKind) -> Vec<(usize, Option<&'static str>)> {
    use hiero_c4::model::{C4Kind, PALETTE};
    let first = |kind: C4Kind, label: &str| {
        PALETTE
            .iter()
            .position(|k| k.kind == kind && k.entry_label() == label)
    };
    let entries: Vec<(Option<usize>, Option<&'static str>)> = match kind {
        ModelViewKind::Context => vec![
            (first(C4Kind::Person, "Person"), None),
            (first(C4Kind::System, "System"), Some("Software System")),
            (first(C4Kind::Element, "Element"), None),
        ],
        ModelViewKind::Container => vec![(first(C4Kind::Container, "Container"), None)],
        ModelViewKind::Component => vec![(first(C4Kind::Component, "Component"), None)],
        ModelViewKind::Deployment => vec![
            (first(C4Kind::Boundary, "Deployment Node"), None),
            (
                first(C4Kind::InfrastructureNode, "Infrastructure Node"),
                None,
            ),
            (first(C4Kind::Container, "Container"), Some("Instance")),
        ],
    };
    entries
        .into_iter()
        .filter_map(|(index, label)| Some((index?, label)))
        .collect()
}

/// Whether `t` is an instance, which is shown as what it's an instance of.
pub(crate) const fn is_instance(t: ModelType) -> bool {
    matches!(
        t,
        ModelType::SoftwareSystemInstance | ModelType::ContainerInstance
    )
}

impl ModelEditor {
    /// What the page shows: which tab, what's chosen in the tree and how it's expanded, the
    /// view, and what's beside it; for noticing a change made while drawing it.
    fn shown_state(
        &self,
    ) -> (
        Tab,
        Option<String>,
        Option<String>,
        Option<ModelViewChoice>,
        SideTab,
        usize,
        u64,
    ) {
        (
            self.tab,
            self.selected.clone(),
            self.selected_relationship.clone(),
            self.view.clone(),
            self.side_tab,
            self.expanded.len(),
            self.generation,
        )
    }

    /// The page: the help, if it's showing, the tabs, then the tree and what's beside it.
    fn page_ui(&mut self, ui: &mut Ui) {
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
        if self.tab == Tab::Snapshots && self.snapshots.is_empty() {
            self.tab = Tab::Views;
        }
        ui.add_space(6.0);
        self.tabs_ui(ui);
        ui.add_space(6.0);
        // Under the tabs, a line from edge to edge, as under the toolbar, over the tree and
        // what's beside it.
        if self.tab.has_tree() {
            let y = ui.cursor().top();
            ui.painter().hline(
                ui.max_rect().x_range(),
                y,
                ui.visuals().widgets.noninteractive.bg_stroke,
            );
            ui.add_space(1.0);
        }
        let tree_frame = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin {
            left: inset,
            right: 8,
            top: 4,
            bottom: 4,
        });
        // While editing, the tree can be hidden, to give the view or form the room, by the
        // button in its top-right corner; hidden, a strip with the button is left.
        let hidden = !self.viewing && tree_hidden(ui.ctx());
        if self.tab.has_tree() && !hidden {
            egui::Panel::left(self.salt.with("tree"))
                .frame(tree_frame)
                .resizable(true)
                .default_size(260.0)
                .size_range(180.0..=480.0)
                .show(ui, |ui| {
                    let corner = ui.max_rect();
                    egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| self.tree_ui(ui));
                    if !self.viewing {
                        let at = egui::Rect::from_min_size(
                            egui::pos2(corner.right() - TOGGLE, corner.top()),
                            egui::vec2(TOGGLE, TOGGLE),
                        );
                        tree_toggle(ui, at, false);
                    }
                });
        } else if self.tab.has_tree() {
            egui::Panel::left(self.salt.with("tree-hidden"))
                .frame(
                    egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin {
                        left: inset,
                        right: 4,
                        top: 4,
                        bottom: 4,
                    }),
                )
                .resizable(false)
                .exact_size(f32::from(inset) + 4.0 + TOGGLE)
                .show(ui, |ui| {
                    let corner = ui.max_rect();
                    let at = egui::Rect::from_min_size(
                        egui::pos2(corner.right() - TOGGLE, corner.top()),
                        egui::vec2(TOGGLE, TOGGLE),
                    );
                    tree_toggle(ui, at, true);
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
                        top: 0,
                        bottom: 8,
                    })
                    .show(ui, |ui| self.source_ui(ui));
            }
            Tab::Snapshots => {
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
                            .show(ui, |ui| self.snapshots_ui(ui));
                    });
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
}

impl DiagramEditor for ModelEditor {
    fn ui(&mut self, ui: &mut Ui) {
        // What's shown is drawn before a click on it is handled, such as choosing in the tree,
        // so a change waits for the next frame, which comes only when the pointer moves:
        // another is asked for.
        let before = self.shown_state();
        self.page_ui(ui);
        if self.shown_state() != before {
            ui.ctx().request_repaint();
        }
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
        self.side_tab = SideTab::Properties;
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

    /// Each view is fitted, or drawn at its own zoom, as it's shown (see `keep_view_zoom`).
    fn fit_when_first_viewed(&mut self) {}

    fn keeps_own_zoom(&self) -> bool {
        true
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
        self.request.take()
    }

    fn toolbar_ui(&mut self, ui: &mut Ui) {
        self.model_toolbar(ui);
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
