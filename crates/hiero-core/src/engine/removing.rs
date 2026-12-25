//! Removing elements and arrows, and what goes with them.

use super::{Conn, DiagramType, ElementId, Engine, list_of, without_arrows_on};

impl<T: DiagramType> Engine<T> {
    /// Removes every selected element.
    pub fn remove_selected(&mut self) {
        let selected: Vec<(ElementId, String)> = self
            .selected_elements()
            .iter()
            .map(|e| (e.id().clone(), e.el.label.clone()))
            .collect();
        if let [(id, _)] = selected.as_slice() {
            T::remove(self, id);
            return;
        }
        for (id, _) in &selected {
            if self.element(id).is_some() {
                T::remove(self, id);
            }
        }
        let labels: Vec<String> = selected.into_iter().map(|(_, l)| l).collect();
        self.announcement = format!("{} removed.", list_of(&labels));
    }

    /// Removes an element and its arrows. A removed container's children stay on the diagram,
    /// outside it.
    pub fn base_remove(&mut self, id: &ElementId) {
        let Some(element) = self.element(id).cloned() else {
            return;
        };
        let elements = self
            .elements
            .iter()
            .filter(|e| e.id != *id)
            .cloned()
            .map(|e| {
                if e.parent_id.as_ref() == Some(id) {
                    e.with_parent(None)
                } else {
                    e
                }
            })
            .collect();
        self.set_elements(elements);
        self.remove_connections_of(id);
        self.clear_selection();
        self.announcement = format!("{} removed.", element.label);
    }

    /// Removes the arrows to and from an element, and the arrows on those.
    pub fn remove_connections_of(&mut self, id: &ElementId) {
        let before = self.connections.len();
        let remaining = without_arrows_on(&self.connections, |c| {
            c.source_id == *id || c.target_id == *id
        });
        if remaining.len() != before {
            self.set_connections(remaining);
        }
    }

    /// The arrow an end that isn't an element is on, where the type has `ARROWS_ON_ARROWS`.
    pub fn arrow_end(&self, id: &ElementId) -> Option<&Conn<T>> {
        if !T::ARROWS_ON_ARROWS || self.element(id).is_some() {
            return None;
        }
        self.connections.iter().find(|c| c.id.0 == id.0)
    }

    /// What an arrow's end is called: its element's name, or, for an arrow on another, such as
    /// "Relationship: Server → Portal".
    pub fn end_label(&self, id: &ElementId) -> String {
        if let Some(label) = self.label_of(id) {
            return label.to_owned();
        }
        match self.arrow_end(id) {
            Some(c) => format!(
                "{}: {} → {}",
                T::ID.arrow_noun().one_capitalized(),
                self.label_of(&c.source_id).unwrap_or("?"),
                self.label_of(&c.target_id).unwrap_or("?")
            ),
            None => "?".to_owned(),
        }
    }

    /// Whether an arrow from `source` to `target` could end on an arrow: one of them an
    /// element, the other an arrow between two elements that isn't to or from it.
    pub(super) fn can_connect_to_arrow(&self, source: &ElementId, target: &ElementId) -> bool {
        let joins_elements = |c: &Conn<T>| {
            self.element(&c.source_id).is_some() && self.element(&c.target_id).is_some()
        };
        let clear_of =
            |c: &Conn<T>, element: &ElementId| c.source_id != *element && c.target_id != *element;
        match (self.arrow_end(source), self.arrow_end(target)) {
            (None, Some(c)) => {
                self.element(source).is_some() && joins_elements(c) && clear_of(c, source)
            }
            (Some(c), None) => {
                self.element(target).is_some() && joins_elements(c) && clear_of(c, target)
            }
            _ => false,
        }
    }
}
