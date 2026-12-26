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

/// One edit. Ids can name elements added earlier in the same batch by their `ref`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditOp {
    /// Adds an element. With `parent_id` it goes in that container; with `x` and `y` its
    /// top-left corner goes there (inside whatever container is there), snapped to 10 px, half
    /// the grid, so it can be centred on another element; with neither it goes at a free spot,
    /// as a palette click does.
    AddElement {
        #[serde(default, rename = "ref")]
        reference: Option<String>,
        kind: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        parent_id: Option<String>,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
        #[serde(default)]
        props: Option<Map<String, Value>>,
        /// The diagram's tags to put it in, by id or name. A sequence diagram's participants are
        /// in none: its tags hold its messages.
        #[serde(default)]
        tags: Option<Vec<String>>,
    },
    /// Changes an element's name, description, properties (merged), container, the diagram it
    /// opens, or the tags it's in. A `parent_id` of "" takes it out of its container, a
    /// `sub_diagram_id` of "" stops it opening one, and `tags` replaces its tags, by id or name
    /// (an empty list takes it out of them all).
    UpdateElement {
        id: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        parent_id: Option<String>,
        #[serde(default)]
        props: Option<Map<String, Value>>,
        #[serde(default)]
        sub_diagram_id: Option<String>,
        #[serde(default)]
        tags: Option<Vec<String>>,
    },
    /// Moves an element's top-left corner to `x`, `y`, as dragging it there would, snapped to
    /// 10 px, half the grid.
    MoveElement {
        id: String,
        x: f64,
        y: f64,
    },
    /// Resizes a resizable element, keeping its top-left corner. Sizes snap to the 20 px grid, or
    /// to 10 px for a group on a high level conceptual diagram.
    ResizeElement {
        id: String,
        width: f64,
        height: f64,
    },
    /// Removes an element and its arrows, by the type's rules: what a container holds stays on
    /// the diagram, outside it, except a deployed component layer's components.
    RemoveElement {
        id: String,
    },
    /// Adds an arrow, with its type's usual properties, then any given, and on a sequence
    /// diagram, whose tags hold its messages, the tags to put it in, by id or name.
    AddConnection {
        #[serde(default, rename = "ref")]
        reference: Option<String>,
        source_id: String,
        target_id: String,
        #[serde(default)]
        props: Option<Map<String, Value>>,
        #[serde(default)]
        tags: Option<Vec<String>>,
    },
    /// Changes an arrow's properties (merged), or on a sequence diagram, the tags its message is
    /// in, replaced by those given by id or name (an empty list takes it out of them all).
    UpdateConnection {
        id: String,
        #[serde(default)]
        props: Map<String, Value>,
        #[serde(default)]
        tags: Option<Vec<String>>,
    },
    /// Moves an arrow's start onto `source_id`, or its end onto `target_id`, or both, keeping
    /// what it is and its line style, but not corners drawn for its old ends.
    ReconnectConnection {
        id: String,
        #[serde(default)]
        source_id: Option<String>,
        #[serde(default)]
        target_id: Option<String>,
    },
    RemoveConnection {
        id: String,
    },
    /// Moves an arrow to `index` (from 0) in the diagram's order of arrows: for a sequence
    /// diagram, its message to that place in time, 0 being the first, at the top.
    MoveConnection {
        id: String,
        index: usize,
    },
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

    /// An arrow's end: an element, or, where the type allows it, another arrow, by id or ref.
    fn end_id(&self, text: &str) -> Result<ElementId, String> {
        let id = ElementId(
            self.refs
                .get(text)
                .cloned()
                .unwrap_or_else(|| text.to_owned()),
        );
        if self.eng.element(&id).is_none() && self.eng.arrow_end(&id).is_none() {
            return Err(if T::ARROWS_ON_ARROWS {
                format!("there's no element or {} “{text}”", T::ID.arrow_noun().one)
            } else {
                format!("there's no element “{text}”")
            });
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

    /// The tags `given` to put an element in: none on a diagram whose tags hold its arrows.
    fn element_tag_ids(&self, given: &[String]) -> Result<Vec<String>, String> {
        if T::ID.tags_hold_arrows() && !given.is_empty() {
            return Err(format!(
                "a {} diagram's participants aren't in tags, and always show; put its {} in tags with add_connection's or update_connection's tags",
                T::ID.label().to_lowercase(),
                T::ID.arrow_noun().many
            ));
        }
        self.tag_ids(given)
    }

    /// The tags `given` to put an arrow in: only where tags hold arrows.
    fn arrow_tag_ids(&self, given: &[String]) -> Result<Vec<String>, String> {
        if !T::ID.tags_hold_arrows() {
            return Err(
                "only a sequence diagram's messages are in tags; put elements in tags with add_element's or update_element's tags".into(),
            );
        }
        self.tag_ids(given)
    }

    fn connection_id(&self, text: &str) -> Result<ConnectionId, String> {
        let id = ConnectionId(
            self.refs
                .get(text)
                .cloned()
                .unwrap_or_else(|| text.to_owned()),
        );
        if self.eng.connection(&id).is_none() {
            return Err(format!("there's no {} “{text}”", T::ID.arrow_noun().one));
        }
        Ok(id)
    }

    fn kind(text: &str) -> Result<T::Kind, String> {
        serde_json::from_value(Value::String(text.to_owned())).map_err(|_| {
            let kinds: Vec<String> = T::kinds()
                .into_iter()
                .filter_map(|k| {
                    serde_json::to_value(k.kind)
                        .ok()?
                        .as_str()
                        .map(str::to_owned)
                })
                .collect();
            format!(
                "“{text}” isn't a kind of element here; use one of {}",
                kinds.join(", ")
            )
        })
    }

    fn apply(&mut self, op: &EditOp) -> Result<String, String> {
        match op {
            EditOp::AddElement {
                reference,
                kind,
                label,
                description,
                parent_id,
                x,
                y,
                props,
                tags,
            } => {
                let tags = tags
                    .as_deref()
                    .map(|t| self.element_tag_ids(t))
                    .transpose()?;
                let kind = Self::kind(kind)?;
                let parent = parent_id
                    .as_deref()
                    .map(|p| self.element_id(p))
                    .transpose()?;
                if let Some(parent) = &parent {
                    let holder = self.eng.element(parent).map(|e| e.kind);
                    let can_hold = holder.is_some_and(|h| T::info(h).can_contain.contains(&kind));
                    if !can_hold {
                        return Err(format!(
                            "a {} can't go inside “{}”",
                            T::info(kind).label.to_lowercase(),
                            self.eng.label_of(parent).unwrap_or_default()
                        ));
                    }
                }
                let before: Vec<ElementId> =
                    self.eng.elements().iter().map(|e| e.id.clone()).collect();
                match (parent.clone(), x.zip(*y)) {
                    (Some(parent), None) => {
                        self.eng.select(&parent);
                        self.eng.add_at_free_position(kind);
                    }
                    (_, Some((x, y))) => {
                        let info = T::info(kind);
                        let size = T::new_size_of(&self.eng, info);
                        self.eng.palette_drop(
                            kind,
                            Point::new(x + size.width / 2.0, y + size.height / 2.0),
                        );
                    }
                    (None, None) => {
                        self.eng.clear_selection();
                        self.eng.add_at_free_position(kind);
                    }
                }
                let id = self
                    .eng
                    .selected_id()
                    .cloned()
                    .filter(|id| !before.contains(id))
                    .ok_or("the element couldn't be added")?;
                if let Some(r) = reference {
                    self.refs.insert(r.clone(), id.0.clone());
                }
                if let Some(tags) = tags {
                    self.eng.replace(&id, |mut e| {
                        e.tags = tags;
                        e
                    });
                }
                // A parent it couldn't be added into as its kind, such as a component that's a
                // database by its props, is set with them.
                let outside = parent
                    .as_ref()
                    .filter(|p| {
                        self.eng.element(&id).and_then(|e| e.parent_id.as_ref()) != Some(*p)
                    })
                    .map(|p| Some(p.clone()));
                if label.is_some() || description.is_some() || props.is_some() || outside.is_some()
                {
                    self.update(
                        &id,
                        label.clone(),
                        description.clone(),
                        outside,
                        props.as_ref(),
                    )?;
                }
                Ok(format!(
                    "Added {} “{}” ({id}).",
                    T::info(kind).label.to_lowercase(),
                    self.eng.label_of(&id).unwrap_or_default()
                ))
            }
            EditOp::UpdateElement {
                id,
                label,
                description,
                parent_id,
                props,
                sub_diagram_id,
                tags,
            } => {
                let id = self.element_id(id)?;
                if let Some(tags) = tags {
                    let tags = self.element_tag_ids(tags)?;
                    self.eng.replace(&id, |mut e| {
                        e.tags = tags;
                        e
                    });
                }
                if let Some(sub) = sub_diagram_id {
                    let sub = Some(DiagramId::from(sub.as_str())).filter(|s| !s.0.is_empty());
                    if sub.as_ref() == Some(&self.diagram) {
                        return Err("an element can't open the diagram it's in".into());
                    }
                    self.eng.replace(&id, |mut e| {
                        e.sub_diagram_id = sub;
                        e
                    });
                }
                let parent = match parent_id.as_deref() {
                    None => None,
                    Some("") => Some(None),
                    Some(p) => Some(Some(self.element_id(p)?)),
                };
                let arrows_before = self.eng.connections().to_vec();
                self.update(
                    &id,
                    label.clone(),
                    description.clone(),
                    parent,
                    props.as_ref(),
                )?;
                // The type's rules may change arrows with it, such as a database's port.
                let changed: Vec<String> = self
                    .eng
                    .connections()
                    .iter()
                    .filter(|c| {
                        arrows_before
                            .iter()
                            .any(|b| b.id == c.id && b.props != c.props)
                    })
                    .map(|c| {
                        format!(
                            "{} ({})",
                            self.eng.arrow_name(&c.source_id, &c.target_id),
                            c.id
                        )
                    })
                    .collect();
                let label = self.eng.label_of(&id).unwrap_or_default();
                Ok(if changed.is_empty() {
                    format!("Updated “{label}”.")
                } else {
                    format!(
                        "Updated “{label}”, and with it {}.",
                        hiero_core::engine::list_labels(&changed)
                    )
                })
            }
            EditOp::MoveElement { id, x, y } => {
                let id = self.element_id(id)?;
                let laid = self
                    .eng
                    .laid(&id)
                    .cloned()
                    .ok_or("the element isn't laid out")?;
                let placement = self.eng.move_placement(&laid, Point::new(*x, *y));
                self.eng.commit_move(&id, placement);
                Ok(self.eng.announcement.clone())
            }
            EditOp::ResizeElement { id, width, height } => {
                let id = self.element_id(id)?;
                let laid = self
                    .eng
                    .laid(&id)
                    .cloned()
                    .ok_or("the element isn't laid out")?;
                if !laid.is_resizable {
                    return Err(format!(
                        "a {} can't be resized",
                        laid.info.label.to_lowercase()
                    ));
                }
                let delta = Point::new(width - laid.rect.width, height - laid.rect.height);
                let rect = self.eng.resize_bounds(&laid, Corner::BottomRight, delta);
                self.eng.commit_resize(&id, rect);
                Ok(format!("Resized “{}”.", laid.el.label))
            }
            EditOp::RemoveElement { id } => {
                let id = self.element_id(id)?;
                T::remove(&mut self.eng, &id);
                Ok(self.eng.announcement.clone())
            }
            EditOp::AddConnection {
                reference,
                source_id,
                target_id,
                props,
                tags,
            } => {
                let tags = tags.as_deref().map(|t| self.arrow_tag_ids(t)).transpose()?;
                if !T::ID.has_arrows() {
                    return Err(format!(
                        "{} diagrams have no {}",
                        T::ID.label(),
                        T::ID.arrow_noun().many
                    ));
                }
                let source = self.end_id(source_id)?;
                let target = self.end_id(target_id)?;
                if !self.eng.can_connect(&source, &target) {
                    return Err(format!(
                        "{} can't go from “{}” to “{}”",
                        T::ID.arrow_noun().with_article(),
                        self.eng.end_label(&source),
                        self.eng.end_label(&target)
                    ));
                }
                let id = self.eng.add_connection(&source, &target).ok_or_else(|| {
                    format!(
                        "there's already {} between them",
                        T::ID.arrow_noun().with_article()
                    )
                })?;
                if let Some(r) = reference {
                    self.refs.insert(r.clone(), id.0.clone());
                }
                if let Some(props) = props {
                    self.update_connection(&id, props)?;
                }
                if let Some(tags) = tags {
                    self.eng.set_connection_tags(&id, tags);
                }
                // Described after the props are applied, so it names the arrow's own protocol.
                let message = self
                    .eng
                    .connection(&id)
                    .map_or_else(String::new, |c| T::arrow_added(&self.eng, c));
                Ok(format!("{message} ({id})"))
            }
            EditOp::UpdateConnection { id, props, tags } => {
                let id = self.connection_id(id)?;
                let tags = tags.as_deref().map(|t| self.arrow_tag_ids(t)).transpose()?;
                self.update_connection(&id, props)?;
                if let Some(tags) = tags {
                    self.eng.set_connection_tags(&id, tags);
                }
                Ok(format!("{} updated.", T::ID.arrow_noun().one_capitalized()))
            }
            EditOp::ReconnectConnection {
                id,
                source_id,
                target_id,
            } => {
                use hiero_core::engine::ArrowEnd;
                let id = self.connection_id(id)?;
                if source_id.is_none() && target_id.is_none() {
                    return Err("give a source_id or target_id to move it onto".into());
                }
                for (end, onto) in [(ArrowEnd::Source, source_id), (ArrowEnd::Target, target_id)] {
                    let Some(onto) = onto else {
                        continue;
                    };
                    let element = self.element_id(onto)?;
                    let connection = self.eng.connection(&id).ok_or("the arrow is gone")?;
                    if *end.of(connection) == element {
                        continue;
                    }
                    let name = self.eng.connection_name(connection);
                    if !self.eng.reconnect(&id, end, &element) {
                        return Err(format!(
                            "{name} can't be moved onto “{}”",
                            self.eng.label_of(&element).unwrap_or_default()
                        ));
                    }
                }
                Ok(self.eng.announcement.clone())
            }
            EditOp::RemoveConnection { id } => {
                let id = self.connection_id(id)?;
                self.eng.remove_connection(&id);
                Ok(self.eng.announcement.clone())
            }
            EditOp::MoveConnection { id, index } => {
                let id = self.connection_id(id)?;
                let count = self.eng.connections().len();
                if *index >= count {
                    return Err(format!(
                        "the index must be less than {count}, the number of {}",
                        T::ID.arrow_noun().many
                    ));
                }
                self.eng.move_connection(&id, *index);
                Ok(format!(
                    "{} is now {} of {count}.",
                    T::ID.arrow_noun().one_capitalized(),
                    index + 1
                ))
            }
            EditOp::LayOut => {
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
    }

    fn update(
        &mut self,
        id: &ElementId,
        label: Option<String>,
        description: Option<String>,
        parent: Option<Option<ElementId>>,
        props: Option<&Map<String, Value>>,
    ) -> Result<(), String> {
        let current = self
            .eng
            .element(id)
            .cloned()
            .ok_or("there's no such element")?;
        let mut with = current.clone();
        if let Some(label) = label {
            with.label = label;
        }
        if let Some(description) = description {
            if !T::info(current.kind).has_description {
                return Err(format!(
                    "a {} has no description",
                    T::info(current.kind).label.to_lowercase()
                ));
            }
            with.description = Some(description).filter(|d| !d.trim().is_empty());
        }
        if let Some(props) = props {
            with.props = merge_props(&current.props, props)?;
        }
        T::validate_element(&with)?;
        // What a file of the type checks, such as a C4 element's Structurizr details and look.
        let object = filled(serde_json::to_value(&with).map_err(|e| e.to_string())?);
        T::check_file_element(with.kind, &object, &format!("“{}”", with.label))?;
        if let Some(Some(parent)) = &parent {
            if parent == id
                || hiero_core::engine::descendant_ids(self.eng.elements(), id).contains(parent)
            {
                return Err(format!(
                    "“{}” can't go inside itself or something it holds",
                    current.label
                ));
            }
            let holder = self.eng.element(parent).map(|e| T::info(e.kind));
            if !holder.is_some_and(|h| h.can_contain.contains(&current.kind)) {
                return Err(format!(
                    "a {} can't go inside “{}”",
                    T::info(current.kind).label.to_lowercase(),
                    self.eng.label_of(parent).unwrap_or_default()
                ));
            }
            // What the type has against it, such as a component in a component that isn't a
            // database or storage.
            if let Some(problem) =
                holder.and_then(|h| T::hold_problem(h, hiero_core::engine::Child::Element(&with)))
            {
                return Err(format!(
                    "“{}” can't go inside “{}”: {problem}",
                    with.label,
                    self.eng.label_of(parent).unwrap_or_default()
                ));
            }
        }
        self.eng.select(id);
        let parent = parent.unwrap_or_else(|| current.parent_id.clone());
        T::apply_element(&mut self.eng, id, with, parent);
        Ok(())
    }

    fn update_connection(
        &mut self,
        id: &ConnectionId,
        props: &Map<String, Value>,
    ) -> Result<(), String> {
        let current = self
            .eng
            .connection(id)
            .cloned()
            .ok_or_else(|| format!("there's no such {}", T::ID.arrow_noun().one))?;
        let merged = merge_props(&current.props, props)?;
        T::validate_arrow(&merged)?;
        // What a file of the type checks, such as a C4 relationship's order, which only a
        // dynamic diagram's have.
        let object = filled(serde_json::to_value(&merged).map_err(|e| e.to_string())?);
        let subtype = self.eng.settings().subtype.clone();
        T::check_file_arrow(
            &object,
            subtype.as_deref(),
            &T::ID.arrow_noun().one_capitalized(),
        )?;
        // What its ends allow, such as a cardinality, which only joins of two entities have.
        let kind = |end: &ElementId| self.eng.element(end).map(|e| e.kind);
        let ends = kind(&current.source_id).zip(kind(&current.target_id));
        T::check_arrow_ends(&object, ends)?;
        self.eng.set_connection_props(id, merged);
        Ok(())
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

#[cfg(test)]
mod tests;
