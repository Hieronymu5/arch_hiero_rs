//! The History page: a diagram's saved versions.

use super::{
    AboutChoice, Action, Align, App, Color32, DiagramId, Dialog, ExportFormat, GridLook, Key,
    Layout, Modifiers, Outcome, Page, RichText, TABLE_SCROLL_GAP, Ui, about_dialog, column_headers,
    danger_button, date, error_text, page_button, row_button, ruled_grid_with,
    validate_version_description,
};

impl App {
    pub fn history_page(&mut self, ui: &mut Ui, id: &DiagramId) {
        // The top bar shows the title and status.
        if page_button(ui, "Back", true).clicked() {
            self.go_back();
        }
        ui.add_space(8.0);
        let status = self.status_of(id);
        let versions = match self.store.list_versions(id) {
            Ok(v) => v,
            Err(e) => {
                ui.label(error_text(ui, &e.to_string()));
                return;
            }
        };
        if versions.is_empty() {
            ui.label("There are no saved versions.");
            return;
        }
        let unsaved = status.is_some_and(|s| !s.saved);
        // A sequence diagram's versions can be downloaded as DSL too.
        let sequence = self.open.as_ref().is_some_and(|o| {
            o.record.meta.id == *id
                && o.record.meta.diagram_type == hiero_core::model::DiagramTypeId::Sequence
        });
        ui.add_space(6.0);
        // As wide as the window, its rows reaching across it, clear of the scroll bar.
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - TABLE_SCROLL_GAP);
                let look = GridLook {
                    shaded: true,
                    ..GridLook::default()
                };
                ruled_grid_with(ui, "versions", 4, look, |ui, end_row| {
                    column_headers(ui, &["Version", "Saved", "Description", ""]);
                    end_row(ui);
                    for v in versions {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("v{}", v.version)).strong());
                            if v.matches_current {
                                ui.label(RichText::new("matches current").italics().weak());
                            }
                        });
                        ui.label(date(&v.saved_at));
                        ui.label(v.description.clone().unwrap_or_else(|| "–".into()));
                        // At the right, as the last column takes the rest of the width, so the
                        // table fills it; laid out from the right, so last first.
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if row_button(ui, "Delete").clicked() {
                                self.dialog = Some(Dialog::DeleteVersion {
                                    id: id.clone(),
                                    version: v.version,
                                });
                            }
                            let export = row_button(ui, "Export");
                            egui::Popup::menu(&export).show(|ui| {
                                for format in [
                                    ExportFormat::Zip,
                                    ExportFormat::Svg,
                                    ExportFormat::Drawio,
                                    ExportFormat::SequenceDsl,
                                ]
                                .into_iter()
                                .filter(|f| *f != ExportFormat::SequenceDsl || sequence)
                                {
                                    if ui.button(format.label()).clicked() {
                                        self.export(id, Some(v.version), format);
                                        ui.close();
                                    }
                                }
                            });
                            if !v.matches_current && row_button(ui, "Revert").clicked() {
                                let next = self.next_version(id);
                                self.dialog = Some(Dialog::Revert {
                                    id: id.clone(),
                                    version: v.version,
                                    unsaved,
                                    next,
                                    save_description: String::new(),
                                    description: format!("Reverted to v{}", v.version),
                                });
                            }
                        });
                        end_row(ui);
                    }
                });
            });
    }

    // Dialogs

    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let mut keep = true;
        let mut next: Option<Action> = None;
        let mut dialog = dialog;
        // Roomy, and set off from the page by the inputs' stronger border.
        let style = ctx.global_style();
        let colors = if style.visuals.dark_mode {
            hiero_editor::theme::DARK
        } else {
            hiero_editor::theme::LIGHT
        };
        let frame = egui::Frame::popup(&style)
            .inner_margin(24)
            .stroke(egui::Stroke::new(2.0, colors.input_border))
            // As the prototype's 0 12px 32px at 35% black.
            .shadow(egui::Shadow {
                offset: [0, 12],
                blur: 32,
                spread: 0,
                color: Color32::from_black_alpha(89),
            });
        let modal = egui::Modal::new(egui::Id::unique("dialog"))
            .frame(frame)
            .show(ctx, |ui| {
            ui.set_width(420.0);
            match &mut dialog {
                Dialog::DeleteDiagram {
                    id,
                    name,
                    sub_diagrams,
                } => {
                    ui.heading("Delete diagram?");
                    ui.label(match sub_diagrams {
                        0 => format!("“{name}”, everything on it, and its history will be deleted. This can’t be undone."),
                        1 => format!("“{name}” and its sub diagram, everything on them, and their history will be deleted. This can’t be undone."),
                        n => format!("“{name}” and its {n} sub diagrams, everything on them, and their history will be deleted. This can’t be undone."),
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if page_button(ui, "Cancel", false).clicked() {
                            keep = false;
                        }
                        if danger_button(ui, "Delete").clicked() {
                            let (id, name) = (id.clone(), name.clone());
                            next = Some(Box::new(move |app| app.delete(&id, &name)));
                            keep = false;
                        }
                    });
                }
                Dialog::SaveVersion {
                    description,
                    next: number,
                    then_view,
                } => {
                    ui.heading(format!("Save version {number}"));
                    ui.label("Description (optional)");
                    let edit = ui.add(
                        egui::TextEdit::singleline(description)
                            .hint_text("Such as “Before the network redesign”")
                            .desired_width(f32::INFINITY),
                    );
                    if !edit.has_focus() && !ui.memory(|m| m.has_focus(edit.id)) {
                        edit.request_focus();
                    }
                    let valid = validate_version_description(description);
                    if let Err(message) = valid {
                        ui.label(error_text(ui, message));
                    }
                    let enter = ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if (page_button(ui, "Save version", true).clicked() || enter) && valid.is_ok() {
                            let text = description.clone();
                            let then_view = *then_view;
                            next = Some(Box::new(move |app| app.save_version_then(&text, then_view)));
                            keep = false;
                        }
                        // From Save, ending editing without a version: the changes are kept,
                        // as every change is, and the diagram stays a Draft.
                        if *then_view
                            && page_button(ui, "Save as Draft", false)
                                .on_hover_text("Keep the changes without adding a version to the history yet, and go back to viewing")
                                .clicked()
                        {
                            next = Some(Box::new(App::save_as_draft));
                            keep = false;
                        }
                        if page_button(ui, "Cancel", false).clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Revert {
                    id,
                    version,
                    unsaved,
                    next: number,
                    save_description,
                    description,
                } => {
                    ui.heading(format!("Revert to v{version}?"));
                    ui.label(format!("This records the content of v{version} as v{}.", if *unsaved { *number + 1 } else { *number }));
                    if *unsaved {
                        ui.label("Your current changes haven't been saved as a version. You can bring them back with Undo until you quit the app, or save them first.");
                        ui.label("Description for the save (optional)");
                        ui.add(egui::TextEdit::singleline(save_description).desired_width(f32::INFINITY));
                    }
                    ui.label("Description of the reverted version");
                    ui.add(egui::TextEdit::singleline(description).desired_width(f32::INFINITY));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if page_button(ui, "Cancel", false).clicked() {
                            keep = false;
                        }
                        if *unsaved && page_button(ui, &format!("Save as v{number} first"), false).clicked() {
                            let (id, version, save, text) =
                                (id.clone(), *version, save_description.clone(), description.clone());
                            next = Some(Box::new(move |app| {
                                app.save_unsaved(&id, &save);
                                app.revert(&id, version, &text);
                            }));
                            keep = false;
                        }
                        if page_button(ui, "Revert", true).clicked() {
                            let (id, version, text) = (id.clone(), *version, description.clone());
                            next = Some(Box::new(move |app| app.revert(&id, version, &text)));
                            keep = false;
                        }
                    });
                }
                Dialog::StructurizrImport(form) => {
                    ui.set_width(560.0);
                    match form.ui(ui, &self.store) {
                        crate::structurizr_import::ImportChoice::Open => {}
                        crate::structurizr_import::ImportChoice::Cancel => keep = false,
                        crate::structurizr_import::ImportChoice::Import {
                            files,
                            report,
                            file_name,
                        } => {
                            next = Some(Box::new(move |app| {
                                app.import_files(*files, &file_name, &report);
                            }));
                            keep = false;
                        }
                    }
                }
                Dialog::About {
                    details,
                    confirming,
                    opened,
                } => {
                    let now = ui.input(|i| i.time);
                    let elapsed = now - *opened.get_or_insert(now);
                    match about_dialog(ui, self, details, confirming, elapsed) {
                        AboutChoice::Stay => {}
                        AboutChoice::Close => keep = false,
                        AboutChoice::Clear => {
                            let ctx = ui.ctx().clone();
                            next = Some(Box::new(move |app| app.clear_all_data(&ctx)));
                            keep = false;
                        }
                    }
                }
                Dialog::DeleteVersion { id, version } => {
                    ui.heading(format!("Delete v{version}?"));
                    ui.label("This can’t be undone.");
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if page_button(ui, "Cancel", false).clicked() {
                            keep = false;
                        }
                        if danger_button(ui, "Delete").clicked() {
                            let (id, version) = (id.clone(), *version);
                            next = Some(Box::new(move |app| app.delete_version(&id, version)));
                            keep = false;
                        }
                    });
                }
            }
        });
        if modal.should_close() {
            keep = false;
        }
        if keep {
            self.dialog = Some(dialog);
        }
        if let Some(action) = next {
            action(self);
        }
    }

    /// Saves a diagram that's Unsaved as a version, whether or not it's open.
    pub fn save_unsaved(&mut self, id: &DiagramId, description: &str) {
        if self.open.as_ref().is_some_and(|o| o.record.meta.id == *id) {
            self.save_version(description);
            return;
        }
        let Ok(Some(record)) = self.store.get(id) else {
            return;
        };
        let description = Some(description.trim().to_owned()).filter(|d| !d.is_empty());
        if let Err(e) = self
            .worker
            .call(|reply| crate::worker::Request::SaveVersion {
                diagram: record.diagram,
                expected: record.revision,
                description,
                reply,
            })
        {
            self.outcome = Some(Outcome::error(format!(
                "The version couldn't be saved. {e}"
            )));
        }
    }

    /// Cmd+S, Cmd+Z, and Shift+Cmd+Z (or Ctrl+Y), unless typing in a field or viewing.
    pub fn shortcuts(&mut self, ctx: &egui::Context) {
        if !matches!(self.page, Page::Editor(_))
            || self.dialog.is_some()
            || self.open.as_ref().is_some_and(|o| o.editor.viewing())
        {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
            self.ask_save_version();
        }
        // A text field undoes its own typing; any other focus, such as the canvas's, doesn't
        // take the keys.
        if ctx.text_edit_focused() {
            return;
        }
        let (redo, undo) = ctx.input_mut(|i| {
            let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
                || i.consume_key(Modifiers::CTRL, Key::Y);
            let undo = i.consume_key(Modifiers::COMMAND, Key::Z);
            (redo, undo)
        });
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
    }
}
