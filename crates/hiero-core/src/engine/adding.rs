//! Adding elements: where a new one goes, and what it's put in.

use super::{
    Child, Created, DiagramType, El, Element, ElementId, Engine, KindInfo, Placement, Point, Rect,
    child_placement_area, find_free_position, placement_area, snap_to_grid_by,
};

impl<T: DiagramType> Engine<T> {
    /// Adds an element of `kind` at a free spot, as a palette click does.
    pub fn add_at_free_position(&mut self, kind: T::Kind) {
        self.add_entry_at_free_position(T::info(kind));
    }

    /// Adds an element from the palette entry `entry` at a free spot. A type can offer one
    /// kind in several entries, such as a C4 container for each container type, and tell
    /// them apart in its `created` hook.
    pub fn add_entry_at_free_position(&mut self, entry: &'static KindInfo<T::Kind>) {
        T::add_at_free_position(self, entry);
    }

    pub fn base_add_at_free_position(&mut self, kind: &'static KindInfo<T::Kind>) {
        let size = T::new_size_of(self, kind);
        let container = self
            .containers_for(Child::Entry(kind), &self.layout)
            .into_iter()
            .find(|c| Some(&c.el.id) == self.selected_id())
            .cloned();
        if let Some(container) = container {
            let siblings: Vec<Rect> = self
                .layout
                .iter()
                .filter(|e| e.el.parent_id.as_ref() == Some(&container.el.id))
                .map(|e| e.rect)
                .collect();
            let position = find_free_position(
                &siblings,
                size,
                child_placement_area(&container.container_rect()),
            );
            self.add(
                kind,
                Placement {
                    position,
                    parent_id: Some(container.el.id.clone()),
                },
            );
            return;
        }
        let preferred = T::preferred_position(self, kind);
        let free = preferred.is_some_and(|p| {
            let spot = Rect::from_parts(p, size);
            !self
                .layout
                .iter()
                .any(|e| e.el.parent_id.is_none() && e.rect.overlaps(&spot))
        });
        let position = match preferred {
            Some(p) if free => p,
            _ => {
                let rects: Vec<Rect> = self.layout.iter().map(|e| e.rect).collect();
                find_free_position(&rects, size, placement_area(&rects))
            }
        };
        self.add(
            kind,
            Placement {
                position,
                parent_id: None,
            },
        );
    }

    /// Adds a kind dropped from the palette, centred on the drop point.
    pub fn palette_drop(&mut self, kind: T::Kind, point: Point) {
        self.palette_drop_entry(T::info(kind), point);
    }

    /// Adds an element from the palette entry `entry` dropped at `point`, centred on it.
    pub fn palette_drop_entry(&mut self, kind: &'static KindInfo<T::Kind>, point: Point) {
        let size = T::new_size_of(self, kind);
        let desired = Point::new(point.x - size.width / 2.0, point.y - size.height / 2.0);
        let placement = self.drop_placement(kind, desired);
        self.add(kind, placement);
    }

    /// Adds an element of `kind` at `placement`, with anything added with it, and selects it.
    pub fn add(&mut self, kind: &'static KindInfo<T::Kind>, placement: Placement) {
        let Created { added, existing } = T::created(self, kind, placement);
        let existing = existing.unwrap_or_else(|| self.elements.clone());
        let Some(first) = added.first().cloned() else {
            return;
        };
        let with: Vec<El<T>> = added[1..].to_vec();
        self.set_elements(existing.into_iter().chain(added).collect());
        self.select(&first.id);
        let holding = if with.is_empty() {
            String::new()
        } else {
            let kind_label = self.kind_of(&with[0]).label.to_lowercase();
            format!(
                ", with {kind_label}{} {}",
                if with.len() == 1 { "" } else { "s" },
                with.iter()
                    .map(|c| c.label.clone())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let current = self.element(&first.id).cloned().unwrap_or(first);
        self.announcement = format!("{}{holding} added.", T::describe(self, &current));
    }

    /// The usual new element: the kind's label, snapped to the grid.
    pub fn base_created(
        &mut self,
        kind: &'static KindInfo<T::Kind>,
        placement: Placement,
    ) -> Created<T> {
        let step = T::move_step(Child::Entry(kind));
        let position = snap_to_grid_by(placement.position, step);
        let element = Element {
            id: ElementId(self.new_id()),
            kind: kind.kind,
            label: kind.entry_label().to_owned(),
            description: None,
            parent_id: placement.parent_id,
            sub_diagram_id: None,
            tags: Vec::new(),
            props: T::Props::default(),
            width: None,
            height: None,
            x: position.x,
            y: position.y,
        };
        Created {
            added: vec![element],
            existing: None,
        }
    }
}
