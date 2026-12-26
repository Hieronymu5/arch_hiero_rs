//! Edits agents make through the MCP server, applied with each diagram type's own rules, so an
//! agent can't produce a layout the editor wouldn't.

use std::collections::HashMap;

use hiero_core::engine::{Corner, DiagramType, Engine};
use hiero_core::geometry::Point;
use hiero_core::model::{ConnectionId, DiagramId, ElementId};
use hiero_core::stored::{StoredContent, StoredDiagram};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::diagram_engine;

pub use arrows::{
    AddConnection, MoveConnection, ReconnectConnection, RemoveConnection, UpdateConnection,
};
pub use elements::{AddElement, MoveElement, RemoveElement, ResizeElement, UpdateElement};

/// One edit. Ids can name elements added earlier in the same batch by their `ref`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditOp {
    AddElement(AddElement),
    UpdateElement(UpdateElement),
    MoveElement(MoveElement),
    ResizeElement(ResizeElement),
    RemoveElement(RemoveElement),
    AddConnection(AddConnection),
    UpdateConnection(UpdateConnection),
    ReconnectConnection(ReconnectConnection),
    RemoveConnection(RemoveConnection),
    MoveConnection(MoveConnection),
    /// Arranges every element again, as Auto Arrange does, on a type that offers it (C4): in
    /// ranks down or across, whichever is tidier, so arrows run one way and cross least. It
    /// leaves the diagram as it is where that would be untidier, or it's already laid out.
    LayOut,
}

/// Why a batch of edits was rejected: which edit, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EditError {
    pub index: usize,
    pub message: String,
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Edit {} was rejected: {}", self.index + 1, self.message)
    }
}

impl std::error::Error for EditError {}

/// What a batch of edits did.
#[derive(Debug, Clone, PartialEq)]
pub struct EditOutcome {
    pub content: StoredContent,
    /// The ids given to elements and arrows added with a `ref`.
    pub created: HashMap<String, String>,
    /// What each edit did, in words.
    pub messages: Vec<String>,
}

fn merge_props<P: Serialize + serde::de::DeserializeOwned>(
    props: &P,
    changes: &Map<String, Value>,
) -> Result<P, String> {
    let mut value = serde_json::to_value(props).map_err(|e| e.to_string())?;
    if let Some(map) = value.as_object_mut() {
        for (k, v) in changes {
            if v.is_null() {
                map.remove(k);
            } else {
                map.insert(k.clone(), v.clone());
            }
        }
    }
    serde_json::from_value(value).map_err(|e| format!("the properties aren't valid: {e}"))
}

struct Batch<'a, T: DiagramType> {
    eng: Engine<T>,
    refs: &'a mut HashMap<String, String>,
    /// The diagram being edited.
    diagram: DiagramId,
    /// Its tags, which elements can be put in.
    tags: Vec<hiero_core::tags::DiagramTag>,
}

impl<T: DiagramType> Batch<'_, T> {
    fn element_id(&self, text: &str) -> Result<ElementId, String> {
        let id = ElementId(
            self.refs
                .get(text)
                .cloned()
                .unwrap_or_else(|| text.to_owned()),
        );
        if self.eng.element(&id).is_none() {
            return Err(format!("there's no element “{text}”"));
        }
        Ok(id)
    }

    /// The ids of the diagram's tags named in `given`, by id or name (ignoring case), each once,
    /// in the order of the diagram's tags.
    fn tag_ids(&self, given: &[String]) -> Result<Vec<String>, String> {
        let mut ids = Vec::new();
        for text in given {
            let wanted = text.trim().to_lowercase();
            let tag = self
                .tags
                .iter()
                .find(|t| t.id == *text || t.name.trim().to_lowercase() == wanted)
                .ok_or_else(|| {
                    format!("there's no tag “{text}”; add it with update_diagram_details first")
                })?;
            ids.push(tag.id.clone());
        }
        Ok(hiero_core::tags::in_tag_order(&ids, &self.tags))
    }

    fn apply(&mut self, op: &EditOp) -> Result<String, String> {
        match op {
            EditOp::AddElement(op) => self.add_element(op),
            EditOp::UpdateElement(op) => self.update_element(op),
            EditOp::MoveElement(op) => self.move_element(op),
            EditOp::ResizeElement(op) => self.resize_element(op),
            EditOp::RemoveElement(op) => self.remove_element(op),
            EditOp::AddConnection(op) => self.add_connection(op),
            EditOp::UpdateConnection(op) => self.update_connection(op),
            EditOp::ReconnectConnection(op) => self.reconnect_connection(op),
            EditOp::RemoveConnection(op) => self.remove_connection(op),
            EditOp::MoveConnection(op) => self.move_connection(op),
            EditOp::LayOut => self.lay_out(),
        }
    }

    fn lay_out(&mut self) -> Result<String, String> {
        if !T::AUTO_ARRANGE {
            return Err(format!(
                "a {} diagram can't be laid out again",
                T::ID.label()
            ));
        }
        self.eng.lay_out_again();
        Ok(self.eng.announcement.clone())
    }
}

/// `value`'s object without the fields that are empty, which are left out when it's kept, so
/// they're checked as the file they'd make would be.
fn filled(value: Value) -> Map<String, Value> {
    let mut object = match value {
        Value::Object(object) => object,
        _ => Map::new(),
    };
    object.retain(|_, v| !hiero_core::file_check::is_empty(v));
    object
}

/// Applies `ops` to `diagram` in order. If any fails, nothing is applied.
pub fn apply<T: DiagramType>(
    diagram: &StoredDiagram,
    ops: &[EditOp],
) -> Result<EditOutcome, EditError> {
    let eng = diagram_engine::<T>(diagram).map_err(|e| EditError {
        index: 0,
        message: e.0,
    })?;
    let mut refs = HashMap::new();
    let mut batch = Batch {
        eng,
        refs: &mut refs,
        diagram: diagram.meta.id.clone(),
        tags: diagram.tags.clone(),
    };
    let mut messages = Vec::new();
    for (index, op) in ops.iter().enumerate() {
        let message = batch
            .apply(op)
            .map_err(|message| EditError { index, message })?;
        messages.push(message);
    }
    let content = StoredContent::from_typed(batch.eng.elements(), batch.eng.connections());
    Ok(EditOutcome {
        content,
        created: refs,
        messages,
    })
}

mod arrows;
mod elements;

#[cfg(test)]
mod tests;
