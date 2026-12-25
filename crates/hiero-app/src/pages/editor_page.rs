//! The page a diagram is edited and viewed on: its toolbar and the editor.

use super::{
    Align, App, DetailsForm, DetailsTab, DiagramId, Dialog, ExportFormat, Layout, PAGE_MARGIN,
    Page, TagsForm, Ui, page_button, under_logo, view_controls, zoom_memory,
};

impl App {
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
        let (can_undo, can_redo) = (self.can_undo(), self.can_redo());
        let mut action: Option<&'static str> = None;
        let mut restyle = None;
        if let Some(open) = &mut self.open {
            // The diagram opens at the zoom it was last drawn at.
            // A diagram with no zoom of its own yet is zoomed out to fit, if it's viewed.
            if !std::mem::replace(&mut open.zoom_restored, true) && !open.editor.keeps_own_zoom() {
                match zoom_memory::remembered(ui.ctx(), id) {
                    Some(percent) => open.editor.set_zoom_percent(percent),
                    None => open.editor.fit_when_first_viewed(),
                }
            }
            // The top bar shows the name, description, and status.
            under_logo(ui, |ui| {
                ui.horizontal(|ui| {
                    // While viewing: Back, the way out; Edit; Export; and History. While editing:
                    // Save and Cancel, the way back to viewing, then Settings, Undo, and Redo.
                    let viewing = open.editor.viewing();
                    if viewing {
                        if page_button(ui, "Back", true).clicked() {
                            action = Some("back");
                        }
                        if page_button(ui, "Edit", false)
                            .on_hover_text("Change the diagram")
                            .clicked()
                        {
                            action = Some("edit");
                        }
                        if page_button(ui, "Export", false)
                            .on_hover_text("Export this diagram as a zip file")
                            .clicked()
                        {
                            action = Some("zip");
                        }
                        if page_button(ui, "History", false).clicked() {
                            action = Some("history");
                        }
                        // A C4 model's views, as they're drawn now, saved as diagrams of their own.
                        if open.record.meta.diagram_type == hiero_core::model::DiagramTypeId::C4Model
                            && open.editor.has_content()
                            && page_button(ui, "Snapshot", false)
                                .on_hover_text("Save each of the model's views, as it's drawn now, as a C4 diagram under the model")
                                .clicked()
                        {
                            action = Some("snapshot");
                        }
                    } else {
                        if page_button(ui, "Save", true)
                            .on_hover_text("Keep the changes as a version, and go back to viewing")
                            .clicked()
                        {
                            action = Some("save_edit");
                        }
                        if page_button(ui, "Cancel", false)
                            .on_hover_text("Undo the changes, and go back to viewing")
                            .clicked()
                        {
                            action = Some("cancel_edit");
                        }
                        if page_button(ui, "Settings", false).clicked() {
                            action = Some("details");
                        }
                        let undo = ui.add_enabled_ui(can_undo, |ui| page_button(ui, "Undo", false));
                        if undo.inner.on_hover_text("Cmd+Z").clicked() {
                            action = Some("undo");
                        }
                        let redo = ui.add_enabled_ui(can_redo, |ui| page_button(ui, "Redo", false));
                        if redo.inner.on_hover_text("Shift+Cmd+Z").clicked() {
                            action = Some("redo");
                        }
                        if open.editor.can_lay_out()
                            && page_button(ui, "Auto Arrange", false)
                                .on_hover_text(
                                    "Arrange the elements again, so relationships run one way and cross less",
                                )
                                .clicked()
                        {
                            action = Some("lay_out");
                        }
                    }
                    open.editor.toolbar_ui(ui);
                    // On the right the downloads, then how the canvas is shown: the grid, while
                    // editing, the help, and the zoom; and the diagram's type between.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let diagram_type = open.record.meta.diagram_type;
                        let attributes = crate::app::shown_entity_attributes(open);
                        let record = &open.record;
                        let look = || crate::app::diagram_look(record, attributes);
                        if let Some(export) = view_controls(
                            ui,
                            open.editor.as_mut(),
                            diagram_type,
                            &look,
                            attributes,
                            &mut restyle,
                        ) {
                            action = Some(export);
                        }
                    });
                });
            });
            ui.add_space(5.0);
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
        }
        if let Some(restyle) = restyle {
            self.restyle(restyle);
        }
        match action {
            // Back a step within the diagram first, such as to the view a link was followed
            // from in a C4 model.
            Some("back") => {
                if !self.open.as_mut().is_some_and(|o| o.editor.go_back()) {
                    self.go_back();
                }
            }
            Some("details") => self.start_details(),
            Some("drawio") => self.export(id, None, ExportFormat::Drawio),
            Some("structurizr_dsl") => self.export(id, None, ExportFormat::StructurizrDsl),
            Some("structurizr_json") => self.export(id, None, ExportFormat::StructurizrJson),
            Some("svg") => self.export(id, None, ExportFormat::Svg),
            Some("zip") => self.export(id, None, ExportFormat::Zip),
            Some("sequence_dsl") => self.export(id, None, ExportFormat::SequenceDsl),
            Some("history") => self.go(Page::History(id.clone())),
            Some("snapshot") => self.take_snapshot(),
            Some("undo") => self.undo(),
            Some("redo") => self.redo(),
            Some("lay_out") => {
                if let Some(open) = &mut self.open {
                    open.editor.lay_out_again();
                }
            }
            Some("edit") => self.start_editing(),
            Some("save_edit") => self.save_editing(),
            Some("cancel_edit") => self.cancel_editing(),
            _ => {}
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
            removed: open.removals.clone(),
            from_viewing,
        };
        // A C4 model's Compact and line thickness are its workspace's.
        if meta.diagram_type == hiero_core::model::DiagramTypeId::C4Model {
            let workspace = hiero_registry::c4_model::workspace_of(&open.record);
            let display = hiero_core::structurizr::model::display::display_of(&workspace);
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
