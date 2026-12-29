//! The page a diagram is edited and viewed on: its toolbar and the editor.

use egui::{Align, Layout, Ui};
use hiero_core::model::{DiagramId, DiagramTypeId};
use hiero_editor::DiagramEditor;
use hiero_editor::theme::page_button;

use super::view_controls::view_controls;
use super::{PAGE_MARGIN, under_logo};
use crate::app::{App, DetailsForm, DetailsTab, Dialog, ExportFormat, OpenDiagram, Page, TagsForm};
use crate::format_bar::Restyle;
use crate::zoom_memory;

/// A button pressed on the toolbar.
#[derive(Clone, Copy)]
enum Press {
    Back,
    Edit,
    Export(ExportFormat),
    History,
    Snapshot,
    /// Save and Cancel end editing.
    Save,
    Cancel,
    Settings,
    Undo,
    Redo,
    /// Auto Arrange.
    LayOut,
}

/// Shows the diagram `id` at the zoom it was last drawn at, when it's first drawn. One with no
/// zoom of its own yet is zoomed out to fit, if it's viewed.
fn restore_zoom(ui: &Ui, open: &mut OpenDiagram, id: &DiagramId) {
    if !std::mem::replace(&mut open.zoom_restored, true) && !open.editor.keeps_own_zoom() {
        match zoom_memory::remembered(ui.ctx(), id) {
            Some(percent) => open.editor.set_zoom_percent(percent),
            None => open.editor.fit_when_first_viewed(),
        }
    }
}

/// The toolbar: the buttons for viewing or editing the diagram, those its editor adds, and on
/// the right the downloads and how the canvas is shown. `can` says whether there's something to
/// undo and to redo. What's changed of the diagram's look goes in `restyle`.
fn toolbar(
    ui: &mut Ui,
    open: &mut OpenDiagram,
    can: (bool, bool),
    restyle: &mut Option<Restyle>,
) -> Option<Press> {
    let mut press = if open.editor.viewing() {
        viewing_buttons(ui, open)
    } else {
        editing_buttons(ui, open.editor.as_ref(), can)
    };
    open.editor.toolbar_ui(ui);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let diagram_type = open.record.meta.diagram_type;
        let attributes = crate::app::shown_entity_attributes(open);
        let record = &open.record;
        let look = || crate::app::diagram_look(record, attributes);
        if let Some(format) = view_controls(
            ui,
            open.editor.as_mut(),
            diagram_type,
            &look,
            attributes,
            restyle,
        ) {
            press = Some(Press::Export(format));
        }
    });
    press
}

/// While viewing: Back, the way out; Edit; Export; and History.
fn viewing_buttons(ui: &mut Ui, open: &OpenDiagram) -> Option<Press> {
    let mut press = None;
    if page_button(ui, "Back", true).clicked() {
        press = Some(Press::Back);
    }
    if page_button(ui, "Edit", false)
        .on_hover_text("Change the diagram")
        .clicked()
    {
        press = Some(Press::Edit);
    }
    if page_button(ui, "Export", false)
        .on_hover_text("Export this diagram as a zip file")
        .clicked()
    {
        press = Some(Press::Export(ExportFormat::Zip));
    }
    if page_button(ui, "History", false).clicked() {
        press = Some(Press::History);
    }
    // A C4 model's views, as they're drawn now, saved as diagrams of their own.
    if open.record.meta.diagram_type == DiagramTypeId::C4Model
        && open.editor.has_content()
        && page_button(ui, "Snapshot", false)
            .on_hover_text(
                "Save each of the model's views, as it's drawn now, as a C4 diagram \
                under the model",
            )
            .clicked()
    {
        press = Some(Press::Snapshot);
    }
    press
}

/// While editing: Save and Cancel, the way back to viewing, then Settings, Undo, and Redo.
fn editing_buttons(
    ui: &mut Ui,
    editor: &dyn DiagramEditor,
    (can_undo, can_redo): (bool, bool),
) -> Option<Press> {
    let mut press = None;
    if page_button(ui, "Save", true)
        .on_hover_text("Keep the changes as a version, and go back to viewing")
        .clicked()
    {
        press = Some(Press::Save);
    }
    if page_button(ui, "Cancel", false)
        .on_hover_text("Undo the changes, and go back to viewing")
        .clicked()
    {
        press = Some(Press::Cancel);
    }
    if page_button(ui, "Settings", false).clicked() {
        press = Some(Press::Settings);
    }
    let undo = ui.add_enabled_ui(can_undo, |ui| page_button(ui, "Undo", false));
    if undo.inner.on_hover_text("Cmd+Z").clicked() {
        press = Some(Press::Undo);
    }
    let redo = ui.add_enabled_ui(can_redo, |ui| page_button(ui, "Redo", false));
    if redo.inner.on_hover_text("Shift+Cmd+Z").clicked() {
        press = Some(Press::Redo);
    }
    if editor.can_lay_out()
        && page_button(ui, "Auto Arrange", false)
            .on_hover_text(
                "Arrange the elements again, so relationships run one way and cross less",
            )
            .clicked()
    {
        press = Some(Press::LayOut);
    }
    press
}

/// Draws the line under the toolbar, and returns the room under it for the palette, canvas, and
/// properties.
fn canvas_rect(ui: &mut Ui) -> egui::Rect {
    // The line under the toolbar runs from edge to edge of the window, past the page's
    // margin, as the canvas under it does.
    let line = ui.separator();
    let y = line.rect.center().y;
    let x = line.rect.x_range();
    let edges = egui::Rangef::new(x.min - PAGE_MARGIN, x.max + PAGE_MARGIN);
    ui.painter().with_clip_rect(ui.ctx().content_rect()).hline(
        edges,
        y,
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
    // The palette, canvas, and properties fill the window to its left, right, and bottom
    // edges and meet the toolbar's line, past the page's margin, so no strip of the page
    // shows around the canvas.
    let mut rect = ui.available_rect_before_wrap();
    rect.min.y = line.rect.center().y + 0.5;
    rect.min.x -= PAGE_MARGIN;
    rect.max += egui::vec2(PAGE_MARGIN, PAGE_MARGIN);
    rect
}

impl App {
    /// The page of the diagram `id`: its toolbar over its editor.
    pub fn editor_page(&mut self, ui: &mut Ui, id: &DiagramId) {
        if self.open.as_ref().is_none_or(|o| o.record.meta.id != *id) {
            under_logo(ui, |ui| {
                ui.label("This diagram doesn't exist. It may have been deleted.");
                if ui.link("Back to diagrams").clicked() {
                    self.page = Page::List;
                }
            });
            return;
        }
        self.track_editing();
        // A C4 model lists the diagrams under it, such as the snapshots taken of it.
        let snapshots = crate::c4_model::snapshots::snapshot_rows(&self.list, id);
        if let Some(model) = self.open.as_mut().and_then(|o| {
            o.editor
                .as_any_mut()
                .and_then(|a| a.downcast_mut::<crate::c4_model::ModelEditor>())
        }) {
            model.set_snapshots(snapshots);
        }
        let presses = (self.can_undo(), self.can_redo());
        let mut restyle = None;
        let Some(open) = &mut self.open else {
            return;
        };
        restore_zoom(ui, open, id);
        // The top bar shows the name, description, and status.
        let press = under_logo(ui, |ui| {
            ui.horizontal(|ui| toolbar(ui, open, presses, &mut restyle))
                .inner
        });
        ui.add_space(5.0);
        let rect = canvas_rect(ui);
        // The legend shown while viewing names the version an export now would.
        open.editor.set_legend_version(&open.status.version_text());
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect);
            open.editor.ui(ui);
        });
        // Remembered for the next time it's opened, unless a scene's camera set it.
        if !open.editor.keeps_own_zoom()
            && let Some(percent) = open.editor.zoom_to_remember()
        {
            zoom_memory::remember(ui.ctx(), id, percent);
        }
        if let Some(restyle) = restyle {
            self.restyle(restyle);
        }
        if let Some(press) = press {
            self.toolbar_pressed(id, press);
        }
    }

    /// Does what the toolbar's button pressed on the diagram `id` is for.
    fn toolbar_pressed(&mut self, id: &DiagramId, press: Press) {
        match press {
            // Back a step within the diagram first, such as to the view a link was followed
            // from in a C4 model.
            Press::Back => {
                if !self.open.as_mut().is_some_and(|o| o.editor.go_back()) {
                    self.go_back();
                }
            }
            Press::Edit => self.start_editing(),
            Press::Export(format) => self.export(id, None, format),
            Press::History => self.go(Page::History(id.clone())),
            Press::Snapshot => self.take_snapshot(),
            Press::Save => self.save_editing(),
            Press::Cancel => self.cancel_editing(),
            Press::Settings => self.start_details(),
            Press::Undo => self.undo(),
            Press::Redo => self.redo(),
            Press::LayOut => {
                if let Some(open) = &mut self.open {
                    open.editor.lay_out_again();
                }
            }
        }
    }

    /// Opens the open diagram's Settings, which are part of editing it: opened while viewing,
    /// editing starts.
    pub fn start_details(&mut self) {
        let from_viewing = self.open.as_ref().is_some_and(|o| o.editor.viewing());
        if from_viewing {
            self.start_editing();
        }
        let Some(open) = &self.open else {
            return;
        };
        let meta = &open.record.meta;
        self.form = DetailsForm {
            name: meta.name.clone(),
            diagram_type: Some(meta.diagram_type),
            description: meta.description.clone().unwrap_or_default(),
            colors: open.record.colors.clone(),
            line_weight: Some(open.record.line_weight()),
            subtype: Some(open.record.subtype().to_owned()).filter(|s| !s.is_empty()),
            starting: None,
            tried: false,
            error: None,
            opened_from: None,
            focus_name: false,
            tab: DetailsTab::Details,
            tags: TagsForm {
                tags: open.record.tags.clone(),
                scenes: open.record.scenes.clone(),
                ..TagsForm::default()
            },
            c4: crate::structurizr_tab::C4Form::of(&open.record),
            domain_letters: open.record.fields.get(crate::app::DOMAIN_LETTERS)
                == Some(&serde_json::Value::Bool(true)),
            entity_attributes: crate::app::has_entity_attributes(&open.record).then(|| {
                open.record.fields.get(crate::app::SHOW_ENTITY_ATTRIBUTES)
                    == Some(&serde_json::Value::Bool(true))
            }),
            icon_packs: hiero_core::icon_packs::IconPack::of(&open.record.fields),
            removed: open.removals.clone(),
            from_viewing,
        };
        // A C4 model's Compact and line thickness are its workspace's.
        if meta.diagram_type == DiagramTypeId::C4Model {
            let workspace = hiero_registry::c4_model::workspace_of(&open.record);
            let display = hiero_structurizr::model::display::display_of(&workspace);
            self.form.line_weight = Some(display.line_weight);
            self.form.c4.compact = display.compact;
        }
        let id = meta.id.clone();
        self.go(Page::Details(id));
    }

    pub fn ask_save_version(&mut self) {
        let before = self
            .open
            .as_ref()
            .map(|o| hiero_core::history::DiagramSnapshot::of(&o.record));
        if !self.apply_typed() {
            return;
        }
        let Some(open) = &self.open else {
            return;
        };
        // What's just been applied isn't in the status yet.
        let applied =
            before.is_some_and(|b| b != hiero_core::history::DiagramSnapshot::of(&open.record));
        if open.status.saved && !applied {
            return;
        }
        let next = self.next_version(&open.record.meta.id);
        self.dialog = Some(Dialog::SaveVersion {
            description: String::new(),
            next,
            then_view: false,
        });
    }
}
