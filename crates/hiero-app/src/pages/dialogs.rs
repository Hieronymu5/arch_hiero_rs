//! The dialogs over the pages: what each asks, and what it does once it's answered.

use egui::{Color32, Key, Ui};
use hiero_core::history::validate_version_description;
use hiero_core::model::DiagramId;
use hiero_editor::theme::{danger_button, page_button};

use super::about::{AboutChoice, about_dialog};
use super::error_text;
use crate::app::{App, Dialog};
use crate::structurizr_import::ImportChoice;

/// What's to become of a dialog.
enum Answer {
    /// It's still being answered.
    Stay,
    Close,
    /// It closes, and this is done.
    Act(Box<dyn FnOnce(&mut App)>),
}

impl Answer {
    fn act(action: impl FnOnce(&mut App) + 'static) -> Self {
        Self::Act(Box::new(action))
    }
}

/// The frame round a dialog.
fn frame(ctx: &egui::Context) -> egui::Frame {
    // Roomy, and set off from the page by the inputs' stronger border.
    let style = ctx.global_style();
    let colors = if style.visuals.dark_mode {
        hiero_editor::theme::DARK
    } else {
        hiero_editor::theme::LIGHT
    };
    egui::Frame::popup(&style)
        .inner_margin(24)
        .stroke(egui::Stroke::new(2.0, colors.input_border))
        // As the prototype's 0 12px 32px at 35% black.
        .shadow(egui::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(89),
        })
}

/// Asks before the diagram `id` is deleted, with its sub diagrams.
fn delete_diagram(ui: &mut Ui, id: &DiagramId, name: &str, sub_diagrams: usize) -> Answer {
    let mut answer = Answer::Stay;
    ui.heading("Delete diagram?");
    ui.label(match sub_diagrams {
        0 => format!(
            "“{name}”, everything on it, and its history will be deleted. \
            This can’t be undone."
        ),
        1 => format!(
            "“{name}” and its sub diagram, everything on them, and their history will be \
            deleted. This can’t be undone."
        ),
        n => format!(
            "“{name}” and its {n} sub diagrams, everything on them, and their history will be \
            deleted. This can’t be undone."
        ),
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if page_button(ui, "Cancel", false).clicked() {
            answer = Answer::Close;
        }
        if danger_button(ui, "Delete").clicked() {
            let (id, name) = (id.clone(), name.to_owned());
            answer = Answer::act(move |app| app.delete(&id, &name));
        }
    });
    answer
}

/// Asks for a description of the version being saved, `number`.
fn save_version(ui: &mut Ui, description: &mut String, number: i64, then_view: bool) -> Answer {
    let mut answer = Answer::Stay;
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
            answer = Answer::act(move |app| app.save_version_then(&text, then_view));
        }
        // From Save, ending editing without a version: the changes are kept,
        // as every change is, and the diagram stays a Draft.
        if then_view
            && page_button(ui, "Save as Draft", false)
                .on_hover_text(
                    "Keep the changes without adding a version to the history yet, and go back \
                    to viewing",
                )
                .clicked()
        {
            answer = Answer::act(App::save_as_draft);
        }
        if page_button(ui, "Cancel", false).clicked() {
            answer = Answer::Close;
        }
    });
    answer
}

/// Asks before the diagram `id` goes back to `version`, and for the descriptions of what's
/// recorded: its unsaved changes, if it has some, saved as version `number`, and the version
/// it goes back to.
fn revert(
    ui: &mut Ui,
    (id, version): (&DiagramId, i64),
    unsaved: bool,
    number: i64,
    save_description: &mut String,
    description: &mut String,
) -> Answer {
    let mut answer = Answer::Stay;
    ui.heading(format!("Revert to v{version}?"));
    ui.label(format!(
        "This records the content of v{version} as v{}.",
        if unsaved { number + 1 } else { number }
    ));
    if unsaved {
        ui.label(
            "Your current changes haven't been saved as a version. You can bring them back \
            with Undo until you quit the app, or save them first.",
        );
        ui.label("Description for the save (optional)");
        ui.add(egui::TextEdit::singleline(save_description).desired_width(f32::INFINITY));
    }
    ui.label("Description of the reverted version");
    ui.add(egui::TextEdit::singleline(description).desired_width(f32::INFINITY));
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if page_button(ui, "Cancel", false).clicked() {
            answer = Answer::Close;
        }
        if unsaved && page_button(ui, &format!("Save as v{number} first"), false).clicked() {
            let (id, version, save, text) = (
                id.clone(),
                version,
                save_description.clone(),
                description.clone(),
            );
            answer = Answer::act(move |app| {
                app.save_unsaved(&id, &save);
                app.revert(&id, version, &text);
            });
        }
        if page_button(ui, "Revert", true).clicked() {
            let (id, version, text) = (id.clone(), version, description.clone());
            answer = Answer::act(move |app| app.revert(&id, version, &text));
        }
    });
    answer
}

/// Asks before a version of the diagram `id` is deleted.
fn delete_version(ui: &mut Ui, id: &DiagramId, version: i64) -> Answer {
    let mut answer = Answer::Stay;
    ui.heading(format!("Delete v{version}?"));
    ui.label("This can’t be undone.");
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if page_button(ui, "Cancel", false).clicked() {
            answer = Answer::Close;
        }
        if danger_button(ui, "Delete").clicked() {
            let id = id.clone();
            answer = Answer::act(move |app| app.delete_version(&id, version));
        }
    });
    answer
}

impl App {
    /// Shows the dialog there is, if any, and does what it's answered with.
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let modal = egui::Modal::new(egui::Id::unique("dialog"))
            .frame(frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                self.dialog_ui(ui, &mut dialog)
            });
        let dismissed = modal.should_close();
        match modal.inner {
            Answer::Stay if !dismissed => self.dialog = Some(dialog),
            Answer::Stay | Answer::Close => {}
            Answer::Act(action) => action(self),
        }
    }

    /// What `dialog` holds.
    fn dialog_ui(&self, ui: &mut Ui, dialog: &mut Dialog) -> Answer {
        match dialog {
            Dialog::DeleteDiagram {
                id,
                name,
                sub_diagrams,
            } => delete_diagram(ui, id, name, *sub_diagrams),
            Dialog::SaveVersion {
                description,
                next,
                then_view,
            } => save_version(ui, description, *next, *then_view),
            Dialog::Revert {
                id,
                version,
                unsaved,
                next,
                save_description,
                description,
            } => revert(
                ui,
                (id, *version),
                *unsaved,
                *next,
                save_description,
                description,
            ),
            Dialog::StructurizrImport(form) => {
                ui.set_width(560.0);
                match form.ui(ui, &self.store) {
                    ImportChoice::Open => Answer::Stay,
                    ImportChoice::Cancel => Answer::Close,
                    ImportChoice::Import {
                        files,
                        report,
                        file_name,
                    } => Answer::act(move |app| app.import_files(*files, &file_name, &report)),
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
                    AboutChoice::Stay => Answer::Stay,
                    AboutChoice::Close => Answer::Close,
                    AboutChoice::Clear => {
                        let ctx = ui.ctx().clone();
                        Answer::act(move |app| app.clear_all_data(&ctx))
                    }
                }
            }
            Dialog::DeleteVersion { id, version } => delete_version(ui, id, *version),
        }
    }
}
