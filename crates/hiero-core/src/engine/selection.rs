//! Selecting elements and arrows, and what the selection can be put in.

use super::{
    Child, DiagramType, Dir, El, ElementId, Engine, HashSet, KindInfo, Laid, Placement, Point,
    Rect, can_hold, child_placement_area, descendant_ids, find_free_position, placement_area,
};

impl<T: DiagramType> Engine<T> {
    /// The selected element's id while just one is selected.
    pub fn selected_id(&self) -> Option<&ElementId> {
        match self.selection.as_slice() {
            [one] => Some(one),
            _ => None,
        }
    }

    pub fn selected(&self) -> Option<&Laid<T>> {
        self.selected_id().and_then(|id| self.laid(id))
    }

    /// Every selected element still on the diagram, in drawing order.
    pub fn selected_elements(&self) -> Vec<&Laid<T>> {
        let ids: HashSet<&ElementId> = self.selection.iter().collect();
        self.layout
            .iter()
            .filter(|e| ids.contains(&e.el.id))
            .collect()
    }

    pub fn is_selected(&self, id: &ElementId) -> bool {
        self.selection.contains(id)
    }

    /// Whether the element is one of two or more selected, which move and are removed together.
    pub fn in_group(&self, id: &ElementId) -> bool {
        self.selection.len() > 1 && self.is_selected(id)
    }

    /// The element nearest to `id` in the direction `dir`, from centre to centre. How far one is
    /// off to the side counts double, so one straight ahead comes before one at an angle.
    pub fn closest_in_direction(&self, id: &ElementId, dir: Dir) -> Option<&Laid<T>> {
        let from = self.laid(id)?.rect.center();
        let ahead = dir.offset_by(1.0, false);
        let mut best: Option<(f64, &Laid<T>)> = None;
        for other in self.layout.iter().filter(|e| e.id() != id) {
            let to = other.rect.center();
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            let along = dx * ahead.x + dy * ahead.y;
            if along <= 0.0 {
                continue;
            }
            let aside = dx * ahead.y - dy * ahead.x;
            let score = along.hypot(aside * 2.0);
            if best.is_none_or(|(least, _)| score < least) {
                best = Some((score, other));
            }
        }
        best.map(|(_, element)| element)
    }

    /// Selects just this element.
    pub fn select(&mut self, id: &ElementId) {
        self.selection = vec![id.clone()];
        self.selected_connection = None;
    }

    /// Adds the element to `base`, or takes it out, keeping the rest selected.
    pub fn toggle_selected(&mut self, id: &ElementId, base: Option<Vec<ElementId>>) {
        let selection = base.unwrap_or_else(|| self.selection.clone());
        let adding = !selection.contains(id);
        let ids: Vec<ElementId> = if adding {
            selection.into_iter().chain([id.clone()]).collect()
        } else {
            selection.into_iter().filter(|x| x != id).collect()
        };
        let count = format!(
            "{} {} selected",
            ids.len(),
            if ids.len() == 1 {
                "element"
            } else {
                "elements"
            }
        );
        self.selection = ids;
        self.selected_connection = None;
        let label = self.label_of(id).unwrap_or_default().to_owned();
        self.announcement = format!(
            "{label} {} the selection, {count}.",
            if adding { "added to" } else { "removed from" }
        );
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.selected_connection = None;
    }

    /// Kinds of element the selected element could sit in, such as domains.
    pub fn parent_kinds(&self) -> Vec<&'static KindInfo<T::Kind>> {
        let Some(selected) = self.selected() else {
            return Vec::new();
        };
        T::kinds()
            .into_iter()
            .filter(|k| can_hold::<T>(k, Child::Element(&selected.el)))
            .collect()
    }

    /// Containers the selected element could sit in, naming their kind when it could sit in
    /// more than one, such as "CRM (Application)". Not itself, nor anything it holds, where a
    /// kind can hold its own kind. While it's in none, those it's drawn inside come first, the
    /// innermost first, so the one it's in is at the top.
    pub fn parent_options(&self) -> Vec<(ElementId, String)> {
        let Some(selected) = self.selected() else {
            return Vec::new();
        };
        let mixed = self.parent_kinds().len() > 1;
        let inside = descendant_ids(&self.elements, selected.id());
        let mut containers: Vec<_> = self
            .containers_for(Child::Element(&selected.el), &self.layout)
            .into_iter()
            .filter(|c| c.el.id != selected.el.id && !inside.contains(&c.el.id))
            .collect();
        if selected.el.parent_id.is_none() {
            let area = |c: &&Laid<T>| c.rect.width * c.rect.height;
            let (mut around, rest): (Vec<_>, Vec<_>) = containers
                .into_iter()
                .partition(|c| c.rect.contains_rect(&selected.rect));
            around.sort_by(|a, b| area(a).total_cmp(&area(b)));
            containers = around.into_iter().chain(rest).collect();
        }
        containers
            .into_iter()
            .map(|c| {
                let label = if mixed {
                    format!("{} ({})", c.el.label, c.info.label)
                } else {
                    c.el.label.clone()
                };
                (c.el.id.clone(), label)
            })
            .collect()
    }

    /// Such as "Domain" or "Application or Component"; "Inside" when it can be in more than
    /// three kinds, as an ArchiMate element can, which would make a paragraph of a label.
    pub fn parent_field_label(&self) -> Option<String> {
        let labels: Vec<&str> = self.parent_kinds().iter().map(|k| k.label).collect();
        match labels.len() {
            0 => None,
            1..=3 => Some(labels.join(" or ")),
            _ => Some("Inside".to_owned()),
        }
    }

    /// Applies changes from the properties panel. A new container it's already drawn inside
    /// keeps it where it is, only moved down below the container's header if it's over it.
    /// Otherwise a new container moves it to a free spot in that container, or out onto the
    /// canvas.
    pub fn apply_changes(&mut self, id: &ElementId, with: El<T>, parent_id: Option<ElementId>) {
        let Some(selected) = self.laid(id).cloned() else {
            return;
        };
        // An element can't go inside itself or what it holds: it stays where it is.
        let into_itself = parent_id
            .as_ref()
            .is_some_and(|p| p == id || descendant_ids(&self.elements, id).contains(p));
        if parent_id == selected.el.parent_id || into_itself {
            self.replace(id, |_| with);
            return;
        }
        let others: Vec<&Laid<T>> = self.layout.iter().filter(|e| e.el.id != *id).collect();
        let parent = parent_id
            .as_ref()
            .and_then(|p| others.iter().find(|e| e.el.id == *p));
        let position = match parent {
            Some(parent) if parent.rect.contains_rect(&selected.rect) => {
                let area = child_placement_area(&parent.container_rect());
                Point::new(selected.rect.x, selected.rect.y.max(area.y))
            }
            Some(parent) => find_free_position(
                &others
                    .iter()
                    .filter(|e| e.el.parent_id.as_ref() == Some(&parent.el.id))
                    .map(|e| e.rect)
                    .collect::<Vec<_>>(),
                selected.rect.size(),
                child_placement_area(&parent.container_rect()),
            ),
            None => {
                let rects: Vec<Rect> = others.iter().map(|e| e.rect).collect();
                find_free_position(&rects, selected.rect.size(), placement_area(&rects))
            }
        };
        T::commit_move(
            self,
            id,
            Placement {
                position,
                parent_id,
            },
            Some(with),
        );
    }
}
