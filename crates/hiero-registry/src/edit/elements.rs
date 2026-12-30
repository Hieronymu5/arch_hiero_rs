//! Agents' edits of elements.

use super::{
    Batch, Corner, Deserialize, DiagramId, DiagramType, ElementId, Map, Point, Serialize, Value,
    filled, merge_props,
};

/// Adds an element. With `parent_id` it goes in that container; with `x` and `y` its
/// top-left corner goes there (inside whatever container is there), snapped to 10 px, half
/// the grid, so it can be centred on another element; with neither it goes at a free spot,
/// as a palette click does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AddElement {
    #[serde(default, rename = "ref")]
    pub reference: Option<String>,
    pub kind: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default)]
    pub props: Option<Map<String, Value>>,
    /// The diagram's tags to put it in, by id or name. A sequence diagram's participants are
    /// in none: its tags hold its messages.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

/// Changes an element's name, description, properties (merged), container, the diagram it
/// opens, or the tags it's in. A `parent_id` of "" takes it out of its container, a
/// `sub_diagram_id` of "" stops it opening one, and `tags` replaces its tags, by id or name
/// (an empty list takes it out of them all).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateElement {
    pub id: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub props: Option<Map<String, Value>>,
    #[serde(default)]
    pub sub_diagram_id: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

/// Moves an element's top-left corner to `x`, `y`, as dragging it there would, snapped to
/// 10 px, half the grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoveElement {
    pub id: String,
    pub x: f64,
    pub y: f64,
}

/// Resizes a resizable element, keeping its top-left corner. Sizes snap to the 20 px grid, or
/// to 10 px for a group on a high level conceptual diagram.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResizeElement {
    pub id: String,
    pub width: f64,
    pub height: f64,
}

/// Removes an element and its arrows, by the type's rules: what a container holds stays on
/// the diagram, outside it, except a deployed component layer's components.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoveElement {
    pub id: String,
}

impl<T: DiagramType> Batch<'_, T> {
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

    /// Refuses to put anything in `parent` when it takes nothing, such as a physical overlay.
    fn check_takes_elements(&self, parent: &ElementId) -> Result<(), String> {
        let Some(problem) = self.eng.element(parent).and_then(T::takes_nothing) else {
            return Ok(());
        };
        let name = self.eng.label_of(parent).unwrap_or_default();
        Err(format!("nothing can go inside “{name}”: {problem}"))
    }

    pub(super) fn add_element(&mut self, op: &AddElement) -> Result<String, String> {
        let AddElement {
            reference,
            kind,
            label,
            description,
            parent_id,
            x,
            y,
            props,
            tags,
        } = op;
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
            self.check_takes_elements(parent)?;
        }
        let before: Vec<ElementId> = self.eng.elements().iter().map(|e| e.id.clone()).collect();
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
            .filter(|p| self.eng.element(&id).and_then(|e| e.parent_id.as_ref()) != Some(*p))
            .map(|p| Some(p.clone()));
        if label.is_some() || description.is_some() || props.is_some() || outside.is_some() {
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

    pub(super) fn update_element(&mut self, op: &UpdateElement) -> Result<String, String> {
        let UpdateElement {
            id,
            label,
            description,
            parent_id,
            props,
            sub_diagram_id,
            tags,
        } = op;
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

    pub(super) fn move_element(&mut self, op: &MoveElement) -> Result<String, String> {
        let MoveElement { id, x, y } = op;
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

    pub(super) fn resize_element(&mut self, op: &ResizeElement) -> Result<String, String> {
        let ResizeElement { id, width, height } = op;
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

    pub(super) fn remove_element(&mut self, op: &RemoveElement) -> Result<String, String> {
        let RemoveElement { id } = op;
        let id = self.element_id(id)?;
        T::remove(&mut self.eng, &id);
        Ok(self.eng.announcement.clone())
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
            self.check_takes_elements(parent)?;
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
}
