//! The MCP tools and resources: diagrams read and edited through each diagram type's own
//! rules, versions, and import and export.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use hiero_core::export::drawio::Stamp;
use hiero_core::file::{SubDiagram, diagram_to_json, diagram_with_sub_diagrams_to_zip};
use hiero_core::model::{
    DiagramId, DiagramTypeId, LineWeight, validate_description, validate_name,
};
use hiero_core::stored::StoredDiagram;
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
pub const INSTRUCTIONS: &str = "Arch Hiero keeps architecture diagrams (conceptual, physical, deployed component, C4, whose subtype says whether it's a context, container, or component diagram, flowchart, sequence, and conceptual - high level, and C4 models, which keep a whole Structurizr workspace and are changed with edit_c4_model and the other c4_model tools) in a local database that the Arch Hiero app also uses; changes you make show up in the app live and can be undone there. Before editing, call list_diagram_types to learn each type's kinds of element, what they can contain and connect to, and their properties, and read the arch-hiero://types/{type} resource for the full rules. Every edit goes through the type's own rules (for example, zones fill networks and layers stack), so positions you give may be adjusted. Batch related changes into one edit_diagram call; a batch is all or nothing and names the edit that failed and why. Before large changes, call save_version with a description such as \"Before agent edits\" so the user can go back. Your edits leave the diagram a Draft until a version is saved, which makes it a Release. delete_diagram, revert_to_version, and delete_version are destructive.";

/// The type specs, as resources.
const SPECS: [(DiagramTypeId, &str); 9] = [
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
];

/// Checks that `subtype` is one of `diagram_type`'s, returning the message for one that isn't.
fn check_subtype(diagram_type: DiagramTypeId, subtype: &str) -> Result<(), String> {
    let ids: Vec<String> = diagram_type
        .subtypes()
        .iter()
        .map(|s| format!("\"{}\"", s.id))
        .collect();
    if diagram_type.subtype(subtype).is_some() {
        Ok(())
    } else if ids.is_empty() {
        Err(format!(
            "A {} diagram has no subtypes.",
            diagram_type.label().to_lowercase()
        ))
    } else {
        Err(format!("The subtype must be one of {}.", ids.join(", ")))
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DiagramParams {
    /// The diagram's id, from list_diagrams.
    pub id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetDiagramParams {
    /// The diagram's id, from list_diagrams.
    pub id: String,
    /// A saved version to read instead of the current diagram.
    #[serde(default)]
    pub version: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateParams {
    /// The diagram's name, at most 100 characters.
    pub name: String,
    /// "conceptual", "physical", "deployed-component", "c4", "flowchart", "sequence",
    /// "high-level-conceptual", "archimate", or "c4-model". It can't be changed later.
    #[serde(rename = "type")]
    pub diagram_type: String,
    /// The kind of diagram within its type, from list_diagram_types' subtypes: for "c4",
    /// "context", "container", or "component", which only names the diagram's level. Unset
    /// means the type's first. A diagram's JSON has it in "subtype", left out at the first.
    #[serde(default)]
    pub subtype: Option<String>,

    /// What the diagram shows, at most 1000 characters.
    #[serde(default)]
    pub description: Option<String>,
    /// The id of a diagram to add this one as a sub diagram of: it's listed with that one as
    /// its parentId, and deleting that one deletes it too. Elements in any diagram can link to
    /// it either way, with update_element's sub_diagram_id.
    #[serde(default)]
    pub parent_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DetailsParams {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    /// An empty string clears it.
    #[serde(default)]
    pub description: Option<String>,
    /// Colors to set, by key from list_diagram_types, as "#rrggbb". Only colors that differ
    /// from the defaults are kept. An empty object resets them all.
    #[serde(default)]
    pub colors: Option<BTreeMap<String, String>>,
    /// How thick elements' lines are drawn: "thin" (1 px), "medium" (1.5 px), or "thick"
    /// (2 px), for every element's lines and the boxes and tags on arrows. Arrows' lines keep
    /// their own width. A diagram's JSON says which it has in "lineWeight"; new diagrams start
    /// medium.
    #[serde(default)]
    pub line_weight: Option<String>,
    /// The kind of diagram within its type, from list_diagram_types' subtypes: for "c4",
    /// "context", "container", or "component", which only names the diagram's level. Unset
    /// means the type's first. A diagram's JSON has it in "subtype", left out at the first.
    #[serde(default)]
    pub subtype: Option<String>,
    /// The diagram's tags, replacing them all, in the order they play: named sets of elements
    /// that are shown or hidden together. Give each {id, name} to keep a tag (renamed, if the
    /// name is new), or {name} alone to add one. A tag left out is deleted: its elements are
    /// taken out of it, and scenes that showed only it are deleted. Names are unique, ignoring
    /// case, and at most 40 characters. Put elements in tags with edit_diagram's "tags". On a
    /// sequence diagram, tags hold messages instead: its participants are in none, and always
    /// show. A diagram's JSON has them in "tags", left out when there are none.
    #[serde(default)]
    pub tags: Option<Vec<TagParam>>,
    /// The diagram's scenes, replacing them all, in the order Play steps through them while
    /// viewing (viewing opens on the last, so make the last show every tag): each {id?, name,
    /// tags?}, showing the elements of the tags named (by id or name) and drawing the rest of
    /// the tags' elements faint; elements in no tag show in every scene. A scene without tags
    /// shows a tag of its own: the tag of its name, or a new one named after it, to put elements
    /// in with edit_diagram. Set after "tags", so it can name tags added in the same call. A
    /// diagram's JSON has them in "scenes".
    #[serde(default)]
    pub scenes: Option<Vec<SceneParam>>,
    /// A C4 diagram drawn compact: no descriptions, and names, technologies, and relationships'
    /// text larger. A diagram's JSON has it in "compact", left out when false.
    #[serde(default)]
    pub compact: Option<bool>,
    /// An ArchiMate diagram showing each element's domain letter (M, S, C, B, A, T, or I) in
    /// its top-left corner. A diagram's JSON has it in "showDomainLetters", left out when false.
    #[serde(default)]
    pub show_domain_letters: Option<bool>,
    /// A conceptual diagram showing each entity's attributes inside it, under its name, the
    /// entity growing to fit them. A diagram's JSON has it in "showEntityAttributes", left out
    /// when false.
    #[serde(default)]
    pub show_entity_attributes: Option<bool>,
    /// How a C4 diagram is exported as a Structurizr view, replacing what it has: {key?
    /// (letters, digits, hyphens, underscores), environment? (a deployment diagram's, such as
    /// "Live"), scopeId? (the id of the system, or for a component diagram the container, it's
    /// of), automaticLayout? {rankDirection: "TopBottom" | "BottomTop" | "LeftRight" |
    /// "RightLeft", rankSeparation?, nodeSeparation? (whole numbers 0-2000)}}. Each left out is
    /// worked out on export; {} or null clears it. A diagram's JSON has it in
    /// "structurizrView".
    #[serde(default)]
    pub structurizr_view: Option<Value>,
    /// The revision from get_diagram. If the diagram changed since, the update is refused.
    #[serde(default)]
    pub expected_revision: Option<i64>,
}

/// A diagram's tag, to keep (with its id) or add (without one).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TagParam {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
}

/// A diagram's scene, to keep (with its id) or add (without one), and the tags it shows.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SceneParam {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    /// The tags it shows, by id or name. Left out or empty, a tag of its own, named after it.
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct EditParams {
    pub id: String,
    /// Edits applied in order, all or nothing. Each has an "op": add_element {ref?, kind, label?,
    /// description?, parent_id?, x?, y?, props?}, update_element {id, label?, description?,
    /// parent_id? ("" takes it out of its container), props? (merged; null removes a key),
    /// sub_diagram_id? (the id of an existing diagram the element links to and opens, a more
    /// detailed one of what it stands for; any number of elements can link to the same one,
    /// and linking or unlinking never creates, deletes, or moves a diagram; "" removes the
    /// link), tags? (replaces the diagram's tags the element is in, by id or name; [] takes it
    /// out of them all; add_element takes tags? too; not on a sequence diagram, whose tags hold
    /// its messages)},
    /// move_element {id, x, y}, resize_element {id, width, height}, remove_element {id} (also
    /// removes its arrows; what a container holds stays on the diagram, outside it, except a
    /// deployed component layer's components, which go with it), add_connection {ref?, source_id, target_id, props?, tags?}, update_connection {id, props?, tags?}
    /// (tags? only on a sequence diagram: the tags its message is in, by id or name, replacing
    /// them; [] takes it out of them all; a message shows while any of its tags does),
    /// reconnect_connection {id, source_id?, target_id?} (moves an arrow's start or end, or both,
    /// onto other elements the type allows it between, keeping its props but not corners drawn
    /// for its old ends; not a sequence diagram's notes),
    /// remove_connection {id}, move_connection {id, index} (moves an arrow to that place, from 0,
    /// in the diagram's order of arrows: a sequence diagram's messages are in time order, top to
    /// bottom), lay_out {} (C4 only: arranges every element again, as the app's Auto Arrange
    /// does, in ranks down or across, whichever is tidier, so relationships run one way and cross
    /// least, with boundaries sized to fit; it leaves the diagram as it is where that would be
    /// untidier or it's already laid out, and says so; use it after adding elements and
    /// relationships, then move any by hand). Any id can be a ref given to an element added
    /// earlier in the same batch.
    pub ops: Vec<Value>,
    /// The revision from get_diagram. If the diagram changed since, the edit is refused.
    #[serde(default)]
    pub expected_revision: Option<i64>,
}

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
pub struct ModelEditParams {
    /// A C4 model's id.
    pub id: String,
    /// Edits applied in order, all or nothing. Each has an "op": add_element {ref?, type:
    /// "person" | "softwareSystem" | "container" | "component" | "element", name, parent_id?
    /// (a container's software system, a component's container), description?, technology?
    /// (containers and components; an element's type line), group?}; update_element {id, name?,
    /// description?, technology?, group?, tags? (its own, replacing them), url?, properties?
    /// (replacing them)}; add_relationship {ref?, source_id, destination_id, description?,
    /// technology?, interaction_style? ("Synchronous" | "Asynchronous")}: one between elements
    /// inside systems or containers implies one between those too, and is copied onto their
    /// deployed instances; update_relationship {id, description?, technology?,
    /// interaction_style?, tags?}; reconnect_relationship {id, source_id?, destination_id?}
    /// (moves its ends onto other elements, keeping its description, technology, tags, and each
    /// view's line style and caption place; not one implied or copied from another, whose
    /// own is reconnected instead); delete {ids} (elements, with what they hold and their
    /// relationships, and relationships, with those implied from them); add_environment
    /// {ref? (names its first deployment node), name?}; rename_environment {from, to};
    /// duplicate_environment {name, copy_name?}; delete_environment {name};
    /// add_deployment_node {ref?, environment? (at its top) or parent_id? (in that node),
    /// name?, technology?}; add_infrastructure_node {ref?, node_id, name?, technology?};
    /// add_instance {ref?, node_id, of (a container or software system)}; move_deployment {id,
    /// to? (a deployment node; left out moves a node to the top of its environment)};
    /// set_instance_of {id, of}; hide_in_deployment {environment, element_id?, or source_id and
    /// destination_id}; show_all_in_deployment {environment}; set_style {kind: "element" |
    /// "relationship", tag, style (Structurizr's style fields, such as {shape: "Cylinder",
    /// background: "#dae8fc"}; null removes it)}; load_default_styles {}; set_display
    /// {compact?, line_weight? ("thin" | "medium" | "thick")}. Ids are the model's; "$name"
    /// stands for what an earlier edit's ref named.
    pub ops: Vec<Value>,
    /// The revision you read; the edit is refused if the model changed since.
    #[serde(default)]
    pub expected_revision: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ModelSourceParams {
    /// A C4 model's id.
    pub id: String,
    /// "dsl" (the default) or "json".
    #[serde(default)]
    pub format: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ReplaceModelSourceParams {
    /// A C4 model's id.
    pub id: String,
    /// A whole Structurizr workspace.dsl, or a workspace.json (text starting with "{").
    pub text: String,
    /// Keep where elements are in the views from the model it replaces, for the views of the
    /// same keys. True when left out.
    #[serde(default)]
    pub keep_layout: Option<bool>,
    #[serde(default)]
    pub expected_revision: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ModelViewParams {
    /// A C4 model's id.
    pub id: String,
    /// A view's key, as get_c4_model_view lists them, such as "context", "container-12", or
    /// "deployment-Live". Left out, every view is listed.
    #[serde(default)]
    pub view: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ModelPlace {
    /// The model element's id.
    pub id: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UpdateModelViewParams {
    /// A C4 model's id.
    pub id: String,
    /// The view's key.
    pub view: String,
    /// Where elements go, in the view's pixels, by model id; those left out stay where they are.
    #[serde(default)]
    pub places: Vec<ModelPlace>,
    /// Arrange every element again, as the app's Auto Arrange does, before `places`.
    #[serde(default)]
    pub lay_out: bool,
    #[serde(default)]
    pub expected_revision: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExportModelViewParams {
    /// A C4 model's id.
    pub id: String,
    /// "svg": the view `view`; "drawio": every view, a page each.
    pub format: String,
    /// The view's key, for an SVG; the context when left out.
    #[serde(default)]
    pub view: Option<String>,
    /// Where to write the file, its extension the format's. Returned as text too.
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ImportParams {
    /// A .zip diagram file, as exported by Arch Hiero or its prototype; or an Open Group
    /// ArchiMate 3 Model Exchange .xml file (as Archi exports), or a .zip holding one.
    pub path: String,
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
            tool_router: Self::tool_router(),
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

    /// A C4 model's workspace exported to Structurizr, as `export_structurizr` asks.
    fn export_model_structurizr(
        &self,
        diagram: &StoredDiagram,
        p: &StructurizrExportParams,
    ) -> CallToolResult {
        let workspace = hiero_registry::c4_model::source_workspace(
            &hiero_registry::c4_model::workspace_of(diagram),
            &diagram.meta.name,
            diagram.meta.description.as_deref(),
        );
        let shown = hiero_core::structurizr::model::views::as_shown(&workspace);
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
                let written = hiero_core::structurizr::dsl::write_dsl(&shown);
                (
                    written.dsl.clone().into_bytes(),
                    "dsl",
                    Some(written.dsl),
                    written.warnings,
                )
            }
            "json" => {
                let json = hiero_core::structurizr::write_workspace_json(&shown);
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

    /// The C4 model `id`, with its revision, or why it can't be had.
    fn model_record(&self, id: &DiagramId) -> Result<hiero_store::Record, CallToolResult> {
        let record = self
            .with_store(|s| s.get(id))
            .map_err(|e| store_failure(&e))?
            .ok_or_else(|| {
                failure(format!(
                    "There's no diagram “{id}”. list_diagrams lists them."
                ))
            })?;
        if record.diagram.meta.diagram_type != DiagramTypeId::C4Model {
            return Err(failure(format!(
                "“{}” is a {} diagram, not a C4 model.",
                record.diagram.meta.name,
                record.diagram.meta.diagram_type.label()
            )));
        }
        Ok(record)
    }

    /// Changes the C4 model `id`'s workspace with `change`, which gives the new one and what to
    /// say, and saves it, unless the model changed since `expected`.
    fn change_model(
        &self,
        id: &DiagramId,
        expected: Option<i64>,
        change: impl FnOnce(
            &hiero_core::structurizr::Workspace,
        ) -> Result<(hiero_core::structurizr::Workspace, Value), String>,
    ) -> CallToolResult {
        let record = match self.model_record(id) {
            Ok(r) => r,
            Err(r) => return r,
        };
        if expected.is_some_and(|r| r != record.revision) {
            return store_failure(&StoreError::Conflict);
        }
        let workspace = hiero_registry::c4_model::workspace_of(&record.diagram);
        let (next, mut summary) = match change(&workspace) {
            Ok(done) => done,
            Err(m) => return failure(m),
        };
        let mut diagram = record.diagram.clone();
        hiero_registry::c4_model::set_workspace(&mut diagram, &next);
        match self.with_store(|s| s.save(&diagram, Some(record.revision))) {
            Ok(saved) => {
                summary["revision"] = json!(saved.revision);
                json_result(&summary)
            }
            Err(e) => store_failure(&e),
        }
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

#[tool_router]
impl HieroServer {
    #[tool(
        description = "Every diagram type, with its kinds of element (what each can contain and connect to), what its elements' and arrows' props can be, the values of props with a fixed list (such as a deployed component's techStack ids), and its colors.",
        annotations(read_only_hint = true)
    )]
    pub async fn list_diagram_types(&self) -> ToolResult {
        let list: Vec<Value> = types()
            .iter()
            .map(|t| {
                json!({
                    "type": t.id().as_str(),
                    "label": t.label(),
                    "hasArrows": t.id().has_arrows(),
                    "subtypes": t.id().subtypes().iter().map(|s| json!({"id": s.id, "label": s.label})).collect::<Vec<_>>(),
                    "kinds": t.palette(),
                    "props": t.props_doc(),
                    "propValues": t.prop_values(),
                    "colors": t.color_fields().iter().map(|(k, l)| json!({"key": k, "label": l})).collect::<Vec<_>>(),
                    "spec": format!("arch-hiero://types/{}", t.id().as_str()),
                })
            })
            .collect();
        Ok(json_result(&Value::Array(list)))
    }

    #[tool(
        description = "Every diagram: id, name, type, when it was last updated, its version tag (Release when it matches its latest version, Draft when it has changed since), its revision, and parentId: the diagram it was created as a sub diagram of, which deleting deletes it too (null for none).",
        annotations(read_only_hint = true)
    )]
    pub async fn list_diagrams(&self) -> ToolResult {
        match self.with_store(|s| s.list()) {
            Ok(list) => Ok(json_result(&Value::Array(
                list.into_iter()
                    .map(|s| {
                        json!({
                            "id": s.meta.id, "name": s.meta.name, "type": s.meta.diagram_type.as_str(),
                            "subtype": s.subtype.clone().or_else(|| s.meta.diagram_type.subtypes().first().map(|f| f.id.to_owned())),
                            "updatedAt": s.meta.updated_at, "status": s.status.label(),
                            "saved": s.status.saved, "latestVersion": s.status.latest, "revision": s.revision,
                            "parentId": s.parent,
                        })
                    })
                    .collect(),
            ))),
            Err(e) => Ok(store_failure(&e)),
        }
    }

    #[tool(
        description = "A diagram: its JSON (elements with their props, and arrows), its revision (pass it back to edits), its Release/Draft version tag, and each element's laid-out position and size. With `version`, a saved version instead.",
        annotations(read_only_hint = true)
    )]
    pub async fn get_diagram(&self, Parameters(p): Parameters<GetDiagramParams>) -> ToolResult {
        let id = DiagramId(p.id);
        if let Some(version) = p.version {
            return Ok(match self.with_store(|s| s.get_version(&id, version)) {
                Ok(Some(d)) => {
                    json_result(&json!({"version": version, "diagram": diagram_to_json(&d)}))
                }
                Ok(None) => failure(format!("There's no v{version} of “{id}”.")),
                Err(e) => store_failure(&e),
            });
        }
        Ok(match self.describe(&id) {
            Ok(value) => json_result(&value),
            Err(result) => result,
        })
    }

    #[tool(
        description = "Creates a diagram, with medium lines, and records it as version 1, on its own or, with parent_id, as a sub diagram of another. A physical diagram starts with an End User zone and an Intranet network of three zones."
    )]
    pub async fn create_diagram(&self, Parameters(p): Parameters<CreateParams>) -> ToolResult {
        let Some(diagram_type) = DiagramTypeId::parse(&p.diagram_type) else {
            return Ok(failure(
                "The type must be one of list_diagram_types' ids, such as \"c4\" or \"c4-model\".",
            ));
        };
        if let Err(m) = validate_name(&p.name) {
            return Ok(failure(m));
        }
        if let Err(m) = validate_description(p.description.as_deref().unwrap_or_default()) {
            return Ok(failure(m));
        }
        let mut diagram = hiero_registry::new_diagram(diagram_type, &p.name, p.description);
        if let Some(subtype) = &p.subtype {
            if let Err(m) = check_subtype(diagram_type, subtype) {
                return Ok(failure(m));
            }
            diagram.set_subtype(subtype);
        }
        let parent = p.parent_id.filter(|p| !p.is_empty()).map(DiagramId);
        match self.with_store(|s| s.create_under(&diagram, parent.as_ref())) {
            Ok(record) => Ok(match self.describe(&record.diagram.meta.id) {
                Ok(v) => json_result(&v),
                Err(r) => r,
            }),
            Err(e) => Ok(store_failure(&e)),
        }
    }

    #[tool(
        description = "Changes a diagram's name, description, colors, line weight (how thick elements' lines are), subtype (such as a C4 diagram's level), tags (named sets of elements shown or hidden together), scenes (views showing some of the tags, stepped through while viewing), a C4 diagram's compact mode and Structurizr view (how it's exported to Structurizr), whether an ArchiMate diagram shows domain letters, or whether a conceptual diagram shows its entities' attributes. Its type can't be changed."
    )]
    pub async fn update_diagram_details(
        &self,
        Parameters(p): Parameters<DetailsParams>,
    ) -> ToolResult {
        let id = DiagramId(p.id);
        let result = self.with_store(|store| {
            let mut record = store.get(&id)?.ok_or(StoreError::NotFound)?;
            let d = &mut record.diagram;
            if let Some(name) = p.name {
                validate_name(&name).map_err(|m| StoreError::Corrupt(m.into()))?;
                d.meta.name = name.trim().to_owned();
            }
            if let Some(description) = p.description {
                validate_description(&description).map_err(|m| StoreError::Corrupt(m.into()))?;
                d.meta.description = Some(description.trim().to_owned()).filter(|s| !s.is_empty());
            }
            if let Some(colors) = p.colors {
                d.colors = ops(d.meta.diagram_type).normalize_colors(&colors);
            }
            if let Some(weight) = p.line_weight {
                let weight = LineWeight::parse(&weight).ok_or_else(|| {
                    StoreError::Corrupt(
                        "The line weight must be \"thin\", \"medium\", or \"thick\".".into(),
                    )
                })?;
                d.set_line_weight(weight);
            }
            if let Some(subtype) = &p.subtype {
                check_subtype(d.meta.diagram_type, subtype).map_err(StoreError::Corrupt)?;
                d.set_subtype(subtype);
            }
            if let Some(tags) = &p.tags {
                let given: Vec<_> = tags
                    .iter()
                    .map(|t| (t.id.clone(), t.name.clone()))
                    .collect();
                hiero_core::tags::replace_tags(d, &given).map_err(StoreError::Corrupt)?;
            }
            if let Some(compact) = p.compact {
                if compact {
                    d.fields.insert("compact".into(), Value::Bool(true));
                } else {
                    d.fields.remove("compact");
                }
            }
            if let Some(show) = p.show_domain_letters {
                if d.meta.diagram_type != DiagramTypeId::Archimate {
                    return Err(StoreError::Corrupt(
                        "Only an ArchiMate diagram has domain letters.".into(),
                    ));
                }
                if show {
                    d.fields
                        .insert("showDomainLetters".into(), Value::Bool(true));
                } else {
                    d.fields.remove("showDomainLetters");
                }
            }
            if let Some(show) = p.show_entity_attributes {
                if d.meta.diagram_type != DiagramTypeId::Conceptual {
                    return Err(StoreError::Corrupt(
                        "Only a conceptual diagram shows entity attributes.".into(),
                    ));
                }
                if show {
                    d.fields
                        .insert("showEntityAttributes".into(), Value::Bool(true));
                } else {
                    d.fields.remove("showEntityAttributes");
                }
            }
            if let Some(view) = &p.structurizr_view {
                if hiero_core::file_check::is_empty(view) {
                    d.fields.remove("structurizrView");
                } else {
                    d.fields.insert("structurizrView".into(), view.clone());
                }
            }
            if p.compact.is_some() || p.structurizr_view.is_some() {
                ops(d.meta.diagram_type)
                    .check_fields(d)
                    .map_err(StoreError::Corrupt)?;
            }
            if let Some(scenes) = &p.scenes {
                let given: Vec<_> = scenes
                    .iter()
                    .map(|s| (s.id.clone(), s.name.clone(), s.tags.clone()))
                    .collect();
                hiero_core::tags::replace_scenes(d, &given).map_err(StoreError::Corrupt)?;
            }
            store.save(
                &record.diagram,
                p.expected_revision.or(Some(record.revision)),
            )
        });
        Ok(match result {
            Ok(record) => match self.describe(&record.diagram.meta.id) {
                Ok(v) => json_result(&v),
                Err(r) => r,
            },
            Err(StoreError::Corrupt(m)) => failure(m),
            Err(e) => store_failure(&e),
        })
    }

    #[tool(
        description = "Deletes a diagram and all its versions, with its sub diagrams (the ones listed with it as their parentId) and theirs. Elements elsewhere that link to a deleted diagram are left with a dead link, which counts as no link and is dropped when their diagram's next version is saved. This can't be undone.",
        annotations(destructive_hint = true)
    )]
    pub async fn delete_diagram(&self, Parameters(p): Parameters<DiagramParams>) -> ToolResult {
        let id = DiagramId(p.id);
        Ok(match self.with_store(|s| s.delete(&id)) {
            Ok(deleted) => match deleted.get(1..).unwrap_or_default() {
                [] => text(format!("Deleted “{id}”.")),
                subs => text(format!(
                    "Deleted “{id}” and its sub diagrams: {}.",
                    subs.iter()
                        .map(|s| format!("“{s}”"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            },
            Err(e) => store_failure(&e),
        })
    }

    #[tool(
        description = "Applies a batch of edits to a diagram with its type's rules, all or nothing. Returns what each edit did, the ids given to refs, and the diagram afterwards. See the ops field for the edits."
    )]
    pub async fn edit_diagram(&self, Parameters(p): Parameters<EditParams>) -> ToolResult {
        let id = DiagramId(p.id);
        let mut edits: Vec<EditOp> = Vec::new();
        for (i, op) in p.ops.into_iter().enumerate() {
            match serde_json::from_value(op) {
                Ok(e) => edits.push(e),
                Err(e) => {
                    return Ok(failure(format!(
                        "Edit {} isn't one this server knows: {e}",
                        i + 1
                    )));
                }
            }
        }
        let outcome = self.with_store(|store| -> Result<Result<Value, String>, StoreError> {
            let record = store.get(&id)?.ok_or(StoreError::NotFound)?;
            // The diagrams elements are to link to must exist.
            for (i, edit) in edits.iter().enumerate() {
                if let EditOp::UpdateElement {
                    sub_diagram_id: Some(sub),
                    ..
                } = edit
                    && !sub.is_empty()
                    && !store.exists(&DiagramId(sub.clone()))?
                {
                    return Ok(Err(format!(
                        "Edit {} was rejected: there's no diagram “{sub}”.",
                        i + 1
                    )));
                }
            }
            if p.expected_revision.is_some_and(|r| r != record.revision) {
                return Err(StoreError::Conflict);
            }
            let outcome = match ops(record.diagram.meta.diagram_type).apply(&record.diagram, &edits)
            {
                Ok(o) => o,
                Err(e) => return Ok(Err(e.to_string())),
            };
            let mut next = record.diagram.clone();
            next.content = outcome.content;
            let saved = store.save(&next, Some(record.revision))?;
            Ok(Ok(json!({
                "revision": saved.revision,
                "messages": outcome.messages,
                "created": outcome.created,
            })))
        });
        Ok(match outcome {
            Ok(Ok(mut summary)) => {
                if let Ok(described) = self.describe(&id) {
                    summary["diagram"] = described["diagram"].clone();
                    summary["layout"] = described["layout"].clone();
                    summary["status"] = described["status"].clone();
                }
                json_result(&summary)
            }
            Ok(Err(message)) => failure(message),
            Err(e) => store_failure(&e),
        })
    }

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
            None => self.with_store(|s| sub_diagrams_to_export(s, &id)),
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
            None => self.with_store(|s| export_stamp(s, &id)),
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
                            Some((diagram, Some(export_stamp(s, id))))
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
        let subs = match self.with_store(|s| sub_diagrams_to_export(s, &id)) {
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
                let written = hiero_core::structurizr::dsl::write_dsl(&made.workspace);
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
                let json = hiero_core::structurizr::write_workspace_json(&made.workspace);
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

    #[tool(
        description = "Changes a C4 model (type \"c4-model\"): adds, changes, and deletes its elements, relationships, and deployment, and its styles and how its views are drawn, in a batch of edits applied in order, all or nothing, as the app's C4 Model page makes them. Returns what each did, the ids refs stand for, and the new revision. Read the model first with get_c4_model_source or get_c4_model_view."
    )]
    pub async fn edit_c4_model(&self, Parameters(p): Parameters<ModelEditParams>) -> ToolResult {
        use hiero_registry::c4_model_edit::{ModelOp, apply_model_ops};
        let mut batch: Vec<ModelOp> = Vec::new();
        for (i, op) in p.ops.into_iter().enumerate() {
            match serde_json::from_value(op) {
                Ok(o) => batch.push(o),
                Err(e) => {
                    return Ok(failure(format!(
                        "Edit {} isn't one this server knows: {e}",
                        i + 1
                    )));
                }
            }
        }
        let id = DiagramId(p.id);
        Ok(self.change_model(&id, p.expected_revision, |workspace| {
            let outcome = apply_model_ops(workspace, &batch).map_err(|e| e.to_string())?;
            Ok((
                outcome.workspace,
                json!({"messages": outcome.messages, "created": outcome.created}),
            ))
        }))
    }

    #[tool(
        description = "A C4 model's whole workspace as Structurizr DSL (format \"dsl\", the default), with the relationships its model implies written out, or as a workspace.json (\"json\"), with where each view's elements are. With the model's revision.",
        annotations(read_only_hint = true)
    )]
    pub async fn get_c4_model_source(
        &self,
        Parameters(p): Parameters<ModelSourceParams>,
    ) -> ToolResult {
        let id = DiagramId(p.id);
        let record = match self.model_record(&id) {
            Ok(r) => r,
            Err(r) => return Ok(r),
        };
        let workspace = hiero_registry::c4_model::source_workspace(
            &hiero_registry::c4_model::workspace_of(&record.diagram),
            &record.diagram.meta.name,
            record.diagram.meta.description.as_deref(),
        );
        let source = match p.format.as_deref().unwrap_or("dsl") {
            "dsl" => hiero_registry::c4_model::model_dsl(&workspace).0,
            "json" => hiero_core::structurizr::write_workspace_json(&workspace),
            _ => return Ok(failure("The format must be \"dsl\" or \"json\".")),
        };
        Ok(CallToolResult::success(vec![
            ContentBlock::text(json!({"revision": record.revision}).to_string()),
            ContentBlock::text(source),
        ]))
    }

    #[tool(
        description = "Replaces a C4 model's whole workspace with a Structurizr workspace.dsl or workspace.json given as text, keeping where elements are in its views unless keep_layout is false. The DSL must be a whole workspace; it can't include other files. Returns what reading it left out."
    )]
    pub async fn replace_c4_model_source(
        &self,
        Parameters(p): Parameters<ReplaceModelSourceParams>,
    ) -> ToolResult {
        let id = DiagramId(p.id);
        let keep = p.keep_layout.unwrap_or(true);
        Ok(self.change_model(&id, p.expected_revision, |current| {
            let (workspace, left_out) = if p.text.trim_start().starts_with('{') {
                let read = hiero_core::structurizr::read_workspace_json(&p.text)
                    .map_err(|e| format!("The JSON couldn’t be read: {}", e.0))?;
                (read.workspace, read.ignored)
            } else {
                let read = hiero_core::structurizr::dsl::parse_dsl(&p.text, None, &BTreeMap::new())
                    .map_err(|e| format!("The DSL couldn’t be read: {e}."))?;
                (read.workspace, read.warnings)
            };
            let workspace = if keep {
                hiero_core::structurizr::layout::merge_layout(workspace, current)
            } else {
                workspace
            };
            if hiero_core::structurizr::model::to_stored(&workspace)
                .to_string()
                .len()
                > hiero_core::structurizr::model::MAX_WORKSPACE_LENGTH
            {
                return Err("The workspace is too big: it can be at most 5 MB.".into());
            }
            Ok((workspace, json!({"leftOut": left_out})))
        }))
    }

    #[tool(
        description = "A C4 model's views: without `view`, each view it draws (its context, each system's containers, each container's components, and each environment's deployment), by key, with its name; with `view`, that view as the app draws it from the model: each element, by model id, with its type, name, and where it's laid out, and each relationship shown, implied ones too, with the model relationship it stands for.",
        annotations(read_only_hint = true)
    )]
    pub async fn get_c4_model_view(
        &self,
        Parameters(p): Parameters<ModelViewParams>,
    ) -> ToolResult {
        use hiero_core::structurizr::model::views::{
            all_views, choice_of_key, relationship_between, view_key, view_name,
        };
        let id = DiagramId(p.id);
        let record = match self.model_record(&id) {
            Ok(r) => r,
            Err(r) => return Ok(r),
        };
        let workspace = hiero_registry::c4_model::workspace_of(&record.diagram);
        let Some(key) = p.view else {
            let views: Vec<Value> = all_views(&workspace)
                .iter()
                .map(|c| json!({"view": view_key(c), "name": view_name(&workspace, c)}))
                .collect();
            return Ok(json_result(
                &json!({"revision": record.revision, "views": views}),
            ));
        };
        let Some(drawn) = choice_of_key(&key).and_then(|c| {
            hiero_registry::c4_model::model_view(&workspace, &c, &record.diagram.meta.updated_at)
        }) else {
            return Ok(failure(format!(
                "The model has no view “{key}”. Leave out view to list them."
            )));
        };
        let rects: BTreeMap<String, hiero_core::geometry::Rect> = ops(DiagramTypeId::C4)
            .layout(&drawn.diagram)
            .unwrap_or_default()
            .into_iter()
            .map(|(e, r)| (e.0, r))
            .collect();
        let index = hiero_core::structurizr::index::index_model(&workspace);
        let elements: Vec<Value> = drawn
            .diagram
            .content
            .elements
            .iter()
            .map(|e| {
                let model = drawn.model_id(&e.id.0);
                let r = rects.get(&e.id.0);
                json!({
                    "id": model,
                    "name": e.label,
                    "type": model
                        .and_then(|m| index.element(m))
                        .map(|m| hiero_core::structurizr::model::edits::type_label(m.model_type)),
                    // A group's or enterprise's boundary stands for no element of the model.
                    "drawnAs": e.props.get("boundaryType").and_then(Value::as_str).unwrap_or(&e.kind),
                    "in": e.parent_id.as_ref().and_then(|p| drawn.model_id(&p.0)),
                    "x": r.map(|r| r.x),
                    "y": r.map(|r| r.y),
                    "width": r.map(|r| r.width),
                    "height": r.map(|r| r.height),
                    "opens": e.props.get("subDiagramId"),
                })
            })
            .collect();
        let relationships: Vec<Value> = drawn
            .diagram
            .content
            .connections
            .iter()
            .map(|c| {
                let shown = c.id.0.strip_prefix("r-").unwrap_or(&c.id.0);
                json!({
                    "id": relationship_between(&workspace, shown),
                    "implied": index.relationship(shown).is_none(),
                    "source": drawn.model_id(&c.source_id.0),
                    "destination": drawn.model_id(&c.target_id.0),
                    "description": c.props.get("description"),
                })
            })
            .collect();
        Ok(json_result(&json!({
            "revision": record.revision,
            "view": key,
            "name": drawn.diagram.meta.name,
            "elements": elements,
            "relationships": relationships,
        })))
    }

    #[tool(
        description = "Arranges one of a C4 model's views: moves elements to `places` (by model id, in the view's pixels, as get_c4_model_view gives them), after laying every element out again when lay_out is true. Where they are is kept in the workspace's view of the same kind and scope, as Structurizr keeps it, and the view stops laying itself out."
    )]
    pub async fn update_c4_model_view(
        &self,
        Parameters(p): Parameters<UpdateModelViewParams>,
    ) -> ToolResult {
        use hiero_core::structurizr::model::views::{choice_of_key, with_view_places};
        let id = DiagramId(p.id);
        let key = p.view.clone();
        Ok(self.change_model(&id, p.expected_revision, |workspace| {
            let choice =
                choice_of_key(&key).ok_or_else(|| format!("The model has no view “{key}”."))?;
            let drawn = hiero_registry::c4_model::model_view(
                workspace,
                &choice,
                "2026-01-01T00:00:00.000Z",
            )
            .ok_or_else(|| format!("The model has no view “{key}”."))?;
            let mut diagram = drawn.diagram.clone();
            if p.lay_out {
                let outcome = ops(DiagramTypeId::C4)
                    .apply(&diagram, &[EditOp::LayOut])
                    .map_err(|e| e.to_string())?;
                diagram.content = outcome.content;
            }
            for place in &p.places {
                let Some(element) = drawn.element_of(&place.id) else {
                    return Err(format!("“{}” isn't on the view “{key}”.", place.id));
                };
                if let Some(e) = diagram
                    .content
                    .elements
                    .iter_mut()
                    .find(|e| e.id.0 == element)
                {
                    e.x = place.x;
                    e.y = place.y;
                }
            }
            // Arranged as the C4 type arranges it, such as boundaries fitting what they hold.
            if let Ok(arranged) = ops(DiagramTypeId::C4).arranged(&diagram.content, &diagram.colors)
            {
                diagram.content = arranged;
            }
            let places = hiero_registry::c4_model::places_of(&drawn, &diagram);
            Ok((
                with_view_places(workspace, &choice, &places),
                json!({"view": key}),
            ))
        }))
    }

    #[tool(
        description = "Exports a C4 model's view as SVG (format \"svg\", the view `view`, its context when left out), or every view as one draw.io file, a page each, its systems and containers linking to their views' pages (\"drawio\"). Returned as text, and written to `path` when given.",
        annotations(read_only_hint = true)
    )]
    pub async fn export_c4_model_view(
        &self,
        Parameters(p): Parameters<ExportModelViewParams>,
    ) -> ToolResult {
        use hiero_core::structurizr::model::views::{ModelViewChoice, choice_of_key};
        let id = DiagramId(p.id);
        let record = match self.model_record(&id) {
            Ok(r) => r,
            Err(r) => return Ok(r),
        };
        let workspace = hiero_registry::c4_model::source_workspace(
            &hiero_registry::c4_model::workspace_of(&record.diagram),
            &record.diagram.meta.name,
            record.diagram.meta.description.as_deref(),
        );
        let now = record.diagram.meta.updated_at.clone();
        let (content, extension) = match p.format.as_str() {
            "svg" => {
                let choice = match &p.view {
                    Some(key) => match choice_of_key(key) {
                        Some(c) => c,
                        None => return Ok(failure(format!("The model has no view “{key}”."))),
                    },
                    None => ModelViewChoice::context(),
                };
                let Some(drawn) = hiero_registry::c4_model::model_view(&workspace, &choice, &now)
                else {
                    return Ok(failure("The model has no such view to export."));
                };
                match ops(DiagramTypeId::C4).to_svg(&drawn.diagram, None) {
                    Ok(svg) => (svg, "svg"),
                    Err(e) => return Ok(failure(e.0)),
                }
            }
            "drawio" => match hiero_registry::c4_model::model_drawio(&workspace, &now) {
                Ok(file) => (file, "drawio"),
                Err(e) => return Ok(failure(e.0)),
            },
            _ => return Ok(failure("The format must be \"svg\" or \"drawio\".")),
        };
        let written = match &p.path {
            Some(path) => {
                match Self::write_file(path, extension, p.overwrite, content.as_bytes()) {
                    Ok(path) => Some(path.display().to_string()),
                    Err(m) => return Ok(failure(m)),
                }
            }
            None => None,
        };
        Ok(CallToolResult::success(vec![
            ContentBlock::text(json!({"written": written}).to_string()),
            ContentBlock::text(content),
        ]))
    }

    #[tool(
        description = "Takes a snapshot of a C4 model: each of its views, as it's drawn now, saved as a C4 diagram of its own, in a tree of sub diagrams under the model, its context view at the top, named for the day. The diagrams are copies, which nothing changes when the model does."
    )]
    pub async fn snapshot_c4_model(&self, Parameters(p): Parameters<DiagramParams>) -> ToolResult {
        let id = DiagramId(p.id);
        let record = match self.model_record(&id) {
            Ok(r) => r,
            Err(r) => return Ok(r),
        };
        let workspace = hiero_registry::c4_model::workspace_of(&record.diagram);
        let now = hiero_core::model::now_rfc3339();
        let today = now.get(..10).unwrap_or(&now).to_owned();
        let Some(snapshot) = hiero_registry::c4_model::model_snapshot(
            &workspace,
            &record.diagram.meta.name,
            &now,
            &today,
            &mut || DiagramId::new_v4().0,
        ) else {
            return Ok(failure("The model has no views to take a snapshot of yet."));
        };
        let result = self.with_store(|s| -> Result<Vec<Value>, StoreError> {
            let mut made = Vec::new();
            let all = std::iter::once((&snapshot.diagram, &id)).chain(
                snapshot
                    .sub_diagrams
                    .iter()
                    .map(|sub| (&sub.diagram, &sub.parent)),
            );
            for (diagram, parent) in all {
                let record = s.create_under(diagram, Some(parent))?;
                made.push(json!({
                    "id": record.diagram.meta.id.0,
                    "name": record.diagram.meta.name,
                    "parentId": parent.0,
                }));
            }
            Ok(made)
        });
        Ok(match result {
            Ok(made) => json_result(&json!({"diagrams": made})),
            Err(e) => store_failure(&e),
        })
    }

    #[tool(
        description = "Imports a .zip diagram file: it replaces the diagram with the same id (which must be the same type), or is added as a new diagram. Sub diagrams in the file are imported the same way, a new one under its parent; nothing is imported if any would change a diagram's type. A file that breaks a rule is refused with the first problem, such as a field an element's kind doesn't have. Also imports an Open Group ArchiMate 3 Model Exchange .xml file (as Archi and other tools export them), or a .zip holding one: a model with one view becomes an ArchiMate diagram; a model with more becomes a Conceptual - High Level overview with a block for each view, grouped by the view's folder or by the domain most of its elements are in, each opening its view's ArchiMate diagram, a sub diagram of the overview. Its elements keep their places (1.2 times larger), nesting, and bendpoints; types ArchiMate 4 merged become their common kinds (such as an application service a service). Importing the same file again updates the diagrams it made. The result lists what wasn't imported as it was, such as an element of a type with no ArchiMate 4 kind, made a grouping."
    )]
    pub async fn import_diagram(&self, Parameters(p): Parameters<ImportParams>) -> ToolResult {
        use hiero_registry::import_files::{ImportSource, read_import_files};
        let path = PathBuf::from(&p.path);
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("xml"))
        {
            return Ok(failure("The path must be a .zip or .xml file."));
        }
        let name = path
            .file_name()
            .map_or_else(|| p.path.clone(), |n| n.to_string_lossy().into_owned());
        let (diagram, warnings) = match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| read_import_files(&[(name, b)]))
        {
            Ok(ImportSource::Diagram(d, warnings)) => (d, warnings),
            Ok(ImportSource::Workspace(_)) => {
                return Ok(failure(
                    "That's a Structurizr workspace: import it with import_structurizr.",
                ));
            }
            Err(m) => return Ok(failure(m)),
        };
        Ok(
            match self
                .with_store(|s| s.import_with_sub_diagrams(&diagram.diagram, &diagram.sub_diagrams))
            {
                Ok(imported) => {
                    let mut lines: Vec<String> = imported
                        .iter()
                        .map(|i| {
                            format!(
                                "{} “{}” ({}).",
                                if i.replaced { "Updated" } else { "Imported" },
                                i.record.diagram.meta.name,
                                i.record.diagram.meta.id
                            )
                        })
                        .collect();
                    if !warnings.is_empty() {
                        lines.push("Not imported as it was:".into());
                        lines.extend(warnings.iter().map(|w| format!("- {w}")));
                    }
                    text(lines.join("\n"))
                }
                Err(e) => store_failure(&e),
            },
        )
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
        .with_instructions(INSTRUCTIONS)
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
            let spec = SPECS
                .iter()
                .find(|(id, _)| id.as_str() == t)
                .ok_or_else(not_found)?;
            return Ok(
                ReadResourceResult::new(vec![ResourceContents::text(spec.1, uri.clone())]).into(),
            );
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

/// The stamp for the legend of an export of a diagram as it is now: today, and the version it
/// matches or follows.
fn export_stamp(store: &Store, id: &DiagramId) -> Stamp {
    Stamp::today(
        store
            .status(id)
            .map_or_else(|_| "Draft".into(), hiero_store::Status::version_text),
    )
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

/// A diagram's sub diagrams, and theirs, as they are now, each under its parent, with links
/// to diagrams that are gone left out.
fn sub_diagrams_to_export(
    store: &Store,
    id: &DiagramId,
) -> Result<Vec<SubDiagram>, hiero_store::StoreError> {
    let mut subs = Vec::new();
    for (sub, parent) in store.sub_diagram_tree(id)? {
        if let Some(record) = store.get(&sub)? {
            let mut diagram = record.diagram;
            store.drop_dead_links(&mut diagram.content)?;
            subs.push(SubDiagram { parent, diagram });
        }
    }
    Ok(subs)
}
