//! The MCP tools and resources: diagrams read and edited through each diagram type's own
//! rules, versions, and import and export.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use hiero_core::export::drawio::Stamp;
use hiero_core::file::{diagram_to_json, diagram_with_sub_diagrams_to_zip};
use hiero_core::model::{
    DiagramId, DiagramTypeId, LineWeight, validate_description, validate_name,
};
use hiero_registry::{EditOp, ops, types};
use hiero_store::{Store, StoreError};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, ListResourcesResult, PaginatedRequestParams,
    ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, Resource,
    ResourceContents, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;
use serde_json::{Value, json};

/// What the server tells agents about using it.
pub fn instructions() -> String {
    let types: Vec<&str> = DiagramTypeId::ALL.iter().map(|t| t.label()).collect();
    INSTRUCTIONS.replace("{types}", &types.join(", "))
}

/// `{types}` is where the types' names go.
const INSTRUCTIONS: &str = "Arch Hiero keeps architecture diagrams ({types}; a C4 diagram's subtype says whether it's a context, container, or component diagram, and a C4 Model keeps a whole Structurizr workspace, changed with edit_c4_model and the other c4_model tools) in a local database that the Arch Hiero app also uses; changes you make show up in the app live and can be undone there. Before editing, call list_diagram_types to learn each type's kinds of element, what they can contain and connect to, and their properties, and read the arch-hiero://types/{type} resource for the full rules. Every edit goes through the type's own rules (for example, zones fill networks and layers stack), so positions you give may be adjusted. Batch related changes into one edit_diagram call; a batch is all or nothing and names the edit that failed and why. Before large changes, call save_version with a description such as \"Before agent edits\" so the user can go back. Your edits leave the diagram a Draft until a version is saved, which makes it a Release. delete_diagram, revert_to_version, and delete_version are destructive.";

/// What every type shares, served after each type's own spec, which leaves it out.
const SHARED_SPEC: &str = include_str!("../../../docs/diagrams/shared.md");

/// Each type's spec, served as a resource: one for every type, as its length makes sure.
const SPECS: [(DiagramTypeId, &str); DiagramTypeId::ALL.len()] = [
    (
        DiagramTypeId::Conceptual,
        include_str!("../../../docs/diagrams/conceptual.md"),
    ),
    (
        DiagramTypeId::Physical,
        include_str!("../../../docs/diagrams/physical.md"),
    ),
    (
        DiagramTypeId::DeployedComponent,
        include_str!("../../../docs/diagrams/deployed-component.md"),
    ),
    (
        DiagramTypeId::C4,
        include_str!("../../../docs/diagrams/c4.md"),
    ),
    (
        DiagramTypeId::Flowchart,
        include_str!("../../../docs/diagrams/flowchart.md"),
    ),
    (
        DiagramTypeId::Sequence,
        include_str!("../../../docs/diagrams/sequence.md"),
    ),
    (
        DiagramTypeId::HighLevelConceptual,
        include_str!("../../../docs/diagrams/high-level-conceptual.md"),
    ),
    (
        DiagramTypeId::C4Model,
        include_str!("../../../docs/diagrams/c4-model.md"),
    ),
    (
        DiagramTypeId::Archimate,
        include_str!("../../../docs/diagrams/archimate.md"),
    ),
    (
        DiagramTypeId::Erd,
        include_str!("../../../docs/diagrams/erd.md"),
    ),
];

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DiagramParams {
    /// The diagram's id, from list_diagrams.
    pub id: String,
}

/// The MCP server.
#[derive(Clone)]
pub struct HieroServer {
    store: Arc<Mutex<Store>>,
    tool_router: ToolRouter<Self>,
}

fn text(value: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(value.into())])
}

fn json_result(value: &Value) -> CallToolResult {
    text(serde_json::to_string_pretty(value).unwrap_or_default())
}

/// A failure the agent should read and act on, rather than a protocol error.
fn failure(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.into())])
}

fn store_failure(e: &StoreError) -> CallToolResult {
    match e {
        StoreError::Conflict => failure(
            "The diagram changed since you read it (perhaps in the app). Call get_diagram again and redo your change.",
        ),
        other => failure(other.to_string()),
    }
}

type ToolResult = Result<CallToolResult, ErrorData>;

impl HieroServer {
    pub fn new(store: Store) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            tool_router: Self::import_router()
                + Self::diagrams_router()
                + Self::versions_router()
                + Self::structurizr_router()
                + Self::c4_model_router(),
        }
    }

    fn with_store<T>(&self, f: impl FnOnce(&mut Store) -> T) -> T {
        let mut store = self
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut store)
    }

    /// A diagram as agents see it: the file's JSON, its revision and status, and where each
    /// element is laid out.
    fn describe(&self, id: &DiagramId) -> Result<Value, CallToolResult> {
        self.with_store(|store| {
            let record = store
                .get(id)
                .map_err(|e| store_failure(&e))?
                .ok_or_else(|| failure(format!("There's no diagram “{id}”.")))?;
            let status = store.status(id).map_err(|e| store_failure(&e))?;
            let layout = ops(record.diagram.meta.diagram_type)
                .layout(&record.diagram)
                .map(|items| {
                    items
                        .into_iter()
                        .map(|(id, r)| json!({"id": id, "x": r.x, "y": r.y, "width": r.width, "height": r.height}))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(json!({
                "revision": record.revision,
                "status": status.label(),
                "saved": status.saved,
                "latestVersion": status.latest,
                "diagram": diagram_to_json(&record.diagram),
                "layout": layout,
            }))
        })
    }

    fn write_file(
        path: &str,
        extension: &str,
        overwrite: bool,
        bytes: &[u8],
    ) -> Result<PathBuf, String> {
        let path = PathBuf::from(path);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        if !ext.eq_ignore_ascii_case(extension) {
            return Err(format!("The path must end in .{extension}."));
        }
        if path.exists() && !overwrite {
            return Err(format!(
                "{} already exists. Pass overwrite: true to replace it.",
                path.display()
            ));
        }
        std::fs::write(&path, bytes)
            .map_err(|e| format!("{} couldn't be written: {e}", path.display()))?;
        Ok(path)
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for HieroServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_instructions(instructions())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let mut resources: Vec<Resource> = SPECS
            .iter()
            .map(|(t, _)| {
                Resource::new(
                    format!("arch-hiero://types/{}", t.as_str()),
                    format!("{} diagram spec", t.label()),
                )
                .with_mime_type("text/markdown")
            })
            .collect();
        for t in types() {
            for prop in t.long_prop_values().keys() {
                resources.push(
                    Resource::new(
                        format!("arch-hiero://types/{}/{prop}", t.id().as_str()),
                        format!("{} diagram {prop} values", t.label()),
                    )
                    .with_mime_type("text/markdown"),
                );
            }
        }
        let list = self.with_store(|s| s.list()).unwrap_or_default();
        for s in list {
            let id = s.meta.id.as_str();
            resources.push(
                Resource::new(format!("arch-hiero://diagrams/{id}"), s.meta.name.clone())
                    .with_description(format!("{} diagram, as JSON", s.meta.diagram_type.label()))
                    .with_mime_type("application/json"),
            );
            resources.push(
                Resource::new(
                    format!("arch-hiero://diagrams/{id}.svg"),
                    format!("{} (SVG)", s.meta.name),
                )
                .with_mime_type("image/svg+xml"),
            );
        }
        Ok(ListResourcesResult::with_all_items(resources))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let uri = request.uri.clone();
        let not_found = || ErrorData::invalid_params(format!("There's no resource {uri}."), None);
        if let Some(t) = uri.strip_prefix("arch-hiero://types/") {
            // A prop's values, too many to give with the type's others.
            if let Some((t, prop)) = t.split_once('/') {
                let list = DiagramTypeId::parse(t)
                    .and_then(|t| hiero_registry::reference::long_values(ops(t), prop))
                    .ok_or_else(not_found)?;
                return Ok(ReadResourceResult::new(vec![ResourceContents::text(
                    list,
                    uri.clone(),
                )])
                .into());
            }
            let spec = SPECS
                .iter()
                .find(|(id, _)| id.as_str() == t)
                .ok_or_else(not_found)?;
            return Ok(ReadResourceResult::new(vec![ResourceContents::text(
                format!("{}\n{SHARED_SPEC}", spec.1),
                uri.clone(),
            )])
            .into());
        }
        let rest = uri
            .strip_prefix("arch-hiero://diagrams/")
            .ok_or_else(not_found)?;
        let parts: Vec<&str> = rest.split('/').collect();
        let body = match parts.as_slice() {
            [id] if id.to_ascii_lowercase().ends_with(".svg") => {
                let id = DiagramId(id.trim_end_matches(".svg").to_owned());
                let diagram = self
                    .with_store(|s| s.get(&id))
                    .ok()
                    .flatten()
                    .ok_or_else(not_found)?;
                ops(diagram.diagram.meta.diagram_type)
                    .to_svg(&diagram.diagram, None)
                    .map_err(|e| ErrorData::internal_error(e.0, None))?
            }
            [id] => {
                let value = self
                    .describe(&DiagramId((*id).to_owned()))
                    .map_err(|_| not_found())?;
                serde_json::to_string_pretty(&value).unwrap_or_default()
            }
            [id, "versions", n] => {
                let version: i64 = n.parse().map_err(|_| not_found())?;
                let d = self
                    .with_store(|s| s.get_version(&DiagramId((*id).to_owned()), version))
                    .ok()
                    .flatten()
                    .ok_or_else(not_found)?;
                serde_json::to_string_pretty(&diagram_to_json(&d)).unwrap_or_default()
            }
            _ => return Err(not_found()),
        };
        Ok(ReadResourceResult::new(vec![ResourceContents::text(body, uri.clone())]).into())
    }
}

mod c4_model;
mod diagrams;
mod import;
mod structurizr;
mod versions;
