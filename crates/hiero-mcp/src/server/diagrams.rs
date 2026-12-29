//! Tools for diagrams: listing, reading, creating, changing, editing, and deleting them.

use hiero_registry::edit::UpdateElement;

use super::{
    DiagramId, DiagramParams, DiagramTypeId, EditOp, HieroServer, LineWeight, Parameters,
    StoreError, ToolResult, Value, diagram_to_json, failure, json, json_result, ops, store_failure,
    text, tool, tool_router, types, validate_description, validate_name,
};
use std::collections::BTreeMap;

use rmcp::schemars;
use serde::Deserialize;

/// What a new diagram's type can be, from the types there are.
fn type_param() -> String {
    let types: Vec<String> = DiagramTypeId::ALL
        .iter()
        .map(|t| format!("\"{}\" ({})", t.as_str(), t.label()))
        .collect();
    format!("One of {}. It can't be changed later.", types.join(", "))
}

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
    #[schemars(description = type_param())]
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
    /// The icon packs in a physical diagram's palette in the app, replacing those it has: any of
    /// "aws", "aws-resources", "aws-groups", and "gcp", or [] for none. An element can have any
    /// pack's icon (its iconId) either way. A diagram's JSON has them in "iconPacks", left out
    /// when there are none.
    #[serde(default)]
    pub icon_packs: Option<Vec<String>>,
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
        description = "Changes a diagram's name, description, colors, line weight (how thick elements' lines are), subtype (such as a C4 diagram's level), tags (named sets of elements shown or hidden together), scenes (views showing some of the tags, stepped through while viewing), a C4 diagram's compact mode and Structurizr view (how it's exported to Structurizr), whether an ArchiMate diagram shows domain letters, whether a conceptual diagram shows its entities' attributes, or a physical diagram's icon packs. Its type can't be changed."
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
            let mut field_updates = serde_json::Map::new();
            if let Some(compact) = p.compact {
                field_updates.insert(
                    hiero_core::model::COMPACT_FIELD.into(),
                    Value::Bool(compact),
                );
            }
            if let Some(show) = p.show_domain_letters {
                field_updates.insert(
                    hiero_core::model::DOMAIN_LETTERS_FIELD.into(),
                    Value::Bool(show),
                );
            }
            if let Some(show) = p.show_entity_attributes {
                field_updates.insert(
                    hiero_core::model::ENTITY_ATTRIBUTES_FIELD.into(),
                    Value::Bool(show),
                );
            }
            if let Some(packs) = p.icon_packs {
                field_updates.insert(
                    hiero_core::icon_packs::ICON_PACKS_FIELD.into(),
                    packs.into(),
                );
            }
            if let Some(view) = &p.structurizr_view {
                field_updates.insert(
                    hiero_core::model::STRUCTURIZR_VIEW_FIELD.into(),
                    view.clone(),
                );
            }
            ops(d.meta.diagram_type)
                .apply_fields(d, &field_updates)
                .map_err(StoreError::Corrupt)?;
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
                if let EditOp::UpdateElement(UpdateElement {
                    sub_diagram_id: Some(sub),
                    ..
                }) = edit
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
