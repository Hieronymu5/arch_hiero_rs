//! Exporting diagrams as files.

use super::{
    App, DiagramId, DiagramTypeId, ExportFormat, Outcome, Stamp, StoredDiagram,
    diagram_with_sub_diagrams_to_zip, file_name, not_as_drawn,
};

impl App {
    /// Asks where to save `bytes`, starting with `name`.
    pub(super) fn save_file(&mut self, name: &str, extension: &str, bytes: &[u8]) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(file_name(name, extension))
            .add_filter(extension, &[extension])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                let shown = path
                    .file_name()
                    .map_or_else(String::new, |f| f.to_string_lossy().into_owned());
                self.outcome = Some(Outcome::ok(format!("Saved {shown}.")));
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!("The file couldn't be saved. {e}")));
            }
        }
    }

    pub(super) fn current(&self, id: &DiagramId) -> Option<StoredDiagram> {
        if let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *id) {
            return Some(open.record.clone());
        }
        self.store.get(id).ok().flatten().map(|r| r.diagram)
    }

    pub fn export(&mut self, id: &DiagramId, version: Option<i64>, format: ExportFormat) {
        let diagram = match version {
            Some(v) => self.store.get_version(id, v).ok().flatten(),
            None => self.current(id),
        };
        let Some(mut diagram) = diagram else {
            self.outcome = Some(Outcome::error("That diagram doesn't exist."));
            return;
        };
        // Exports leave out links to diagrams that are gone.
        if let Err(e) = self.store.drop_dead_links(&mut diagram.content) {
            self.outcome = Some(Outcome::error(format!(
                "The diagram couldn't be exported. {e}"
            )));
            return;
        }
        let name = match version {
            Some(v) => format!("{} v{v}", diagram.meta.name),
            None => diagram.meta.name.clone(),
        };
        // The current diagram comes with its sub diagrams, and theirs; a saved version comes
        // alone, as it was.
        let tree = match version {
            Some(_) => Vec::new(),
            None => self.store.sub_diagram_tree(id).unwrap_or_default(),
        };
        // For the legend: today, and the version exported, or the one the diagram matches or
        // follows.
        let stamp = match version {
            Some(v) => Stamp::today(format!("Version {v}")),
            None => self.export_stamp(id),
        };
        let ops = hiero_registry::ops(diagram.meta.diagram_type);
        // What a Structurizr export couldn't hold as drawn.
        let mut report: Vec<String> = Vec::new();
        // A C4 model's exports are of its workspace: its views, drawn from it.
        if diagram.meta.diagram_type == DiagramTypeId::C4Model && format != ExportFormat::Zip {
            self.export_model(&diagram, &name, version, format);
            return;
        }
        let result: Result<Vec<u8>, String> = match format {
            // One workspace of the diagram and its sub diagrams: as DSL, every view laid out
            // automatically, as it holds no positions; as JSON, with where each element is.
            ExportFormat::StructurizrDsl | ExportFormat::StructurizrJson => {
                self.sub_diagrams_to_export(&tree).map(|subs| {
                    let dsl = format == ExportFormat::StructurizrDsl;
                    let export = hiero_registry::structurizr_export::diagrams_to_workspace(
                        &hiero_registry::DiagramFile {
                            diagram: diagram.clone(),
                            sub_diagrams: subs,
                        },
                        dsl,
                    );
                    report = export.report;
                    if dsl {
                        let written =
                            hiero_core::structurizr::dsl::writer::write_dsl(&export.workspace);
                        report.extend(written.warnings);
                        written.dsl.into_bytes()
                    } else {
                        hiero_core::structurizr::write_workspace_json(&export.workspace)
                            .into_bytes()
                    }
                })
            }
            ExportFormat::Zip => self
                .sub_diagrams_to_export(&tree)
                .map(|subs| diagram_with_sub_diagrams_to_zip(&diagram, &subs)),
            ExportFormat::SequenceDsl => {
                hiero_registry::sequence_dsl::write_stored(&diagram.meta.name, &diagram.content)
                    .map(String::into_bytes)
                    .map_err(|e| e.0)
            }
            ExportFormat::Svg => ops
                .to_svg(&diagram, Some(&stamp))
                .map(String::into_bytes)
                .map_err(|e| e.0),
            // The current diagram comes with the diagrams its elements open, and its sub
            // diagrams, as more pages; a saved version comes alone, as it was.
            ExportFormat::Drawio => match version {
                Some(_) => ops.to_drawio(&diagram, Some(&stamp)),
                None => {
                    let subs: Vec<DiagramId> = tree.iter().map(|(id, _)| id.clone()).collect();
                    hiero_registry::drawio_with_sub_diagrams(&diagram, Some(&stamp), &subs, |id| {
                        Some((self.current(id)?, Some(self.export_stamp(id))))
                    })
                }
            }
            .map(String::into_bytes)
            .map_err(|e| e.0),
        };
        match result {
            Ok(bytes) => {
                self.save_file(&name, format.extension(), &bytes);
                if !report.is_empty()
                    && let Some(Outcome { message, .. }) = self.outcome.as_mut()
                    && message.starts_with("Saved ")
                {
                    message.push_str(&not_as_drawn(report.len()));
                }
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "The diagram couldn't be exported. {e}"
                )));
            }
        }
    }
}
