//! Dragging on the canvas: what's picked up follows the pointer, and the view with it.

use crate::editor::{
    BEND_SNAP, DiagramView, Drag, EDGE_SCROLL_SPEED, EDGE_SCROLL_ZONE, Editor, ElementId, Point,
    Pos2, Rect, Routing, SELECT_THRESHOLD, Vec2, constrain_elbow_vertex, end_drag_place,
    position_along_polyline, snap_vertex, with_inserted_vertex, with_moved_vertex,
};

/// How far an arrow, its corner, or its label is dragged before it moves, in canvas pixels
/// across and down together, so a click doesn't move it.
const DRAG_THRESHOLD: f64 = 3.0;

/// Whether the pointer has gone from `start` far enough to move what's dragged.
fn far_enough(start: Point, at: Point) -> bool {
    (at.x - start.x).abs() + (at.y - start.y).abs() > DRAG_THRESHOLD
}

impl<T: DiagramView> Editor<T> {
    /// The selection box being drawn, once the pointer has moved far enough to draw one.
    pub(in crate::editor) fn select_area(&self) -> Option<Rect> {
        let Drag::Select { start, end, .. } = &self.drag else {
            return None;
        };
        let area = Rect::new(
            start.x.min(end.x),
            start.y.min(end.y),
            (end.x - start.x).abs(),
            (end.y - start.y).abs(),
        );
        (area.width.max(area.height) >= SELECT_THRESHOLD).then_some(area)
    }

    /// Selects the elements wholly inside the box, after those already selected in `base`.
    pub(in crate::editor) fn select_inside(&mut self, area: Rect, base: Vec<ElementId>) {
        let inside: Vec<ElementId> = self
            .eng
            .layout()
            .iter()
            .filter(|e| area.contains_rect(&T::drawn_rect(&self.eng, e)))
            .map(|e| e.id().clone())
            .filter(|id| !base.contains(id))
            .collect();
        self.eng.clear_selection();
        self.eng.selection = base.into_iter().chain(inside).collect();
        let count = self.eng.selection.len();
        self.eng.announcement = format!(
            "{count} {} selected.",
            if count == 1 { "element" } else { "elements" }
        );
    }

    /// Whether something is being dragged on the canvas, rather than the canvas itself.
    pub(in crate::editor) fn dragging_on_canvas(&self) -> bool {
        matches!(
            self.drag,
            Drag::Move { .. }
                | Drag::Resize { .. }
                | Drag::Connect { .. }
                | Drag::Reconnect { .. }
                | Drag::Select { .. }
        )
    }

    /// Scrolls the view while something is dragged near or past one of its edges, faster the
    /// further past, so it can be taken into new space. Returns whether it scrolled.
    pub(in crate::editor) fn edge_scroll(&mut self, pos: Pos2, rect: egui::Rect) -> bool {
        if !self.dragging_on_canvas() {
            return false;
        }
        let speed = |over: f32| {
            if over <= 0.0 {
                0.0
            } else {
                (over / EDGE_SCROLL_ZONE).min(1.0) * EDGE_SCROLL_SPEED
            }
        };
        let by = Vec2::new(
            speed(pos.x - (rect.max.x - EDGE_SCROLL_ZONE))
                - speed(rect.min.x + EDGE_SCROLL_ZONE - pos.x),
            speed(pos.y - (rect.max.y - EDGE_SCROLL_ZONE))
                - speed(rect.min.y + EDGE_SCROLL_ZONE - pos.y),
        );
        if by == Vec2::ZERO {
            return false;
        }
        let before = self.view.scroll;
        self.view.scroll -= by;
        self.view.clamp(rect);
        self.view.scroll != before
    }

    /// Moves what's being dragged to the pointer, at `pos` on screen and `world` on the canvas.
    pub(in crate::editor) fn drag_to(&mut self, pos: Pos2, world: Point, rect: egui::Rect) {
        self.drag_pointer = world;
        match &mut self.drag {
            Drag::None => {}
            Drag::Pan { scroll, pointer } => {
                self.view.scroll = *scroll + (pos - *pointer);
                self.view.clamp(rect);
            }
            Drag::Select { end, .. } => *end = world,
            Drag::Resize {
                id,
                corner,
                start,
                rect: r,
            } => {
                if let Some(element) = self.eng.laid(id).cloned() {
                    *r = self.eng.resize_bounds(
                        &element,
                        *corner,
                        Point::new(world.x - start.x, world.y - start.y),
                    );
                }
            }
            Drag::Connect { pointer, .. } => *pointer = world,
            Drag::Move { .. } => self.drag_elements(world),
            Drag::Reconnect { .. } => self.drag_arrow_end(world),
            Drag::Slide { .. } => self.drag_slide(world),
            Drag::Bend { .. } => self.drag_corner(world),
            Drag::Label { .. } => self.drag_label(world),
        }
    }

    /// Moves the element pressed, or the elements selected with it.
    fn drag_elements(&mut self, world: Point) {
        let Drag::Move {
            id,
            grab,
            group,
            moved,
            placements,
        } = &mut self.drag
        else {
            return;
        };
        let Some(element) = self.eng.laid(id).cloned() else {
            return;
        };
        let desired = Point::new(world.x - grab.x, world.y - grab.y);
        if !*moved && (desired.x - element.rect.x).abs() + (desired.y - element.rect.y).abs() < 3.0
        {
            return;
        }
        *moved = true;
        *placements = if *group {
            self.eng.group_placements(Point::new(
                desired.x - element.rect.x,
                desired.y - element.rect.y,
            ))
        } else {
            vec![(id.clone(), self.eng.move_placement(&element, desired))]
        };
    }

    /// Moves the end of an arrow: onto the element under the pointer, or along the border it's on.
    fn drag_arrow_end(&mut self, world: Point) {
        let Drag::Reconnect {
            id,
            end,
            pointer,
            current,
            hover,
            edge,
            ..
        } = &mut self.drag
        else {
            return;
        };
        *pointer = world;
        (*hover, *edge) = end_drag_place(&self.eng, id, *end, current.as_ref(), world);
        let preview = edge.map(|anchor| (id.clone(), *end, anchor));
        self.eng.set_anchor_preview(preview);
    }

    /// Slides an arrow sideways, once it's moved far enough.
    fn drag_slide(&mut self, world: Point) {
        let Drag::Slide {
            id,
            start,
            pointer,
            moved,
            offset,
        } = &mut self.drag
        else {
            return;
        };
        *pointer = world;
        if !*moved && far_enough(*start, world) {
            *moved = true;
        }
        if *moved {
            *offset = T::slide_offset(&self.eng, id, world);
        }
    }

    /// Moves a corner of an arrow, or the one being added to it.
    fn drag_corner(&mut self, world: Point) {
        let Drag::Bend {
            id,
            index,
            is_new,
            start,
            routing,
            base,
            before,
            moved,
            vertices,
        } = &mut self.drag
        else {
            return;
        };
        if !*moved && !far_enough(*start, world) {
            return;
        }
        *moved = true;
        let mut at = snap_vertex(world, BEND_SNAP);
        if *routing == Routing::Elbow {
            at = constrain_elbow_vertex(base, before, *index, *is_new, at, BEND_SNAP);
        }
        *vertices = if *is_new {
            with_inserted_vertex(before, *index, at)
        } else {
            with_moved_vertex(before, *index, at)
        };
        self.eng
            .set_bend_preview(Some((id.clone(), vertices.clone())));
    }

    /// Moves an arrow's label along its line.
    fn drag_label(&mut self, world: Point) {
        let Drag::Label {
            id,
            part,
            start,
            moved,
            position,
        } = &mut self.drag
        else {
            return;
        };
        if !*moved && !far_enough(*start, world) {
            return;
        }
        *moved = true;
        // Along the line as it's drawn without the label's own preview, which doesn't
        // move it.
        let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
        let Some(line) = lines.iter().find(|l| l.id == *id) else {
            return;
        };
        let at = position_along_polyline(&line.points(), world);
        *position = Some(at);
        self.eng.set_label_preview(Some((id.clone(), *part, at)));
    }
}
