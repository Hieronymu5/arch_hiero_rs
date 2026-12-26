//! The History page: a diagram's saved versions.

use egui::{Align, Key, Layout, Modifiers, RichText, Ui};
use hiero_core::model::DiagramId;
use hiero_editor::theme::{page_button, row_button};

use super::grid::{GridLook, column_headers, ruled_grid_with};
use super::{TABLE_SCROLL_GAP, error_text};
use crate::app::{App, Dialog, ExportFormat, Outcome, Page};
use crate::format::date;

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
