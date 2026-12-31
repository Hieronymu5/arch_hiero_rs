//! Asks how to import a Structurizr workspace, in a modal dialog, as the prototype's
//! `structurizr-import-dialog` does: which views, filtered views as scenes or diagrams, dynamic
//! views as sequence or C4 diagrams, and, for a workspace that says where its elements are,
//! whether to keep its layout. It previews the diagrams it will make, in their tree, and what
//! won't come over as it was, as the choices change. Diagrams from an earlier import of the
//! same workspace are updated, unless the user asks for new copies. Closing it any other way
//! than Import, such as with Escape, imports nothing.

use std::collections::BTreeSet;

use egui::{RichText, Ui};
use hiero_core::model::DiagramId;
use hiero_core::stored::StoredDiagram;
use hiero_editor::fonts;
use hiero_editor::theme::{field_label, page_button};
use hiero_registry::DiagramFile;
use hiero_registry::import_files::WorkspaceSource;
use hiero_registry::structurizr_import::{
    ImportOptions, ImportableView, ViewKind, WorkspaceImport, importable_views, stable_ids,
    workspace_to_diagrams,
};
use hiero_store::Store;

use crate::ui_controls::error_text;

/// The choices that decide which diagrams an import makes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choices {
    /// The whole workspace as one C4 model, rather than a C4 diagram for each view.
    as_model: bool,
    chosen: BTreeSet<String>,
    filtered_as_diagrams: bool,
    dynamic_as_c4: bool,
    layout_from_json: bool,
}

/// The Structurizr import dialog's state, while it's open.
pub struct StructurizrImportForm {
    source: WorkspaceSource,
    views: Vec<ImportableView>,
    choices: Choices,
    /// Whether diagrams from an earlier import are updated, rather than copied.
    update: bool,
    /// When the dialog opened, which the diagrams are dated.
    now: String,
    /// The diagrams the choices make, or why there are none, and which of them are there
    /// already: worked out again when the choices change.
    preview: Option<(
        Choices,
        Result<WorkspaceImport, String>,
        BTreeSet<DiagramId>,
    )>,
}

/// What the dialog was closed with.
pub enum ImportChoice {
    /// Still open.
    Open,
    Cancel,
    /// Import these diagrams, with what wasn't imported as it was.
    Import {
        files: Box<DiagramFile>,
        report: Vec<String>,
        file_name: String,
    },
}

impl StructurizrImportForm {
    /// Asks how to import `source`, with every view chosen.
    pub fn new(source: WorkspaceSource) -> Self {
        let views = importable_views(&source.workspace);
        Self {
            choices: Choices {
                as_model: false,
                chosen: views.iter().map(|v| v.key.clone()).collect(),
                filtered_as_diagrams: false,
                dynamic_as_c4: false,
                layout_from_json: true,
            },
            views,
            source,
            update: true,
            now: hiero_core::model::now_rfc3339(),
            preview: None,
        }
    }

    /// The diagrams for the current choices, made with ids that update an earlier import's,
    /// or with new ones for copies.
    fn make(&self, copies: bool) -> Result<WorkspaceImport, String> {
        let workspace = &self.source.workspace;
        if self.choices.as_model {
            let mut model = hiero_registry::c4_model::workspace_to_model(
                workspace,
                &self.source.file_name,
                &self.now,
            )?;
            if copies {
                model.meta.id = DiagramId::new_v4();
            }
            return Ok(WorkspaceImport {
                files: DiagramFile {
                    diagram: model,
                    sub_diagrams: Vec::new(),
                },
                report: self
                    .source
                    .ignored
                    .iter()
                    .map(|field| format!("Fields ArchHiero doesn’t read were left out: {field}."))
                    .collect(),
            });
        }
        let options = ImportOptions {
            new_id: (!copies).then(|| {
                Box::new(stable_ids(workspace)) as hiero_registry::structurizr_import::NewId<'_>
            }),
            views: Some(self.choices.chosen.iter().cloned().collect()),
            filtered_as_diagrams: self.choices.filtered_as_diagrams,
            dynamic_as_c4: self.choices.dynamic_as_c4,
            layout_from_json: self.source.has_layout && self.choices.layout_from_json,
            ignored: self.source.ignored.clone(),
            ..ImportOptions::new(self.now.clone())
        };
        workspace_to_diagrams(workspace, options)
    }

    /// Works out the preview again when the choices have changed since.
    fn refresh(&mut self, store: &Store) {
        if self
            .preview
            .as_ref()
            .is_some_and(|(choices, _, _)| *choices == self.choices)
        {
            return;
        }
        let made = self.make(false);
        let existing = made
            .as_ref()
            .map(|m| {
                all(&m.files)
                    .map(|d| d.meta.id.clone())
                    .filter(|id| store.exists(id).unwrap_or(false))
                    .collect()
            })
            .unwrap_or_default();
        self.preview = Some((self.choices.clone(), made, existing));
    }

    fn has(&self, kind: ViewKind) -> bool {
        self.views.iter().any(|v| v.kind == kind)
    }

    /// The dialog's contents, and what it was closed with.
    pub fn ui(&mut self, ui: &mut Ui, store: &Store) -> ImportChoice {
        self.refresh(store);
        ui.heading(RichText::new("Import Structurizr workspace").font(fonts::bold(18.0)));
        ui.label(RichText::new(&self.source.file_name).weak());
        ui.add_space(8.0);
        field_label(ui, "Import as", false);
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.choices.as_model, false, "C4 diagrams, one for each view");
            ui.radio_value(&mut self.choices.as_model, true, "One C4 Model")
                .on_hover_text("The whole workspace, its views drawn from its model, which stays editable as a whole");
        });
        ui.add_space(6.0);
        if self.choices.as_model {
            return self.finish(ui, store);
        }

        field_label(ui, "Views", false);
        ui.horizontal(|ui| {
            if ui.small_button("All").clicked() {
                self.choices.chosen = self.views.iter().map(|v| v.key.clone()).collect();
            }
            if ui.small_button("None").clicked() {
                self.choices.chosen.clear();
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("structurizr-views")
            .max_height(130.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for view in &self.views {
                    let mut on = self.choices.chosen.contains(&view.key);
                    let label = format!("{} — {}", view.name, view.kind.label());
                    if ui.checkbox(&mut on, label).changed() {
                        if on {
                            self.choices.chosen.insert(view.key.clone());
                        } else {
                            self.choices.chosen.remove(&view.key);
                        }
                    }
                }
            });
        if self.has(ViewKind::Filtered) {
            ui.add_space(6.0);
            field_label(ui, "Filtered views", false);
            ui.horizontal(|ui| {
                ui.radio_value(
                    &mut self.choices.filtered_as_diagrams,
                    false,
                    "Scenes on the view they filter",
                );
                ui.radio_value(&mut self.choices.filtered_as_diagrams, true, "Diagrams");
            });
        }
        if self.has(ViewKind::Dynamic) {
            ui.add_space(6.0);
            field_label(ui, "Dynamic views", false);
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.choices.dynamic_as_c4, false, "Sequence diagrams");
                ui.radio_value(
                    &mut self.choices.dynamic_as_c4,
                    true,
                    "C4 diagrams with numbered steps",
                );
            });
        }
        if self.source.has_layout {
            ui.add_space(6.0);
            field_label(ui, "Layout", false);
            ui.horizontal(|ui| {
                ui.radio_value(
                    &mut self.choices.layout_from_json,
                    true,
                    "Where the workspace placed them",
                );
                ui.radio_value(
                    &mut self.choices.layout_from_json,
                    false,
                    "Laid out automatically",
                );
            });
        }
        self.finish(ui, store)
    }

    /// The preview, what won't come over as it was, and the buttons.
    #[allow(clippy::too_many_lines)]
    fn finish(&mut self, ui: &mut Ui, store: &Store) -> ImportChoice {
        self.refresh(store);
        let Some((_, made, existing)) = &self.preview else {
            return ImportChoice::Open;
        };
        let updating = if self.update {
            existing.clone()
        } else {
            BTreeSet::new()
        };
        if !existing.is_empty() {
            ui.add_space(6.0);
            ui.checkbox(
                &mut self.update,
                "Update the diagrams an earlier import of this workspace made",
            );
        }

        ui.add_space(10.0);
        field_label(ui, "Diagrams", false);
        let mut can_import = false;
        egui::ScrollArea::vertical()
            .id_salt("structurizr-preview")
            .max_height(150.0)
            .auto_shrink([false, true])
            .show(ui, |ui| match made {
                Ok(made) => {
                    can_import = true;
                    tree(ui, &made.files, &made.files.diagram, 0, &updating);
                }
                Err(message) => {
                    ui.label(error_text(ui, message));
                }
            });
        // What reading the files warned of, then what the conversion did.
        let report: Vec<String> = self
            .source
            .warnings
            .iter()
            .cloned()
            .chain(made.iter().flat_map(|m| m.report.iter().cloned()))
            .collect();
        if !report.is_empty() {
            ui.add_space(6.0);
            field_label(ui, "Not imported as it was", false);
            egui::ScrollArea::vertical()
                .id_salt("structurizr-report")
                .max_height(80.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for line in &report {
                        ui.label(RichText::new(line).weak().small());
                    }
                });
        }
        if let Ok(made) = made {
            let count = all(&made.files).count();
            let diagrams = if count == 1 {
                "1 diagram".to_owned()
            } else {
                format!("{count} diagrams")
            };
            let updated = updating.len();
            let summary = match updated {
                0 => diagrams,
                n if n == count && count == 1 => format!("{diagrams}, updated"),
                n if n == count => format!("{diagrams}, all updated"),
                n => format!("{diagrams}, {n} of them updated"),
            };
            ui.add_space(6.0);
            ui.label(summary);
        }

        ui.add_space(10.0);
        let mut choice = ImportChoice::Open;
        ui.horizontal(|ui| {
            if page_button(ui, "Cancel", false).clicked() {
                choice = ImportChoice::Cancel;
            }
            let import = ui.add_enabled_ui(can_import, |ui| page_button(ui, "Import", true));
            if import.inner.clicked() {
                // Copies get new ids; else those that update an earlier import's.
                match self.make(!self.update) {
                    Ok(made) => {
                        let mut report = self.source.warnings.clone();
                        report.extend(made.report);
                        choice = ImportChoice::Import {
                            files: Box::new(made.files),
                            report,
                            file_name: self.source.file_name.clone(),
                        };
                    }
                    Err(message) => {
                        self.preview = Some((self.choices.clone(), Err(message), BTreeSet::new()));
                    }
                }
            }
        });
        choice
    }
}

/// Every diagram in `files`, the top one first.
fn all(files: &DiagramFile) -> impl Iterator<Item = &StoredDiagram> {
    std::iter::once(&files.diagram).chain(files.sub_diagrams.iter().map(|s| &s.diagram))
}

/// `diagram` and those under it, indented by how deep they are.
fn tree(
    ui: &mut Ui,
    files: &DiagramFile,
    diagram: &StoredDiagram,
    depth: usize,
    updating: &BTreeSet<DiagramId>,
) {
    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 16.0);
        ui.label(&diagram.meta.name);
        let mut kind = diagram.meta.diagram_type.label().to_owned();
        if updating.contains(&diagram.meta.id) {
            kind.push_str(", updated");
        }
        ui.label(RichText::new(kind).weak().small());
    });
    for sub in files
        .sub_diagrams
        .iter()
        .filter(|s| s.parent == diagram.meta.id)
    {
        tree(ui, files, &sub.diagram, depth + 1, updating);
    }
}
