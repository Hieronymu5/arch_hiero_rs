//! Agents' edits of arrows.

use super::{
    Batch, ConnectionId, Deserialize, DiagramType, ElementId, Map, Serialize, Value, filled,
    merge_props,
};

/// Adds an arrow, with its type's usual properties, then any given, and on a sequence
/// diagram, whose tags hold its messages, the tags to put it in, by id or name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AddConnection {
    #[serde(default, rename = "ref")]
    pub reference: Option<String>,
    pub source_id: String,
    pub target_id: String,
    #[serde(default)]
    pub props: Option<Map<String, Value>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

/// Changes an arrow's properties (merged), or on a sequence diagram, the tags its message is
/// in, replaced by those given by id or name (an empty list takes it out of them all).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateConnection {
    pub id: String,
    #[serde(default)]
    pub props: Map<String, Value>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

/// Moves an arrow's start onto `source_id`, or its end onto `target_id`, or both, keeping
/// what it is and its line style, but not corners drawn for its old ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReconnectConnection {
    pub id: String,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub target_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoveConnection {
    pub id: String,
}

/// Moves an arrow to `index` (from 0) in the diagram's order of arrows: for a sequence
/// diagram, its message to that place in time, 0 being the first, at the top.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoveConnection {
    pub id: String,
    pub index: usize,
}

impl<T: DiagramType> Batch<'_, T> {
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

    /// The tags `given` to put an arrow in: only where tags hold arrows.
    fn arrow_tag_ids(&self, given: &[String]) -> Result<Vec<String>, String> {
        if !T::ID.tags_hold_arrows() {
            return Err(
                "only a sequence diagram's messages are in tags; put elements in tags with add_element's or update_element's tags".into(),
            );
        }
        self.tag_ids(given)
    }

    /// Why an arrow can't join `source` and `target`, when it's for the arrows already there.
    fn arrow_problem(&self, source: &ElementId, target: &ElementId) -> Option<&'static str> {
        let source = self.eng.laid(source)?;
        let target = self.eng.laid(target)?;
        T::can_connect(&self.eng, source, target)
            .then(|| self.eng.arrow_problem(source, target, None))?
    }

    pub(super) fn add_connection(&mut self, op: &AddConnection) -> Result<String, String> {
        let AddConnection {
            reference,
            source_id,
            target_id,
            props,
            tags,
        } = op;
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
            let refusal = format!(
                "{} can't go from “{}” to “{}”",
                T::ID.arrow_noun().with_article(),
                self.eng.end_label(&source),
                self.eng.end_label(&target)
            );
            return Err(match self.arrow_problem(&source, &target) {
                Some(problem) => format!("{refusal}: {problem}"),
                None => refusal,
            });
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
            self.merge_connection_props(&id, props)?;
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

    pub(super) fn update_connection(&mut self, op: &UpdateConnection) -> Result<String, String> {
        let UpdateConnection { id, props, tags } = op;
        let id = self.connection_id(id)?;
        let tags = tags.as_deref().map(|t| self.arrow_tag_ids(t)).transpose()?;
        self.merge_connection_props(&id, props)?;
        if let Some(tags) = tags {
            self.eng.set_connection_tags(&id, tags);
        }
        Ok(format!("{} updated.", T::ID.arrow_noun().one_capitalized()))
    }

    pub(super) fn reconnect_connection(
        &mut self,
        op: &ReconnectConnection,
    ) -> Result<String, String> {
        let ReconnectConnection {
            id,
            source_id,
            target_id,
        } = op;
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

    pub(super) fn remove_connection(&mut self, op: &RemoveConnection) -> Result<String, String> {
        let RemoveConnection { id } = op;
        let id = self.connection_id(id)?;
        self.eng.remove_connection(&id);
        Ok(self.eng.announcement.clone())
    }

    pub(super) fn move_connection(&mut self, op: &MoveConnection) -> Result<String, String> {
        let MoveConnection { id, index } = op;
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

    fn merge_connection_props(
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
