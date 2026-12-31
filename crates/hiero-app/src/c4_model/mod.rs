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
use hiero_editor::editor::{Change, DiagramEditor, DiagramRequest, Editor};
use hiero_editor::formatting::{Format, Formatting};
use hiero_editor::theme::{bar_tab, palette};
use hiero_registry::c4_model::{DrawnModelView, model_view};
use hiero_structurizr::Workspace;
use hiero_structurizr::index::{ModelType, index_model};
use hiero_structurizr::model::views::{
    ModelViewChoice, ModelViewKind, deployment_views_for, environment_of_id, is_deployment_type,
    view_name, views_for,
};
use hiero_structurizr::model::{WORKSPACE_FIELD, from_stored, to_stored};
use serde_json::Value;

mod side;
mod tree;
mod views;

use views::{palette_colors, palette_for};

/// The size of an element's name in the model tree, and of its type under it.
const TREE_NAME_SIZE: f32 = 14.0;
const TREE_TYPE_SIZE: f32 = 12.0;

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

mod editor;

#[cfg(test)]
mod tests;
