//! Exporting diagrams as files.

use super::{
    App, DiagramId, DiagramTypeId, Outcome, Stamp, StoredDiagram, diagram_with_sub_diagrams_to_zip,
    file_name,
};
use hiero_core::file::SubDiagram;
use hiero_store::Status;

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
                        let written = hiero_structurizr::dsl::writer::write_dsl(&export.workspace);
                        report.extend(written.warnings);
                        written.dsl.into_bytes()
                    } else {
                        hiero_structurizr::write_workspace_json(&export.workspace).into_bytes()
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Zip,
    Svg,
    Drawio,
    /// A C4 diagram and its sub diagrams, or a C4 model, as Structurizr DSL.
    StructurizrDsl,
    /// A C4 diagram and its sub diagrams, or a C4 model, as a Structurizr `workspace.json`,
    /// which holds where each element is.
    StructurizrJson,
    /// A sequence diagram in js-sequence-diagrams DSL.
    SequenceDsl,
}

impl ExportFormat {
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::StructurizrDsl => "dsl",
            Self::StructurizrJson => "json",
            Self::Svg => "svg",
            Self::Drawio => "drawio",
            Self::SequenceDsl => "txt",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Zip => "Diagram file (.zip)",
            Self::Svg => "SVG image (.svg)",
            Self::Drawio => "draw.io file (.drawio)",
            Self::StructurizrDsl => "Structurizr DSL (.dsl)",
            Self::StructurizrJson => "Structurizr workspace (.json)",
            Self::SequenceDsl => "js-sequence-diagrams DSL (.txt)",
        }
    }
}

/// How many things a Structurizr export couldn't hold as they're drawn, said after where it was
/// saved.
pub(super) fn not_as_drawn(count: usize) -> String {
    if count == 1 {
        " 1 thing wasn’t exported as drawn.".to_owned()
    } else {
        format!(" {count} things weren’t exported as drawn.")
    }
}

impl App {
    /// Exports a C4 model: as SVG, the view showing; as draw.io, every view, a page each; as
    /// Structurizr DSL or JSON, its workspace, as its DSL and JSON tabs show it.
    pub(super) fn export_model(
        &mut self,
        diagram: &StoredDiagram,
        name: &str,
        version: Option<i64>,
        format: ExportFormat,
    ) {
        use hiero_registry::c4_model::{model_drawio, model_dsl, source_workspace, workspace_of};
        let workspace = source_workspace(
            &workspace_of(diagram),
            &diagram.meta.name,
            diagram.meta.description.as_deref(),
        );
        let result: Result<(String, Vec<u8>, Vec<String>), String> = match format {
            ExportFormat::Svg => {
                // The view showing, when it's the current model's; else its context.
                let showing = (version.is_none())
                    .then(|| {
                        self.open
                            .as_mut()
                            .filter(|o| o.record.meta.id == diagram.meta.id)
                            .and_then(|o| o.editor.as_any_mut())
                            .and_then(|a| a.downcast_mut::<crate::c4_model::ModelEditor>())
                            .and_then(|m| m.drawn().map(|d| d.diagram.clone()))
                    })
                    .flatten();
                let drawn = showing.or_else(|| {
                    let choice = hiero_structurizr::model::views::all_views(&workspace)
                        .into_iter()
                        .next()?;
                    hiero_registry::c4_model::model_view(
                        &workspace,
                        &choice,
                        &diagram.meta.updated_at,
                    )
                    .map(|d| d.diagram)
                });
                match drawn {
                    Some(view) => hiero_registry::ops(DiagramTypeId::C4)
                        .to_svg(&view, None)
                        .map(|svg| (view.meta.name.clone(), svg.into_bytes(), Vec::new()))
                        .map_err(|e| e.0),
                    None => Err("The model has no views to export yet.".to_owned()),
                }
            }
            ExportFormat::Drawio => model_drawio(&workspace, &diagram.meta.updated_at)
                .map(|file| (name.to_owned(), file.into_bytes(), Vec::new()))
                .map_err(|e| e.0),
            ExportFormat::StructurizrDsl => {
                let (dsl, warnings) = model_dsl(&workspace);
                Ok((name.to_owned(), dsl.into_bytes(), warnings))
            }
            ExportFormat::StructurizrJson => Ok((
                name.to_owned(),
                hiero_structurizr::write_workspace_json(&workspace).into_bytes(),
                Vec::new(),
            )),
            ExportFormat::Zip | ExportFormat::SequenceDsl => return,
        };
        match result {
            Ok((file, bytes, report)) => {
                self.save_file(&file, format.extension(), &bytes);
                if !report.is_empty()
                    && let Some(Outcome { message, .. }) = self.outcome.as_mut()
                    && message.starts_with("Saved ")
                {
                    message.push_str(&not_as_drawn(report.len()));
                }
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "The model couldn't be exported. {e}"
                )));
            }
        }
    }

    /// The stamp for the legend of an export of a diagram as it is now: today, and the
    /// version it matches or follows.
    pub(super) fn export_stamp(&self, id: &DiagramId) -> Stamp {
        let status = match self.open.as_ref().filter(|o| o.record.meta.id == *id) {
            Some(open) => Some(open.status),
            None => self.store.status(id).ok(),
        };
        Stamp::today(status.map_or_else(|| "Draft".into(), Status::version_text))
    }

    /// The sub diagrams in `tree` as they are now, each under its parent, with links to
    /// diagrams that are gone left out.
    pub(super) fn sub_diagrams_to_export(
        &self,
        tree: &[(DiagramId, DiagramId)],
    ) -> Result<Vec<SubDiagram>, String> {
        tree.iter()
            .filter_map(|(id, parent)| Some((self.current(id)?, parent)))
            .map(|(mut diagram, parent)| {
                self.store
                    .drop_dead_links(&mut diagram.content)
                    .map_err(|e| e.to_string())?;
                Ok(SubDiagram {
                    parent: parent.clone(),
                    diagram,
                })
            })
            .collect()
    }
}
