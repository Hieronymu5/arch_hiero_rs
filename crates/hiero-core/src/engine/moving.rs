//! Moving and resizing elements, by dragging or with the keyboard.

use super::{
    Child, Corner, DiagramType, Dir, El, ElementId, Engine, GRID, HashMap, HashSet, KindInfo, Laid,
    MIN_CONTAINER_SIZE, MIN_ELEMENT_SIZE, Placement, Point, Rect, ResizeLimits, Size, can_hold,
    clamp_into, content_area, descendant_ids, fmt_num, list_of, resize_element,
    resize_from_top_left, snap_by, snap_to_grid_by,
};

impl<T: DiagramType> Engine<T> {
    /// Where a moved element lands; anything it holds moves with it. An element sits in a
    /// container while it's fully inside the container's content area.
    pub fn move_placement(&self, element: &Laid<T>, desired: Point) -> Placement {
        let step = T::move_step(Child::Element(&element.el));
        let position = snap_to_grid_by(desired, step);
        let rect = Rect::from_parts(position, self.fit_size(element));
        let inside = descendant_ids(&self.elements, element.id());
        let containers: Vec<&Laid<T>> = self
            .containers_for(Child::Element(&element.el), &self.layout)
            .into_iter()
            .filter(|c| c.el.id != *element.id() && !inside.contains(&c.el.id))
            .collect();
        let parent_id = if self.rehoming {
            self.rehomed_parent(element.el.parent_id.as_ref(), &rect, &containers)
        } else {
            containers
                .iter()
                .rev()
                .find(|c| content_area(&c.container_rect()).contains_rect(&rect))
                .map(|p| p.el.id.clone())
        };
        T::constrain_move(
            self,
            element,
            Placement {
                position,
                parent_id,
            },
        )
    }

    /// The size `element` counts as in a container: its area's, or less where its type says
    /// what's drawn of it ends above its bottom (see [`DiagramType::fit_height`]).
    pub fn fit_size(&self, element: &Laid<T>) -> Size {
        let size = element.rect.size();
        T::fit_height(&element.el, element.rect, self.measure)
            .map_or(size, |h| Size::new(size.width, size.height.min(h)))
    }

    /// The selected elements that move when the group moves: those not inside another selected
    /// element, which carries them along with it.
    pub fn group_roots(&self) -> Vec<&Laid<T>> {
        let ids: HashSet<&ElementId> = self.selection.iter().collect();
        let by_id: HashMap<&ElementId, &El<T>> = self.elements.iter().map(|e| (&e.id, e)).collect();
        let inside_selected = |element: &El<T>| {
            let mut seen = HashSet::new();
            let mut current = element.parent_id.as_ref();
            while let Some(id) = current {
                if seen.contains(id) {
                    break;
                }
                if ids.contains(id) {
                    return true;
                }
                seen.insert(id);
                current = by_id.get(id).and_then(|e| e.parent_id.as_ref());
            }
            false
        };
        self.selected_elements()
            .into_iter()
            .filter(|e| !inside_selected(&e.el))
            .collect()
    }

    /// Where each selected element lands when the group moves by `delta`: snapped to the
    /// grid.
    pub fn group_placements(&self, delta: Point) -> Vec<(ElementId, Placement)> {
        let roots = self.group_roots();
        if roots.is_empty() {
            return Vec::new();
        }
        let step = self.group_step();
        let dx = snap_by(delta.x, step);
        let dy = snap_by(delta.y, step);
        let moving: HashSet<ElementId> = roots
            .iter()
            .flat_map(|root| {
                std::iter::once(root.id().clone()).chain(descendant_ids(&self.elements, root.id()))
            })
            .collect();
        roots
            .iter()
            .map(|root| {
                let rect = Rect::new(
                    root.rect.x + dx,
                    root.rect.y + dy,
                    root.rect.width,
                    root.rect.height,
                );
                let containers: Vec<&Laid<T>> = self
                    .containers_for(Child::Element(&root.el), &self.layout)
                    .into_iter()
                    .filter(|c| !moving.contains(&c.el.id))
                    .collect();
                let parent_id = if self.rehoming {
                    self.rehomed_parent(root.el.parent_id.as_ref(), &rect, &containers)
                } else {
                    containers
                        .iter()
                        .rev()
                        .find(|c| content_area(&c.container_rect()).contains_rect(&rect))
                        .map(|p| p.el.id.clone())
                };
                let placement = Placement {
                    position: rect.position(),
                    parent_id,
                };
                (root.id().clone(), T::constrain_move(self, root, placement))
            })
            .collect()
    }

    /// Moves the selected elements together (and anything they hold).
    pub fn commit_group_move(&mut self, placements: &[(ElementId, Placement)]) {
        let moved = placements.iter().any(|(id, p)| {
            self.element(id).is_some_and(|stored| {
                stored.x != p.position.x
                    || stored.y != p.position.y
                    || stored.parent_id != p.parent_id
            })
        });
        if !moved {
            return;
        }
        let elements = self.apply_placements(self.elements.clone(), placements);
        self.set_elements(elements);
        let ids: HashSet<&ElementId> = placements.iter().map(|(id, _)| id).collect();
        let labels: Vec<String> = self
            .elements
            .iter()
            .filter(|e| ids.contains(&e.id))
            .map(|e| e.label.clone())
            .collect();
        self.announcement = format!("{} moved.", list_of(&labels));
    }

    /// Where a dropped element lands: inside a container when its centre falls on one.
    pub fn drop_placement(&self, kind: &'static KindInfo<T::Kind>, desired: Point) -> Placement {
        let size = T::new_size_of(self, kind);
        let step = T::move_step(Child::Entry(kind));
        let position = snap_to_grid_by(desired, step);
        let center = Rect::from_parts(position, size).center();
        let parent = self
            .containers_for(Child::Entry(kind), &self.layout)
            .into_iter()
            .rev()
            .find(|c| c.rect.contains_point(center));
        match parent {
            Some(parent) => Placement {
                position: T::drop_position(self, kind, position, parent),
                parent_id: Some(parent.el.id.clone()),
            },
            None => Placement {
                position,
                parent_id: None,
            },
        }
    }

    pub fn base_drop_position(
        &self,
        kind: &'static KindInfo<T::Kind>,
        position: Point,
        parent: &Laid<T>,
    ) -> Point {
        let size = T::new_size_of(self, kind);
        snap_to_grid_by(
            clamp_into(position, size, content_area(&parent.container_rect())),
            T::move_step(Child::Entry(kind)),
        )
    }

    /// Containers in `layout` that can hold elements of `kind`. Later ones draw on top, so
    /// callers search from the end.
    pub fn containers_for<'a>(
        &self,
        child: Child<'_, T>,
        layout: &'a [Laid<T>],
    ) -> Vec<&'a Laid<T>> {
        layout
            .iter()
            .filter(|e| {
                e.is_container && can_hold::<T>(e.info, child) && T::takes_nothing(&e.el).is_none()
            })
            .collect()
    }

    /// The grid the group of selected elements snaps to: the coarsest of their grids, so none
    /// leaves its own.
    pub fn group_step(&self) -> f64 {
        self.group_roots()
            .iter()
            .map(|e| T::move_step(Child::Element(&e.el)))
            .reduce(f64::max)
            .unwrap_or(GRID)
    }

    /// Moves an element (and anything it holds) to `placement`.
    pub fn commit_move(&mut self, id: &ElementId, placement: Placement) {
        T::commit_move(self, id, placement, None);
    }

    pub fn base_commit_move(&mut self, id: &ElementId, placement: Placement, with: Option<El<T>>) {
        let Some(stored) = self.element(id).cloned() else {
            return;
        };
        let unchanged = stored.x == placement.position.x
            && stored.y == placement.position.y
            && stored.parent_id == placement.parent_id;
        if unchanged && with.is_none() {
            return;
        }
        let dx = placement.position.x - stored.x;
        let dy = placement.position.y - stored.y;
        let mut moved = with.unwrap_or_else(|| stored.clone());
        moved.x = placement.position.x;
        moved.y = placement.position.y;
        moved.parent_id = placement.parent_id;
        let inside = descendant_ids(&self.elements, id);
        let elements = self
            .elements
            .iter()
            .map(|e| {
                if e.id == *id {
                    moved.clone()
                } else if inside.contains(&e.id) {
                    let mut e = e.clone();
                    e.x += dx;
                    e.y += dy;
                    e
                } else {
                    e.clone()
                }
            })
            .collect();
        self.set_elements(elements);
        if !unchanged {
            self.announcement = format!("{}.", T::describe(self, &moved));
        }
    }

    /// Moves elements to their placements, each with anything it holds.
    pub fn apply_placements(
        &self,
        elements: Vec<El<T>>,
        placements: &[(ElementId, Placement)],
    ) -> Vec<El<T>> {
        let mut shifts: HashMap<ElementId, Point> = HashMap::new();
        for (id, placement) in placements {
            if let Some(e) = elements.iter().find(|e| e.id == *id) {
                let shift = Point::new(placement.position.x - e.x, placement.position.y - e.y);
                for child in descendant_ids(&elements, id) {
                    shifts.insert(child, shift);
                }
            }
        }
        elements
            .into_iter()
            .map(|mut e| {
                if let Some((_, p)) = placements.iter().find(|(id, _)| *id == e.id) {
                    e.x = p.position.x;
                    e.y = p.position.y;
                    e.parent_id.clone_from(&p.parent_id);
                } else if let Some(shift) = shifts.get(&e.id) {
                    e.x += shift.x;
                    e.y += shift.y;
                }
                e
            })
            .collect()
    }

    /// What's drawn while elements are being dragged to `placements`.
    pub fn preview_placements(&self, placements: &[(ElementId, Placement)]) -> Vec<Laid<T>> {
        self.lay_out(&self.apply_placements(self.elements.clone(), placements))
    }

    /// What's drawn while an element is being resized to `rect`.
    pub fn preview_resize(&self, id: &ElementId, rect: Rect) -> Vec<Laid<T>> {
        let resized = T::resized(self, self.elements.clone(), id, rect);
        self.lay_out(&T::arrange(self, resized))
    }

    // Keyboard

    /// An arrow key pressed on an element: the type's own rule, or a move by a grid step.
    pub fn arrow_key(&mut self, id: &ElementId, dir: Dir, shift: bool) {
        if T::element_key(self, id, dir, shift) {
            return;
        }
        self.base_arrow_key(id, dir, shift);
    }

    pub fn base_arrow_key(&mut self, id: &ElementId, dir: Dir, shift: bool) {
        let step = if self.in_group(id) {
            self.group_step()
        } else {
            self.element(id)
                .map_or(GRID, |e| T::move_step(Child::Element(e)))
        };
        let offset = dir.offset_by(step, shift);
        if self.in_group(id) {
            let placements = self.group_placements(offset);
            self.commit_group_move(&placements);
            return;
        }
        let Some(element) = self.laid(id).cloned() else {
            return;
        };
        let desired = Point::new(element.rect.x + offset.x, element.rect.y + offset.y);
        let placement = self.move_placement(&element, desired);
        self.commit_move(id, placement);
    }

    /// Delete or Backspace: removes the selected elements, or else the selected arrow.
    pub fn delete_selection(&mut self) -> bool {
        if !self.selected_elements().is_empty() {
            self.remove_selected();
            true
        } else if let Some(id) = self.selected_connection.clone() {
            self.remove_connection(&id);
            true
        } else {
            false
        }
    }

    // Resizing

    /// Where a resize handle sits, centred on its corner, or on the middle of its end for an
    /// element with side handles. Returns the handle's centre.
    pub fn handle_position(element: &Laid<T>, corner: Corner) -> Point {
        let r = element.rect;
        let y = if element.info.resizable.has_side_handles() {
            r.y + r.height / 2.0
        } else if corner == Corner::TopLeft {
            r.y
        } else {
            r.bottom()
        };
        let x = if corner == Corner::TopLeft {
            r.x
        } else {
            r.right()
        };
        Point::new(x, y)
    }

    /// Such as "Resize Sales from the top-left corner", or "from the left end" with side handles.
    pub fn handle_label(element: &Laid<T>, corner: Corner) -> String {
        let where_ = if element.info.resizable.has_side_handles() {
            if corner == Corner::TopLeft {
                "left end"
            } else {
                "right end"
            }
        } else if corner == Corner::TopLeft {
            "top-left corner"
        } else {
            "bottom-right corner"
        };
        format!("Resize {} from the {where_}", element.el.label)
    }

    /// The smallest an element can be resized to, and what it holds that it must stay around.
    /// When its kind sets no `min_size`, the fallback is never larger than the kind's own
    /// starting size, so a small element can always be shrunk back down.
    pub fn base_resize_limits(&self, element: &Laid<T>) -> ResizeLimits {
        ResizeLimits {
            min_size: element.info.min_size.unwrap_or_else(|| {
                let base = if element.is_region {
                    MIN_CONTAINER_SIZE
                } else {
                    MIN_ELEMENT_SIZE
                };
                let start = element.info.size();
                Size::new(base.width.min(start.width), base.height.min(start.height))
            }),
            children: if element.is_container {
                self.layout
                    .iter()
                    .filter(|c| c.el.parent_id.as_ref() == Some(element.id()))
                    .map(|c| c.rect)
                    .collect()
            } else {
                Vec::new()
            },
            unbounded: false,
        }
    }

    /// Where an element goes when one of its corners is moved by `delta`; the opposite corner
    /// stays put.
    pub fn resize_bounds(&self, element: &Laid<T>, corner: Corner, delta: Point) -> Rect {
        if element.info.resizable.is_across_only() {
            let rect = self.resize_bounds_for(element, corner, Point::new(delta.x, 0.0));
            return Rect {
                y: element.rect.y,
                height: element.rect.height,
                ..rect
            };
        }
        self.resize_bounds_for(element, corner, delta)
    }

    pub(super) fn resize_bounds_for(
        &self,
        element: &Laid<T>,
        corner: Corner,
        delta: Point,
    ) -> Rect {
        let ResizeLimits {
            min_size,
            children,
            unbounded,
        } = T::resize_limits(self, element);
        let r = element.rect;
        let step = T::resize_step(&element.el);
        if corner == Corner::BottomRight {
            let desired = Size::new(r.width + delta.x, r.height + delta.y);
            let size = resize_element(
                &element.container_rect(),
                desired,
                min_size,
                &children,
                step,
            );
            return Rect::from_parts(r.position(), size);
        }
        let parent = element
            .el
            .parent_id
            .as_ref()
            .and_then(|p| self.laid(p))
            .filter(|_| !unbounded)
            .map(|p| content_area(&p.container_rect()));
        resize_from_top_left(
            &element.container_rect(),
            Point::new(r.x + delta.x, r.y + delta.y),
            min_size,
            &children,
            parent,
            step,
        )
    }

    /// An arrow key on a resize handle: moves that corner by the element's resize step, or five
    /// grid squares with Shift.
    pub fn resize_key(&mut self, id: &ElementId, corner: Corner, dir: Dir, shift: bool) {
        let Some(element) = self.laid(id).cloned() else {
            return;
        };
        let step = T::resize_step(&element.el);
        let rect = self.resize_bounds(&element, corner, dir.offset_by(step, shift));
        self.commit_resize(id, rect);
    }

    pub fn commit_resize(&mut self, id: &ElementId, rect: Rect) {
        let Some(stored) = self.laid(id).cloned() else {
            return;
        };
        if stored.rect == rect {
            return;
        }
        let resized = T::resized(self, self.elements.clone(), id, rect);
        self.set_elements(resized);
        self.announcement = format!(
            "{} resized to {} by {} grid squares.",
            stored.el.label,
            fmt_num(rect.width / GRID),
            fmt_num(rect.height / GRID)
        );
    }

    pub fn base_resized(&self, elements: Vec<El<T>>, id: &ElementId, rect: Rect) -> Vec<El<T>> {
        elements
            .into_iter()
            .map(|mut e| {
                if e.id == *id {
                    e.x = rect.x;
                    e.y = rect.y;
                    e.width = Some(rect.width);
                    e.height = Some(rect.height);
                }
                e
            })
            .collect()
    }
}
