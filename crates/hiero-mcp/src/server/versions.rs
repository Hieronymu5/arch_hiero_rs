//! Tools for saved versions, and for exporting a diagram as a file.

use super::{
    CallToolResult, ContentBlock, DiagramId, DiagramParams, DiagramTypeId, HieroServer, Parameters,
    Stamp, ToolResult, Value, diagram_with_sub_diagrams_to_zip, failure, json, json_result, ops,
    store_failure, text, tool, tool_router,
};
use hiero_core::file::SubDiagram;
use hiero_core::stored::StoredDiagram;
use rmcp::schemars;
use serde::Deserialize;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SaveVersionParams {
    pub id: String,
    /// An optional short description, at most 200 characters.
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RevertParams {
    pub id: String,
    pub version: i64,
    /// The new version's description. Defaults to "Reverted to vN".
    #[serde(default)]
    pub description: Option<String>,
    /// Revert even though the diagram has changes not saved as a version, losing them.
    #[serde(default)]
    pub discard_unsaved: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct VersionParams {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExportParams {
    pub id: String,
    /// "zip" (the diagram file), "svg", "drawio", or, for a sequence diagram, "dsl" (its
    /// js-sequence-diagrams DSL, a .txt file).
    pub format: String,
    /// A saved version to export instead of the current diagram.
    #[serde(default)]
    pub version: Option<i64>,
    /// Where to write the file. Required for zip; optional for svg, drawio, and dsl, which are
    /// also returned as text. Its extension must match the format.
    #[serde(default)]
    pub path: Option<String>,
    /// Replace a file that's already there.
    #[serde(default)]
    pub overwrite: bool,
}

/// The diagrams a zip holds, the diagram itself first, then each sub diagram with its parent's
/// id, as JSON, so an agent can tell what importing it brings back.
fn zip_contents(diagram: &StoredDiagram, subs: &[SubDiagram]) -> String {
    let held = |d: &StoredDiagram, parent: Option<&DiagramId>| {
        json!({
            "id": d.meta.id.as_str(),
            "name": d.meta.name,
            "type": d.meta.diagram_type.as_str(),
            "parentId": parent.map(DiagramId::as_str),
        })
    };
    let diagrams: Vec<_> = std::iter::once(held(diagram, None))
        .chain(subs.iter().map(|s| held(&s.diagram, Some(&s.parent))))
        .collect();
    serde_json::to_string_pretty(&json!({ "diagrams": diagrams })).unwrap_or_default()
}

#[tool_router(router = versions_router, vis = "pub(super)")]
impl HieroServer {
    #[tool(
        description = "Records the diagram as a new numbered version, with an optional short description. Links to deleted diagrams are dropped from its elements first. Does nothing if it already matches its latest version."
    )]
    pub async fn save_version(&self, Parameters(p): Parameters<SaveVersionParams>) -> ToolResult {
        if let Err(m) = hiero_core::history::validate_version_description(
            p.description.as_deref().unwrap_or_default(),
        ) {
            return Ok(failure(m));
        }
        let id = DiagramId(p.id);
        Ok(
            match self.with_store(|s| s.save_version(&id, p.description.as_deref())) {
                Ok(Some(v)) => text(format!("Saved as v{v}.")),
                Ok(None) => text("Already saved: the diagram matches its latest version."),
                Err(e) => store_failure(&e),
            },
        )
    }

    #[tool(
        description = "A diagram's saved versions, newest first: number, when it was saved, its description, and whether it matches the current diagram.",
        annotations(read_only_hint = true)
    )]
    pub async fn list_versions(&self, Parameters(p): Parameters<DiagramParams>) -> ToolResult {
        let id = DiagramId(p.id);
        Ok(match self.with_store(|s| s.list_versions(&id)) {
            Ok(list) => json_result(&Value::Array(
                list.into_iter()
                    .map(|v| json!({"version": v.version, "savedAt": v.saved_at, "description": v.description, "matchesCurrent": v.matches_current}))
                    .collect(),
            )),
            Err(e) => store_failure(&e),
        })
    }

    #[tool(
        description = "Reverts a diagram to a saved version by recording that version's content as a new version; later versions are kept. Refused when the diagram has changes not saved as a version, unless discard_unsaved is true (call save_version first instead).",
        annotations(destructive_hint = true)
    )]
    pub async fn revert_to_version(&self, Parameters(p): Parameters<RevertParams>) -> ToolResult {
        let id = DiagramId(p.id);
        let result = self.with_store(|store| {
            let status = store.status(&id)?;
            if !status.saved && !p.discard_unsaved {
                return Ok(Err(
                    "The diagram has changes that aren't saved as a version. Call save_version first, or pass discard_unsaved: true.".to_owned(),
                ));
            }
            store.revert_to_version(&id, p.version, p.description.as_deref()).map(Ok)
        });
        Ok(match result {
            Ok(Ok((_, v))) => text(format!("Reverted to v{}, recorded as v{v}.", p.version)),
            Ok(Err(m)) => failure(m),
            Err(e) => store_failure(&e),
        })
    }

    #[tool(
        description = "Deletes one saved version. Version numbers aren't reused. This can't be undone.",
        annotations(destructive_hint = true)
    )]
    pub async fn delete_version(&self, Parameters(p): Parameters<VersionParams>) -> ToolResult {
        let id = DiagramId(p.id);
        Ok(
            match self.with_store(|s| s.delete_version(&id, p.version)) {
                Ok(()) => text(format!("Deleted v{}.", p.version)),
                Err(e) => store_failure(&e),
            },
        )
    }

    #[tool(
        description = "Exports a diagram, or a saved version, as zip (the diagram file, to `path`), svg, drawio, or, for a sequence diagram, dsl (its participants and messages in js-sequence-diagrams DSL, as .txt: `Title:`, `participant`, then `A->B: text` for a call, `->>` for an asynchronous message, and `-->>` for a return) (returned as text, and written to `path` if given). A zip of the current diagram holds its sub diagrams too (the diagrams added from its elements, and theirs), which import_diagram brings back under it; the result lists the diagrams the zip holds (id, name, type, and parentId), the diagram itself first. A drawio file of the current diagram adds the diagrams its elements open (subDiagramId), then any of its sub diagrams none opens, as more pages, each such element linking to its page. A version's zip or drawio comes alone. A conceptual diagram's svg, and its drawio pages, have a legend to the right of the drawing, lined up with its bottom: what the solid (automated) and dashed (manual) lines and the colors of domains, applications, components, entities, and processes mean, the date of the export, and the version shown (\"Version 3\", or \"Draft after version 3\" when it has changed since). A deployed component diagram's have one too: what the colors of core components and internal and external dependencies mean, and the name of each tech stack logo the diagram shows. Links to deleted diagrams are left out. Won't replace a file unless overwrite is true.",
        annotations(read_only_hint = true)
    )]
    pub async fn export_diagram(&self, Parameters(p): Parameters<ExportParams>) -> ToolResult {
        let id = DiagramId(p.id);
        let diagram = self.with_store(|s| match p.version {
            Some(v) => s.get_version(&id, v),
            None => s.get(&id).map(|r| r.map(|r| r.diagram)),
        });
        let mut diagram = match diagram {
            Ok(Some(d)) => d,
            Ok(None) => {
                return Ok(failure(format!(
                    "There's no diagram “{id}” (or that version)."
                )));
            }
            Err(e) => return Ok(store_failure(&e)),
        };
        // Exports leave out links to diagrams that are gone.
        if let Err(e) = self.with_store(|s| s.drop_dead_links(&mut diagram.content)) {
            return Ok(store_failure(&e));
        }
        // The current diagram comes with its sub diagrams, and theirs; a saved version comes
        // alone, as it was.
        let subs = match p.version {
            Some(_) => Ok(Vec::new()),
            None => self.with_store(|s| s.sub_diagrams_to_export(&id, None)),
        };
        let subs = match subs {
            Ok(subs) => subs,
            Err(e) => return Ok(store_failure(&e)),
        };
        let sub_ids: Vec<DiagramId> = subs.iter().map(|s| s.diagram.meta.id.clone()).collect();
        // For the legend: today, and the version exported, or the one the diagram matches or
        // follows.
        let stamp = match p.version {
            Some(v) => Stamp::today(format!("Version {v}")),
            None => self.with_store(|s| s.export_stamp(&id)),
        };
        let t = ops(diagram.meta.diagram_type);
        let (bytes, extension, as_text) = match p.format.as_str() {
            "zip" => (
                diagram_with_sub_diagrams_to_zip(&diagram, &subs),
                "zip",
                None,
            ),
            "svg" => match t.to_svg(&diagram, Some(&stamp)) {
                Ok(s) => (s.clone().into_bytes(), "svg", Some(s)),
                Err(e) => return Ok(failure(e.0)),
            },
            "drawio" => match match p.version {
                // A saved version comes alone, as it was.
                Some(_) => t.to_drawio(&diagram, Some(&stamp)),
                None => hiero_registry::drawio_with_sub_diagrams(
                    &diagram,
                    Some(&stamp),
                    &sub_ids,
                    |id| {
                        self.with_store(|s| {
                            let diagram = s.get(id).ok().flatten()?.diagram;
                            Some((diagram, Some(s.export_stamp(id))))
                        })
                    },
                ),
            } {
                Ok(s) => (s.clone().into_bytes(), "drawio", Some(s)),
                Err(e) => return Ok(failure(e.0)),
            },
            "dsl" if diagram.meta.diagram_type == DiagramTypeId::Sequence => {
                match hiero_registry::sequence_dsl::write_stored(
                    &diagram.meta.name,
                    &diagram.content,
                ) {
                    Ok(s) => (s.clone().into_bytes(), "txt", Some(s)),
                    Err(e) => return Ok(failure(e.0)),
                }
            }
            "dsl" => return Ok(failure("Only a sequence diagram can be exported as DSL.")),
            _ => {
                return Ok(failure(
                    "The format must be \"zip\", \"svg\", \"drawio\", or, for a sequence diagram, \"dsl\".",
                ));
            }
        };
        let written = match &p.path {
            Some(path) => match Self::write_file(path, extension, p.overwrite, &bytes) {
                Ok(path) => Some(path),
                Err(m) => return Ok(failure(m)),
            },
            None if extension == "zip" => return Ok(failure("A path is needed to export a zip.")),
            None => None,
        };
        let mut blocks = Vec::new();
        if let Some(path) = written {
            blocks.push(ContentBlock::text(format!(
                "Wrote {} ({} bytes).",
                path.display(),
                bytes.len()
            )));
        }
        if extension == "zip" {
            blocks.push(ContentBlock::text(zip_contents(&diagram, &subs)));
        }
        if let Some(s) = as_text {
            blocks.push(ContentBlock::text(s));
        }
        Ok(CallToolResult::success(blocks))
    }
}
