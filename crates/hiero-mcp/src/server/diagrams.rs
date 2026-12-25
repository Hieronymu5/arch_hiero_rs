//! Tools for diagrams: listing, reading, creating, changing, editing, and deleting them.

use super::{
    CreateParams, DetailsParams, DiagramId, DiagramParams, DiagramTypeId, EditOp, EditParams,
    GetDiagramParams, HieroServer, LineWeight, Parameters, StoreError, ToolResult, Value,
    check_subtype, diagram_to_json, failure, json, json_result, ops, store_failure, text, tool,
    tool_router, types, validate_description, validate_name,
};

#[tool_router(router = diagrams_router, vis = "pub(super)")]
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
}
