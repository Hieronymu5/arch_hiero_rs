//! Tools for C4 models: their edits, source, views, and snapshots.

use super::{
    BTreeMap, CallToolResult, ContentBlock, DiagramId, DiagramParams, DiagramTypeId, EditOp,
    HieroServer, Parameters, StoreError, ToolResult, Value, failure, json, json_result, ops,
    store_failure, tool, tool_router,
};
use rmcp::schemars;
use serde::Deserialize;

#[tool_router(router = c4_model_router, vis = "pub(super)")]
impl HieroServer {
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
            "json" => hiero_structurizr::write_workspace_json(&workspace),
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
                let read = hiero_structurizr::read_workspace_json(&p.text)
                    .map_err(|e| format!("The JSON couldn’t be read: {}", e.0))?;
                (read.workspace, read.ignored)
            } else {
                let read = hiero_structurizr::dsl::parse_dsl(&p.text, None, &BTreeMap::new())
                    .map_err(|e| format!("The DSL couldn’t be read: {e}."))?;
                (read.workspace, read.warnings)
            };
            let workspace = if keep {
                hiero_structurizr::layout::merge_layout(workspace, current)
            } else {
                workspace
            };
            if hiero_structurizr::model::to_stored(&workspace)
                .to_string()
                .len()
                > hiero_structurizr::model::MAX_WORKSPACE_LENGTH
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
        use hiero_structurizr::model::views::{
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
        let index = hiero_structurizr::index::index_model(&workspace);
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
                        .map(|m| hiero_structurizr::model::edits::type_label(m.model_type)),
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
        use hiero_structurizr::model::views::{choice_of_key, with_view_places};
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
        use hiero_structurizr::model::views::{ModelViewChoice, choice_of_key};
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

impl HieroServer {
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
            &hiero_structurizr::Workspace,
        ) -> Result<(hiero_structurizr::Workspace, Value), String>,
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
}
