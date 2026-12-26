//! Tools for Structurizr workspaces: exporting C4 diagrams to one, and importing one.

use super::{
    BTreeMap, CallToolResult, ContentBlock, DiagramId, DiagramTypeId, HieroServer, Parameters,
    PathBuf, ToolResult, Value, failure, json, json_result, store_failure, text, tool, tool_router,
};
use hiero_core::stored::StoredDiagram;
use rmcp::schemars;
use serde::Deserialize;

#[tool_router(router = structurizr_router, vis = "pub(super)")]
impl HieroServer {
    #[tool(
        description = "Exports a C4 diagram and its sub diagrams, and theirs, as one Structurizr workspace: one model of all they draw, and a view for each, a dynamic view for each dynamic C4 diagram and sequence diagram. Elements on several diagrams with the same modelId, or the same kind and name in the same place, are one element. format \"dsl\" returns workspace.dsl, with automatic layout on every view, as it holds no positions; \"json\" returns workspace.json, with where each element is; \"zip\" writes both to `path`, as the app's Structurizr export does, the DSL without automatic layout so Structurizr takes the layout from the JSON. Also returns what wasn't exported as drawn."
    )]
    pub async fn export_structurizr(
        &self,
        Parameters(p): Parameters<StructurizrExportParams>,
    ) -> ToolResult {
        use hiero_registry::structurizr_export::{diagrams_to_workspace, structurizr_export};
        let id = DiagramId(p.id.clone());
        let mut diagram = match self.with_store(|s| s.get(&id).map(|r| r.map(|r| r.diagram))) {
            Ok(Some(d)) => d,
            Ok(None) => return Ok(failure(format!("There's no diagram “{id}”."))),
            Err(e) => return Ok(store_failure(&e)),
        };
        if diagram.meta.diagram_type == DiagramTypeId::C4Model {
            return Ok(self.export_model_structurizr(&diagram, &p));
        }
        if diagram.meta.diagram_type != DiagramTypeId::C4 {
            return Ok(failure(
                "Only a C4 diagram or a C4 model can be exported as a Structurizr workspace.",
            ));
        }
        // Exports leave out links to diagrams that are gone.
        if let Err(e) = self.with_store(|s| s.drop_dead_links(&mut diagram.content)) {
            return Ok(store_failure(&e));
        }
        let subs = match self.with_store(|s| s.sub_diagrams_to_export(&id, None)) {
            Ok(subs) => subs,
            Err(e) => return Ok(store_failure(&e)),
        };
        let files = hiero_registry::DiagramFile {
            diagram,
            sub_diagrams: subs,
        };
        let (bytes, extension, as_text, report) = match p.format.as_str() {
            "zip" => {
                if p.path.is_none() {
                    return Ok(failure("A zip needs a path to be written to."));
                }
                let now = hiero_core::model::now_rfc3339();
                let today = now.get(..10).unwrap_or(&now).to_owned();
                let export = structurizr_export(&files, &today);
                (export.zip, "zip", None, export.report)
            }
            "dsl" => {
                let made = diagrams_to_workspace(&files, true);
                let written = hiero_structurizr::dsl::write_dsl(&made.workspace);
                let mut report = made.report;
                report.extend(written.warnings);
                (
                    written.dsl.clone().into_bytes(),
                    "dsl",
                    Some(written.dsl),
                    report,
                )
            }
            "json" => {
                let made = diagrams_to_workspace(&files, false);
                let json = hiero_structurizr::write_workspace_json(&made.workspace);
                (json.clone().into_bytes(), "json", Some(json), made.report)
            }
            _ => return Ok(failure("The format must be \"dsl\", \"json\", or \"zip\".")),
        };
        let written = match &p.path {
            Some(path) => match Self::write_file(path, extension, p.overwrite, &bytes) {
                Ok(path) => Some(path),
                Err(m) => return Ok(failure(m)),
            },
            None => None,
        };
        let mut blocks = vec![ContentBlock::text(
            serde_json::to_string_pretty(&json!({
                "written": written.map(|w| w.display().to_string()),
                "bytes": bytes.len(),
                "report": report,
            }))
            .unwrap_or_default(),
        )];
        if let Some(text) = as_text {
            blocks.push(ContentBlock::text(text));
        }
        Ok(CallToolResult::success(blocks))
    }

    #[tool(
        description = "Imports a Structurizr workspace (its workspace.dsl or workspace.json, by path or text, or a .zip holding one) as a tree of diagrams, as the app's Import Diagram does: a C4 diagram for each view (the system landscape at the top, each system's context view under it, its container view under that, and each container's component view under that, each element linking to the diagram that details it), dynamic views as sequence diagrams or dynamic C4 diagrams, and filtered views as scenes or diagrams. Elements keep their Structurizr tags, links, properties, perspectives, and styles' shapes and colors. Importing the same workspace again updates the diagrams it made, unless copies is true. Icons and themes on the web aren't fetched; scripts and plugins in a DSL aren't run, and a DSL using them is refused. Returns the diagrams made, the top one first, and what wasn't imported as it was."
    )]
    pub async fn import_structurizr(
        &self,
        Parameters(p): Parameters<StructurizrImportParams>,
    ) -> ToolResult {
        use hiero_registry::import_files::{ImportSource, read_import_files};
        use hiero_registry::structurizr_import::{
            ImportOptions, stable_ids, workspace_to_diagrams,
        };
        let files = match (&p.path, &p.text) {
            (Some(path), None) => {
                let name = PathBuf::from(path)
                    .file_name()
                    .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
                match std::fs::read(path) {
                    Ok(bytes) => vec![(name, bytes)],
                    Err(e) => return Ok(failure(format!("{path} couldn’t be read: {e}."))),
                }
            }
            (None, Some(text)) => {
                let name = if text.trim_start().starts_with('{') {
                    "workspace.json"
                } else {
                    "workspace.dsl"
                };
                vec![(name.to_owned(), text.clone().into_bytes())]
            }
            _ => return Ok(failure("Give either path or text.")),
        };
        let source = match read_import_files(&files) {
            Ok(ImportSource::Workspace(source)) => source,
            Ok(ImportSource::Diagram(..)) => {
                return Ok(failure(
                    "That's an Arch Hiero diagram file: import it with import_diagram.",
                ));
            }
            Err(m) => return Ok(failure(m)),
        };
        let choice = |value: &Option<String>, default: &str, other: &str| -> Result<bool, String> {
            match value.as_deref() {
                None => Ok(false),
                Some(v) if v == default => Ok(false),
                Some(v) if v == other => Ok(true),
                Some(v) => Err(format!("“{v}” must be \"{default}\" or \"{other}\".")),
            }
        };
        let (filtered, dynamic, auto) = match (
            choice(&p.filtered, "scenes", "diagrams"),
            choice(&p.dynamic, "sequence", "c4"),
            choice(&p.layout, "json", "auto"),
        ) {
            (Ok(f), Ok(d), Ok(a)) => (f, d, a),
            (Err(m), _, _) | (_, Err(m), _) | (_, _, Err(m)) => return Ok(failure(m)),
        };
        let workspace = &source.workspace;
        if p.as_model {
            let mut model = match hiero_registry::c4_model::workspace_to_model(
                workspace,
                &source.file_name,
                &hiero_core::model::now_rfc3339(),
            ) {
                Ok(m) => m,
                Err(m) => return Ok(failure(m)),
            };
            if p.copies {
                model.meta.id = DiagramId::new_v4();
            }
            return Ok(
                match self.with_store(|s| s.import_with_sub_diagrams(&model, &[])) {
                    Ok(imported) => json_result(&json!({
                        "file": source.file_name,
                        "diagrams": imported.iter().map(|i| json!({
                            "id": i.record.diagram.meta.id.0,
                            "name": i.record.diagram.meta.name,
                            "type": "c4-model",
                            "updated": i.replaced,
                        })).collect::<Vec<_>>(),
                        "report": source.warnings,
                    })),
                    Err(e) => store_failure(&e),
                },
            );
        }
        let options = ImportOptions {
            new_id: (!p.copies).then(|| {
                Box::new(stable_ids(workspace)) as hiero_registry::structurizr_import::NewId<'_>
            }),
            views: p.views.clone(),
            filtered_as_diagrams: filtered,
            dynamic_as_c4: dynamic,
            layout_from_json: !auto,
            ignored: source.ignored.clone(),
            ..ImportOptions::new(hiero_core::model::now_rfc3339())
        };
        let made = match workspace_to_diagrams(workspace, options) {
            Ok(made) => made,
            Err(m) => return Ok(failure(m)),
        };
        let parent_of: BTreeMap<String, String> = made
            .files
            .sub_diagrams
            .iter()
            .map(|s| (s.diagram.meta.id.0.clone(), s.parent.0.clone()))
            .collect();
        Ok(
            match self.with_store(|s| {
                s.import_with_sub_diagrams(&made.files.diagram, &made.files.sub_diagrams)
            }) {
                Ok(imported) => {
                    let diagrams: Vec<Value> = imported
                        .iter()
                        .map(|i| {
                            let d = &i.record.diagram;
                            json!({
                                "id": d.meta.id.0,
                                "name": d.meta.name,
                                "type": d.meta.diagram_type.as_str(),
                                "parentId": parent_of.get(&d.meta.id.0),
                                "updated": i.replaced,
                            })
                        })
                        .collect();
                    let mut report = source.warnings.clone();
                    report.extend(made.report.iter().cloned());
                    text(
                        serde_json::to_string_pretty(&json!({
                            "file": source.file_name,
                            "diagrams": diagrams,
                            "report": report,
                        }))
                        .unwrap_or_default(),
                    )
                }
                Err(e) => store_failure(&e),
            },
        )
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StructurizrExportParams {
    /// A C4 diagram's id: it's exported with its sub diagrams, and theirs.
    pub id: String,
    /// "dsl": workspace.dsl, every view laying itself out, as it holds no positions, returned as
    /// text; "json": workspace.json, with where each element is, returned as text; "zip": both,
    /// as the app's Structurizr export saves them, written to `path`.
    pub format: String,
    /// Where to write the file. Required for zip. Its extension must match the format.
    #[serde(default)]
    pub path: Option<String>,
    /// Replace a file that's already there.
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StructurizrImportParams {
    /// A Structurizr workspace.dsl or workspace.json, or a .zip holding one (a DSL in a zip can
    /// include the zip's other files, and takes its layout from a workspace.json beside it).
    /// Give this or `text`.
    #[serde(default)]
    pub path: Option<String>,
    /// The text of a Structurizr workspace.dsl, or of a workspace.json (text starting with
    /// "{"). A DSL given as text can't include other files. Give this or `path`.
    #[serde(default)]
    pub text: Option<String>,
    /// The keys of the views to import; every view when left out.
    #[serde(default)]
    pub views: Option<Vec<String>>,
    /// "scenes" (the default): filtered views as scenes on the diagram they filter;
    /// "diagrams": as diagrams of their own, under it.
    #[serde(default)]
    pub filtered: Option<String>,
    /// "sequence" (the default): dynamic views as sequence diagrams; "c4": as dynamic C4
    /// diagrams with numbered steps.
    #[serde(default)]
    pub dynamic: Option<String>,
    /// "json" (the default): elements where the workspace placed them, when it placed them;
    /// "auto": every view laid out automatically.
    #[serde(default)]
    pub layout: Option<String>,
    /// Add new diagrams, rather than updating those an earlier import of the same workspace
    /// made.
    #[serde(default)]
    pub copies: bool,
    /// Import the whole workspace as one C4 model, whose views are drawn from its model,
    /// rather than a C4 diagram for each view. `views`, `filtered`, `dynamic`, and `layout`
    /// don't apply.
    #[serde(default)]
    pub as_model: bool,
}

impl HieroServer {
    /// A C4 model's workspace exported to Structurizr, as `export_structurizr` asks.
    pub(super) fn export_model_structurizr(
        &self,
        diagram: &StoredDiagram,
        p: &StructurizrExportParams,
    ) -> CallToolResult {
        let workspace = hiero_registry::c4_model::source_workspace(
            &hiero_registry::c4_model::workspace_of(diagram),
            &diagram.meta.name,
            diagram.meta.description.as_deref(),
        );
        let shown = hiero_structurizr::model::views::as_shown(&workspace);
        let (bytes, extension, as_text, report) = match p.format.as_str() {
            "zip" => {
                if p.path.is_none() {
                    return failure("A zip needs a path to be written to.");
                }
                let now = hiero_core::model::now_rfc3339();
                let today = now.get(..10).unwrap_or(&now).to_owned();
                let (zip, report) = hiero_registry::c4_model::model_structurizr_export(
                    &workspace,
                    &diagram.meta.name,
                    &today,
                );
                (zip, "zip", None, report)
            }
            "dsl" => {
                let written = hiero_structurizr::dsl::write_dsl(&shown);
                (
                    written.dsl.clone().into_bytes(),
                    "dsl",
                    Some(written.dsl),
                    written.warnings,
                )
            }
            "json" => {
                let json = hiero_structurizr::write_workspace_json(&shown);
                (json.clone().into_bytes(), "json", Some(json), Vec::new())
            }
            _ => return failure("The format must be \"dsl\", \"json\", or \"zip\"."),
        };
        let written = match &p.path {
            Some(path) => match Self::write_file(path, extension, p.overwrite, &bytes) {
                Ok(path) => Some(path.display().to_string()),
                Err(m) => return failure(m),
            },
            None => None,
        };
        let mut blocks = vec![ContentBlock::text(
            serde_json::to_string_pretty(
                &json!({"written": written, "bytes": bytes.len(), "report": report}),
            )
            .unwrap_or_default(),
        )];
        if let Some(text) = as_text {
            blocks.push(ContentBlock::text(text));
        }
        CallToolResult::success(blocks)
    }
}
