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
pub(crate) mod source;
mod styles;

pub use snapshots::SnapshotRow;

use std::collections::{BTreeMap, BTreeSet};

use egui::{Id, RichText, Ui};
use hiero_c4::C4;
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
use hiero_editor::formatting::{Format, Formatting};
use hiero_editor::theme::{bar_tab, page_button, palette};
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

    /// Whether the model's tree shows beside it, while viewing.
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

/// When the views are drawn, for the diagrams they're drawn as: any fixed date will do.
/// The extra room between the elements in the model tree, each a name over its type.
const TREE_GAP: f32 = 2.0;
/// The size of an element's name in the model tree, and of its type under it.
const TREE_NAME_SIZE: f32 = 14.0;
const TREE_TYPE_SIZE: f32 = 12.0;

const DRAWN_AT: &str = "2026-01-01T00:00:00.000Z";

const HELP: &str = "• A C4 model keeps a whole Structurizr workspace. Its model is the tree on the left: choose an element to see the views of it, or its properties; choose it again to see the whole model.\n• Views: each is drawn from the model, with everything at its level. Click a system or container that opens a view to see it, or, on a deployment view, an instance of one. While editing, the tree is left out, so the view has the room; drag elements to arrange a view, add elements from the palette, draw relationships, and type names: each changes the model. What's selected shows its properties, with its look, on the sidebar's Properties tab. Deleting an element deletes it from the model; on a deployment view, deleting a relationship copied onto instances hides it there.\n• Properties: while editing, change what's chosen in the tree, add to it, or delete it; add people, systems, and environments from the toolbar.\n• DSL and JSON: the model as Structurizr writes it. While editing, type a workspace and Apply it, or upload one, to replace the model; where elements are in the views is kept.\n• Styles: how the views are drawn, by tag. Compact is in Settings, under Appearance, with the line thickness, which the toolbar offers too while nothing is selected.\n• Snapshots: the C4 diagrams Snapshot made of the model's views.";

/// A C4 model's page, as the app's editor of it.
pub struct ModelEditor {
    workspace: Workspace,
    /// The diagram's name and description, which the workspace's DSL takes when it has none.
    name: String,
    description: Option<String>,
    /// The name and description typed in a view's properties with nothing selected, until the
    /// app takes them.
    details_typed: Option<hiero_editor::editor::DetailsEdit>,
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
    /// The diagrams under the model, such as the snapshots taken of it.
    snapshots: Vec<SnapshotRow>,
    /// What the app is asked to do, such as open a snapshot.
    request: Option<DiagramRequest>,
    /// The model's diagram, whose views' zooms are kept.
    diagram_id: DiagramId,
    /// What the zoom of the view showing is kept as, once it's been restored or fitted.
    zoomed_view: Option<String>,
    /// Where each link followed was followed from: what was chosen in the tree, and the view,
    /// the latest last. Back goes to them in turn.
    trail: Vec<(Option<String>, Option<ModelViewChoice>)>,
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
            details_typed: None,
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
            snapshots: Vec::new(),
            request: None,
            diagram_id: diagram.meta.id.clone(),
            zoomed_view: None,
            trail: Vec::new(),
        };
        editor.canvas.set_viewing(true);
        // What's selected shows the model's properties, in the canvas's sidebar, not the C4
        // type's.
        editor.canvas.set_properties_panel(false);
        // A view keeps where its elements are, not their sizes, which its styles give.
        editor.canvas.set_resizing(false);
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
        let names: BTreeMap<DiagramId, String> = drawn
            .opens
            .iter()
            .map(|(key, _, name)| (DiagramId(key.clone()), name.clone()))
            .collect();
        self.canvas.set_diagram_names(names);
        let offered = palette_for(drawn.choice.kind);
        self.canvas
            .set_palette_colors(Some(palette_colors(&self.workspace, &offered)));
        self.canvas.set_palette_offered(Some(offered));
        // On a deployment view, what's dragged onto a node is deployed there.
        self.canvas
            .set_rehoming(drawn.choice.kind == ModelViewKind::Deployment);
        // Another view is drawn at its own zoom (see `keep_view_zoom`), from its start.
        if changed_view {
            self.canvas.show_from_start();
        }
    }

    /// Follows a link to `choice`, as clicking a system that opens a view does: Back comes
    /// back to the view showing now.
    fn follow_to(&mut self, choice: ModelViewChoice) {
        if self.view.as_ref() != Some(&choice) {
            self.trail.push((self.selected.clone(), self.view.clone()));
        }
        self.tab = Tab::Views;
        self.show_view(choice);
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
            // Close together, as the prototype's view bar.
            ui.spacing_mut().item_spacing.x = 2.0;
            for tab in Tab::ALL {
                if tab == Tab::Snapshots && self.snapshots.is_empty() {
                    continue;
                }
                if bar_tab(ui, tab.label(), self.tab == tab)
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
        // A short line between, in the inputs' border colour.
        let (bar, _) = ui.allocate_exact_size(egui::vec2(7.0, 30.0), egui::Sense::hover());
        ui.painter().vline(
            bar.center().x,
            (bar.center().y - 11.0)..=(bar.center().y + 11.0),
            egui::Stroke::new(1.0, palette(ui).input_border),
        );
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
            if bar_tab(ui, &label, self.view.as_ref() == Some(choice))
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
        // Leaves are marked, to line up with the toggles, only when there are toggles.
        let nested = model
            .iter()
            .chain(&deployment)
            .any(|n| !n.children.is_empty());
        for node in model.iter().chain(&deployment) {
            self.tree_node(ui, node, 0, nested, &mut chose, &mut toggled);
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
        nested: bool,
        chose: &mut Option<String>,
        toggled: &mut Option<String>,
    ) {
        let expanded = self.expanded.contains(&node.id);
        let kind = match node.kind {
            TreeKind::Element(t) => type_label(t),
            TreeKind::Environment => "Deployment Environment",
        };
        let mut kind_line = kind.to_owned();
        if let Some(t) = &node.technology {
            kind_line.push_str(&format!(" · {t}"));
        }
        let selected = self.selected.as_deref() == Some(node.id.as_str());
        let marked = nested || !node.children.is_empty();
        ui.horizontal_top(|ui| {
            // As the diagram list's tree: each level indented, a boxed + or − that shows or
            // hides what an element holds, and a boxed − beside one that holds nothing, unless
            // nothing in the tree holds anything.
            ui.add_space(depth as f32 * crate::pages::TREE_INDENT);
            let marker = if marked {
                crate::pages::TREE_TOGGLE + ui.spacing().item_spacing.x
            } else {
                0.0
            };
            let button = TreeButton::new(
                ui,
                &node.name,
                &kind_line,
                selected,
                ui.available_width() - marker,
            );
            if marked {
                // In the middle of the row, beside the button.
                ui.vertical(|ui| {
                    ui.add_space((button.height() - crate::pages::TREE_TOGGLE) / 2.0);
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
                });
            }
            if button
                .show(ui, &node.name, node.description.as_deref())
                .clicked()
            {
                *chose = Some(node.id.clone());
            }
        });
        // A little room between the buttons.
        ui.add_space(TREE_GAP);
        if expanded {
            for child in &node.children {
                self.tree_node(ui, child, depth + 1, nested, chose, toggled);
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
        let salt = self.salt;
        let rect = ui.available_rect_before_wrap();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect);
            // Editing, the canvas's sidebar leaves its Properties tab to what's selected in the
            // view, as the model has it.
            if let Some(slot) = self.canvas.ui_beside(ui) {
                ui.scope_builder(egui::UiBuilder::new().max_rect(slot), |ui| {
                    ui.set_clip_rect(slot);
                    egui::ScrollArea::vertical()
                        .id_salt(salt.with("selected"))
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            hiero_editor::editor::sidebar_content(ui, |ui| self.side_ui(ui));
                        });
                });
            }
        });
        // A system or container clicked opens its view.
        if let Some(DiagramRequest::Open { diagram, .. }) = self.canvas.take_request()
            && let Some(choice) = choice_of_key(&diagram.0)
        {
            self.follow_to(choice);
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

    /// On the Properties tab of the sidebar of a view being edited, what's selected in it: an
    /// element's properties, with its look, or a relationship's.
    fn side_ui(&mut self, ui: &mut Ui) {
        let Some(selected) = self.selected_in_view() else {
            if self.viewing {
                ui.label(
                    RichText::new("Select an element or relationship to edit its properties.")
                        .weak(),
                );
            } else {
                hiero_editor::theme::form_style(ui);
                if let Some(edit) = hiero_editor::editor::diagram_details_form(
                    ui,
                    self.salt,
                    &self.name,
                    self.description.as_deref(),
                ) {
                    self.name.clone_from(&edit.name);
                    self.description.clone_from(&edit.description);
                    self.details_typed = Some(edit);
                }
            }
            return;
        };
        hiero_editor::theme::form_style(ui);
        // What's selected, and what takes it out of the view: as the Delete key does, deleting
        // it from the model, or, on a deployment view, removing it from the deployment, or
        // hiding a relationship copied onto instances.
        let (what, strong, action, hint) = self.side_header(&selected);
        if hiero_editor::widgets::properties_header(
            ui,
            |ui| {
                let text = RichText::new(&what);
                ui.label(if strong { text.strong() } else { text.weak() });
            },
            action,
            hint,
        ) {
            self.canvas.act(None, |eng| {
                eng.delete_selection();
            });
            return;
        }
        let edit = match selected {
            Selected::Relationship(id) => {
                let edit = self.relationship_form(ui, &id, false);
                // How its line is drawn on this view: kept on the view, under the arrow's own
                // id, which on a deployment view is the relationship copied onto instances.
                self.canvas.routing_ui(ui);
                edit
            }
            Selected::Element(id) => self.element_form(ui, &id, false),
        };
        // Beside the view, what's chosen in the tree, and the view, stay as they are.
        if let Some(mut edit) = edit {
            edit.choose = None;
            self.apply_edit(edit);
        }
        self.take_chosen_relationship(ui.ctx());
    }

    /// The header of what's selected in the view: what it is, whether that's in bold, and what
    /// takes it out of the view, with its hint.
    fn side_header(&self, selected: &Selected) -> (String, bool, &'static str, &'static str) {
        let deployment = self
            .view
            .as_ref()
            .is_some_and(|v| v.kind == ModelViewKind::Deployment);
        let index = hiero_core::structurizr::index::index_model(&self.workspace);
        match selected {
            Selected::Element(id) => {
                let Some(entry) = index.element(id) else {
                    return (String::new(), false, "Remove", "");
                };
                let kind = type_label(entry.model_type).to_owned();
                let (action, hint) = match entry.model_type {
                    ModelType::ContainerInstance | ModelType::SoftwareSystemInstance => (
                        "Remove from Environment",
                        "Remove it from this environment, keeping what it's an instance of in the model",
                    ),
                    _ if deployment => ("Remove", "Remove it from this deployment"),
                    _ => (
                        "Delete from Model",
                        "Delete it from the model, with what it holds, and so from every view",
                    ),
                };
                (kind, false, action, hint)
            }
            Selected::Relationship(id) => {
                let title = index
                    .relationship(id)
                    .map(|r| {
                        let name = |e: &str| {
                            index
                                .element(e)
                                .map_or_else(|| e.to_owned(), |x| x.name.clone())
                        };
                        forms::relationship_title(
                            &name(&r.relationship.source_id),
                            &name(&r.relationship.destination_id),
                        )
                    })
                    .unwrap_or_default();
                // On a deployment view, one copied onto instances from the model's is only
                // hidden; one of the deployment's own is removed.
                let copied = deployment
                    && self
                        .canvas
                        .selected_arrow()
                        .and_then(|a| a.0.strip_prefix("r-").map(str::to_owned))
                        .is_none_or(|shown| {
                            index
                                .relationship(&shown)
                                .is_none_or(|r| r.relationship.linked_relationship_id.is_some())
                        });
                let (action, hint) = if copied {
                    (
                        "Hide from Diagram",
                        "Hide it from this deployment view without deleting it from the model",
                    )
                } else if deployment {
                    ("Remove", "Remove it from this deployment")
                } else {
                    (
                        "Delete from Model",
                        "Delete it from the model, and so from every view",
                    )
                };
                (title, true, action, hint)
            }
        }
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

/// The colours of the stripes on the `offered` palette entries, from `workspace`'s styles, as
/// the prototype's: a boundary's border, or its text's colour; any other's border, the C4
/// colour nearest its background's, or a yellow background itself. Blue's border when the
/// styles set none.
fn palette_colors(
    workspace: &Workspace,
    offered: &[(usize, Option<&'static str>)],
) -> BTreeMap<usize, String> {
    use hiero_c4::model::{C4Kind, PALETTE};
    use hiero_core::palette::{BLUE, GREEN, ORANGE, RED};
    use hiero_core::structurizr::style::{element_style, hex_color, nearest_c4_color};
    use hiero_core::structurizr::workspace::ColorScheme;
    let configuration = workspace
        .views
        .as_ref()
        .and_then(|v| v.configuration.as_ref());
    let style = |tags: &[&str]| element_style(configuration, tags, ColorScheme::Light);
    let color_of = |kind: C4Kind| -> Option<String> {
        let tag = match kind {
            C4Kind::Boundary => {
                let style = style(&["Element", "Deployment Node"]);
                return hex_color(style.stroke.as_deref())
                    .or_else(|| hex_color(style.color.as_deref()));
            }
            C4Kind::Person => "Person",
            C4Kind::System => "Software System",
            C4Kind::Container => "Container",
            C4Kind::Component => "Component",
            C4Kind::InfrastructureNode => "Infrastructure Node",
            C4Kind::Element => "",
        };
        let style = if tag.is_empty() {
            style(&["Element"])
        } else {
            style(&["Element", tag])
        };
        if let Some(background) = hex_color(style.background.as_deref())
            && hiero_core::color::is_yellow_fill(&background)
        {
            return Some(background);
        }
        hex_color(style.stroke.as_deref()).or_else(|| {
            let colors = match nearest_c4_color(style.background.as_deref())? {
                "green" => GREEN,
                "orange" => ORANGE,
                "red" => RED,
                _ => BLUE,
            };
            Some(colors.border.to_owned())
        })
    };
    offered
        .iter()
        .filter_map(|&(index, _)| {
            let kind = PALETTE.get(index)?.kind;
            Some((
                index,
                color_of(kind).unwrap_or_else(|| BLUE.border.to_owned()),
            ))
        })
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
        usize,
        u64,
    ) {
        (
            self.tab,
            self.selected.clone(),
            self.selected_relationship.clone(),
            self.view.clone(),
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
        // Editing, the tabs are left out: what's edited is what was showing when Edit was
        // pressed, and the toolbar's line is over it.
        if self.viewing {
            ui.add_space(6.0);
            self.tabs_ui(ui);
            ui.add_space(6.0);
        }
        // Under the tabs, a line from edge to edge, as under the toolbar, over the tree and
        // what's beside it.
        if self.viewing && self.tab.has_tree() {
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
        // Viewing, the tree shows beside the views and the properties; editing, only beside the
        // properties, so a view being edited has the room.
        let tree = self.tab.has_tree() && (self.viewing || self.tab == Tab::Properties);
        if tree {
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
                            .show(ui, |ui| {
                                // A gap between the form and the scroll bar.
                                hiero_editor::editor::sidebar_content(ui, |ui| {
                                    self.properties_ui(ui);
                                });
                            });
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

    fn set_settings(&mut self, _: hiero_core::engine::DiagramSettings) {}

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

    // On Views, those of the view drawn; none on the other tabs, which draw no view.
    fn perspective_names(&self) -> Vec<String> {
        if self.tab == Tab::Views {
            self.canvas.perspective_names()
        } else {
            Vec::new()
        }
    }

    fn perspective(&self) -> Option<String> {
        self.canvas.perspective().map(str::to_owned)
    }

    fn set_perspective(&mut self, name: Option<&str>) {
        self.canvas.set_perspective(name);
        self.announcement = match name {
            Some(name) => format!("Showing the {name} perspective."),
            None => "Showing no perspective.".into(),
        };
    }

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

    fn go_back(&mut self) -> bool {
        let Some((selected, view)) = self.trail.pop() else {
            return false;
        };
        if let Some(id) = &selected {
            self.expand_to(id);
        }
        self.selected = selected;
        self.selected_relationship = None;
        self.tab = Tab::Views;
        self.view = view;
        self.redraw();
        true
    }

    fn section_title(&self) -> Option<String> {
        // While editing a view, its name, which isn't shown above it.
        let choice = &self.drawn.as_ref()?.choice;
        (!self.viewing && self.tab == Tab::Views).then(|| view_name(&self.workspace, choice))
    }

    fn toolbar_ui(&mut self, ui: &mut Ui) {
        self.model_toolbar(ui);
    }

    /// Only an arrow's line style: a view's elements take their colours from the workspace's
    /// styles.
    fn formatting(&self) -> Formatting {
        if self.viewing || self.tab != Tab::Views || self.drawn.is_none() {
            return Formatting::default();
        }
        Formatting {
            routing: self.canvas.formatting().routing,
            ..Formatting::default()
        }
    }

    /// A view's canvas, the only one the model shows.
    fn canvas_selection(&self) -> Option<bool> {
        if self.tab != Tab::Views || self.drawn.is_none() {
            return None;
        }
        self.canvas.canvas_selection()
    }

    fn apply_format(&mut self, format: &Format) {
        if matches!(format, Format::Routing(_)) && !self.formatting().is_empty() {
            self.canvas.apply_format(format);
        }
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

    fn take_details(&mut self) -> Option<hiero_editor::editor::DetailsEdit> {
        self.details_typed.take()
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

/// An element's (or environment's) button in the model tree: its name over its type, the
/// whole of it clickable, as the prototype's. Hovered, it's outlined in the accent; chosen, as
/// a chosen tab is, a thicker outline and the text in the accent, its name bold. Measured
/// first, so the row can put its toggle in the middle beside it.
struct TreeButton {
    name: std::sync::Arc<egui::Galley>,
    kind: std::sync::Arc<egui::Galley>,
    size: egui::Vec2,
    selected: bool,
}

impl TreeButton {
    const PADDING: egui::Vec2 = egui::vec2(8.0, 6.0);

    fn new(ui: &Ui, name: &str, kind: &str, selected: bool, width: f32) -> Self {
        let width = width.max(Self::PADDING.x * 2.0 + 1.0);
        let wrap = width - Self::PADDING.x * 2.0;
        let name_font = if selected {
            hiero_editor::fonts::bold(TREE_NAME_SIZE)
        } else {
            egui::FontId::proportional(TREE_NAME_SIZE)
        };
        // Without a colour, which is given when it's painted, once hovering is known.
        let layout = |text: &str, font: egui::FontId| {
            ui.painter()
                .layout(text.to_owned(), font, egui::Color32::PLACEHOLDER, wrap)
        };
        let name = layout(name, name_font);
        let kind = layout(kind, egui::FontId::proportional(TREE_TYPE_SIZE));
        let height = name.size().y + kind.size().y + Self::PADDING.y * 2.0;
        Self {
            name,
            kind,
            size: egui::vec2(width, height),
            selected,
        }
    }

    fn height(&self) -> f32 {
        self.size.y
    }

    fn show(self, ui: &mut Ui, label: &str, description: Option<&str>) -> egui::Response {
        let colors = palette(ui);
        let selected = self.selected;
        let (rect, response) = ui.allocate_exact_size(self.size, egui::Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::TreeItem, true, selected, label)
        });
        if ui.is_rect_visible(rect) {
            let hovered = response.hovered();
            let painter = ui.painter();
            let radius = egui::CornerRadius::same(6);
            let outline = if selected {
                2.0
            } else if hovered {
                1.0
            } else {
                0.0
            };
            if outline > 0.0 {
                painter.rect_stroke(
                    rect,
                    radius,
                    egui::Stroke::new(outline, colors.accent),
                    egui::StrokeKind::Inside,
                );
            }
            if response.has_focus() {
                painter.rect_stroke(
                    rect.expand(2.0),
                    radius,
                    egui::Stroke::new(2.0, colors.accent),
                    egui::StrokeKind::Outside,
                );
            }
            let name_color = if selected || hovered {
                colors.accent
            } else {
                colors.text
            };
            let at = rect.min + Self::PADDING;
            let below = at + egui::vec2(0.0, self.name.size().y);
            painter.galley(at, self.name, name_color);
            painter.galley(below, self.kind, colors.text_muted);
        }
        let mut hint = String::new();
        if let Some(d) = description {
            hint.push_str(d);
        }
        if hint.is_empty() {
            response
        } else {
            response.on_hover_text(hint)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_the_palette_from_the_workspaces_styles() {
        let workspace: Workspace = serde_json::from_value(serde_json::json!({
            "name": "W",
            "views": { "configuration": { "styles": { "elements": [
                { "tag": "Person", "background": "#ffe599" },
                { "tag": "Software System", "background": "#2e7d32" },
                { "tag": "Container", "stroke": "#123456" },
            ] } } }
        }))
        .unwrap();
        let context = palette_for(ModelViewKind::Context);
        let colors = palette_colors(&workspace, &context);
        let by_label = |label: &str| {
            let (index, _) = context
                .iter()
                .find(|(i, l)| {
                    l.unwrap_or_else(|| hiero_c4::model::PALETTE[*i].entry_label()) == label
                })
                .unwrap();
            colors[index].clone()
        };
        // A yellow background itself; the C4 colour nearest a background, by its border.
        assert_eq!(by_label("Person"), "#ffe599");
        assert_eq!(
            by_label("Software System"),
            hiero_core::palette::GREEN.border
        );
        // Unstyled: blue's border.
        assert_eq!(by_label("Element"), hiero_core::palette::BLUE.border);
        let container = palette_for(ModelViewKind::Container);
        let colors = palette_colors(&workspace, &container);
        assert_eq!(colors[&container[0].0], "#123456");
    }

    #[test]
    fn back_returns_to_the_view_a_link_was_followed_from() {
        let bakery = hiero_store::seed_diagrams()
            .into_iter()
            .find(|d| d.meta.name == "Bakery & Coffee Shop")
            .unwrap();
        let mut model = ModelEditor::new(&bakery);
        let start = model.view.clone().unwrap();
        assert_eq!(start.kind, ModelViewKind::Deployment);
        // Nothing followed yet: Back leaves the model.
        assert!(!model.go_back());
        let index = index_model(&model.workspace);
        let api = index
            .elements()
            .iter()
            .find(|e| e.name == "Middle Tier API" && e.model_type == ModelType::Container)
            .unwrap()
            .id
            .clone();
        model.follow_to(ModelViewChoice::of(ModelViewKind::Component, &api));
        assert_eq!(model.view.as_ref().unwrap().kind, ModelViewKind::Component);
        assert!(model.go_back());
        assert_eq!(model.view, Some(start));
        assert!(!model.go_back());
    }
}
