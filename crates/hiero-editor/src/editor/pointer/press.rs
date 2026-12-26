//! Pressing on the canvas: what's picked up or selected there.

use hiero_core::model::ConnectionId;

use crate::editor::{
    ArrowLine, CONNECT_RADIUS, DiagramEditor, DiagramView, Drag, Editor, Engine, Focus, Point,
    Pos2, Transform, vertex_insert_index,
};

/// Whether a press with these keys held adds to the selection, or takes from it.
fn adds(modifiers: egui::Modifiers) -> bool {
    modifiers.shift || modifiers.command || modifiers.ctrl
}

impl<T: DiagramView> Editor<T> {
    /// Presses at `pos` on screen, `world` on the canvas: on the selection's handles before the
    /// arrows, the arrows before the elements, and those before the empty canvas.
    pub(in crate::editor) fn press(
        &mut self,
        pos: Pos2,
        world: Point,
        modifiers: egui::Modifiers,
        xf: Transform,
    ) {
        if self.press_applying(pos, world, &xf)
            || self.press_handle(pos, world, &xf)
            || self.press_connect_handle(pos, world, &xf)
        {
            return;
        }
        let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
        if self.press_arrow_end(&lines, pos, world, &xf)
            || self.press_corner(&lines, pos, world, &xf)
        {
            return;
        }
        // An arrow its tags hide isn't drawn, so can't be picked.
        let hidden = self.tag_hidden();
        let shown: Vec<ArrowLine> = lines
            .into_iter()
            .filter(|l| {
                self.eng.connection(&l.id).is_some_and(|c| {
                    !hidden.contains(&c.source_id) && !hidden.contains(&c.target_id)
                })
            })
            .collect();
        if self.press_label(&shown, world)
            || self.press_line(&shown, pos, world, &xf)
            || self.press_element(world, modifiers)
        {
            return;
        }
        self.press_empty(world, modifiers);
    }

    /// While a tag is applied, a press puts the element in it or takes it out, and moves
    /// nothing; where tags hold arrows, as a sequence diagram's messages, the arrow.
    fn press_applying(&mut self, pos: Pos2, world: Point, xf: &Transform) -> bool {
        if self.tag.applying.is_none() {
            return false;
        }
        if T::ID.tags_hold_arrows() {
            let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
            if let Some(line) = lines.iter().rev().find(|l| l.hit(pos, world, xf)) {
                self.toggle_arrow_in_applying(&line.id);
                return true;
            }
        }
        let Some(id) = Self::element_at(&self.eng, world).map(|e| e.el.id.clone()) else {
            return false;
        };
        self.toggle_in_applying(&id);
        self.focus = Focus::Element(id);
        true
    }

    /// A handle that resizes the selected element.
    fn press_handle(&mut self, pos: Pos2, world: Point, xf: &Transform) -> bool {
        let Some((selected, corner)) = self.handle_at(pos, xf) else {
            return false;
        };
        let (id, rect) = (selected.id().clone(), selected.rect);
        self.drag = Drag::Resize {
            id: id.clone(),
            corner,
            start: world,
            rect,
        };
        self.focus = Focus::Handle(id, corner);
        true
    }

    /// The selected element's handle that makes an arrow from it.
    fn press_connect_handle(&mut self, pos: Pos2, world: Point, xf: &Transform) -> bool {
        let Some(selected) = self.eng.selected() else {
            return false;
        };
        if !T::ID.has_arrows()
            || !Engine::<T>::can_connect_from(selected)
            || (self.connect_handle(xf, selected) - pos).length() > CONNECT_RADIUS + 2.0
        {
            return false;
        }
        self.drag = Drag::Connect {
            source: selected.id().clone(),
            pointer: world,
        };
        true
    }

    /// An end of the selected arrow, to move it onto another element.
    fn press_arrow_end(
        &mut self,
        lines: &[ArrowLine],
        pos: Pos2,
        world: Point,
        xf: &Transform,
    ) -> bool {
        let Some((end, anchor)) = self.arrow_end_at(lines, pos, xf) else {
            return false;
        };
        let Some(id) = self.eng.selected_connection.clone() else {
            return false;
        };
        // The box its end is pinned against, for an arrow whose ends can be moved along
        // their elements' borders: not one drawn on the line of another.
        let rect = lines
            .iter()
            .find(|l| l.id == id)
            .and_then(|l| l.bend.as_ref())
            .filter(|b| b.id == id)
            .and_then(|b| b.line.base.context.as_ref())
            .map(|c| c.rect(end.line_end()));
        let current = self
            .eng
            .connection(&id)
            .zip(rect)
            .map(|(c, rect)| (end.of(c).clone(), rect));
        self.drag = Drag::Reconnect {
            id,
            end,
            anchor,
            pointer: world,
            start: world,
            current,
            hover: None,
            edge: None,
        };
        true
    }

    /// A corner of the selected arrow, to drag it.
    fn press_corner(
        &mut self,
        lines: &[ArrowLine],
        pos: Pos2,
        world: Point,
        xf: &Transform,
    ) -> bool {
        let Some((bend, index)) = self.vertex_at(lines, pos, xf) else {
            return false;
        };
        let vertices = bend.line.geometry.vertices.clone();
        self.drag = Drag::Bend {
            id: bend.id.clone(),
            index,
            is_new: false,
            start: world,
            routing: bend.line.geometry.routing,
            base: bend.line.base.clone(),
            before: vertices.clone(),
            moved: false,
            vertices,
        };
        true
    }

    /// A label of an arrow, such as its caption, selects the arrow, and dragging it moves it
    /// along the line.
    fn press_label(&mut self, lines: &[ArrowLine], world: Point) -> bool {
        if self.viewing {
            return false;
        }
        let label = lines.iter().rev().find_map(|l| {
            l.labels
                .iter()
                .find(|(_, r)| r.contains_point(world))
                .map(|(part, _)| (l.id.clone(), *part))
        });
        let Some((id, part)) = label else {
            return false;
        };
        self.eng.select_connection(&id);
        self.focus = Focus::Canvas;
        self.drag = Drag::Label {
            id,
            part,
            start: world,
            moved: false,
            position: None,
        };
        true
    }

    /// An arrow's line selects it, and dragging it bends or slides it.
    fn press_line(&mut self, lines: &[ArrowLine], pos: Pos2, world: Point, xf: &Transform) -> bool {
        let Some(line) = lines.iter().rev().find(|l| l.hit(pos, world, xf)) else {
            return false;
        };
        let id: ConnectionId = line.id.clone();
        self.eng.select_connection(&id);
        self.focus = Focus::Canvas;
        // Dragging an arrow that bends adds a corner where it was pressed, and drags it.
        if let Some(bend) = &line.bend {
            let geometry = &bend.line.geometry;
            self.drag = Drag::Bend {
                id: bend.id.clone(),
                index: vertex_insert_index(geometry, world),
                is_new: true,
                start: world,
                routing: geometry.routing,
                base: bend.line.base.clone(),
                before: geometry.vertices.clone(),
                moved: false,
                vertices: geometry.vertices.clone(),
            };
            return true;
        }
        self.drag = Drag::Slide {
            id,
            start: world,
            pointer: world,
            moved: false,
            offset: None,
        };
        true
    }

    /// An element, to select and move it, with the others selected if it's one of them.
    fn press_element(&mut self, world: Point, modifiers: egui::Modifiers) -> bool {
        let Some(element) = Self::element_at(&self.eng, world).cloned() else {
            return false;
        };
        let id = element.id().clone();
        self.focus = Focus::Element(id.clone());
        self.selection_before_focus = None;
        if adds(modifiers) {
            self.eng.toggle_selected(&id, None);
            return true;
        }
        let group = self.eng.in_group(&id);
        if !group {
            self.eng.select(&id);
        }
        self.drag = Drag::Move {
            id,
            grab: Point::new(world.x - element.rect.x, world.y - element.rect.y),
            group,
            moved: false,
            placements: Vec::new(),
        };
        true
    }

    /// Empty canvas: stop applying a tag, if one is, clear the selection, unless Shift, Ctrl,
    /// or Cmd is held, and draw a selection box.
    fn press_empty(&mut self, world: Point, modifiers: egui::Modifiers) {
        if self.tag.applying.is_some() {
            self.apply_tag(None);
        }
        let base = if adds(modifiers) {
            self.eng.selection.clone()
        } else {
            self.eng.clear_selection();
            Vec::new()
        };
        self.focus = Focus::Canvas;
        self.selection_before_focus = None;
        self.drag = Drag::Select {
            start: world,
            end: world,
            base,
        };
    }
}
