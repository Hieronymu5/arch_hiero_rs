//! Pointer input: pressing, dragging, and releasing on the canvas, while editing and viewing.

mod drag;
mod press;
mod release;
mod viewing;

use hiero_core::engine::{Corner, DiagramType, Laid};

use super::{
    CursorIcon, DiagramView, Drag, Editor, Engine, Focus, HANDLE_TARGET, PaletteDrag, Point, Pos2,
    Transform, Ui, Vec2,
};

/// The pointer over `element`'s resize handles: sideways for handles on its sides.
fn resize_cursor<T: DiagramType>(element: &Laid<T>) -> CursorIcon {
    if element.info.resizable.has_side_handles() {
        CursorIcon::ResizeHorizontal
    } else {
        CursorIcon::ResizeNwSe
    }
}

impl<T: DiagramView> Editor<T> {
    /// What the pointer does to the canvas while editing, this frame.
    pub(super) fn pointer_input(
        &mut self,
        ui: &mut Ui,
        response: &egui::Response,
        xf: Transform,
        rect: egui::Rect,
    ) {
        // Taken once: egui lets go of the payload as it hands it over.
        if let Some(payload) = response.dnd_release_payload::<PaletteDrag>()
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            self.drop_palette_entry(*payload, xf.world(p));
            response.request_focus();
            return;
        }
        let (pressed, pan_pressed, down, released, pos, modifiers) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.primary_pressed(),
                p.secondary_pressed() || p.button_pressed(egui::PointerButton::Middle),
                p.primary_down() || p.secondary_down() || p.middle_down(),
                p.primary_released()
                    || p.secondary_released()
                    || p.button_released(egui::PointerButton::Middle),
                p.interact_pos(),
                i.modifiers,
            )
        });
        let Some(pos) = pos else {
            return;
        };
        let world = xf.world(pos);
        if pan_pressed && response.hovered() {
            // The right and middle buttons scroll from anywhere, over elements and arrows too.
            response.request_focus();
            self.drag = Drag::Pan {
                scroll: self.view.scroll,
                pointer: pos,
            };
        } else if pressed && response.hovered() {
            response.request_focus();
            self.press(pos, world, modifiers, xf);
        } else if down {
            if self.edge_scroll(pos, rect) {
                response.ctx.request_repaint();
            }
            self.drag_to(pos, world, rect);
        }
        if released {
            self.release(world);
        }
        // Double-clicking types a name or an arrow's text in place.
        let double = ui.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
        });
        if double && response.hovered() && matches!(self.drag, Drag::None) {
            self.double_click(pos, world, xf);
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(self.cursor(pos, world, &xf, rect));
        }
    }

    /// Adds the palette's `entry` at `world`, where it was let go.
    fn drop_palette_entry(&mut self, entry: PaletteDrag, world: Point) {
        let index = match entry {
            PaletteDrag::Entry(index) => index,
            PaletteDrag::Item(item) => return self.add_pack_item(item, Some(world)),
        };
        let kinds = T::palette().len();
        if index >= kinds {
            // One of the type's other entries, such as a note.
            self.act(None, |eng| {
                T::add_palette_extra(eng, index - kinds, Some(world));
            });
            self.focus = Focus::Canvas;
        } else if let Some(kind) = T::palette().get(index) {
            self.act(None, |eng| eng.palette_drop_entry(kind, world));
            self.focus = self
                .eng
                .selected_id()
                .cloned()
                .map_or(Focus::Canvas, Focus::Element);
        }
    }

    /// The pointer's look at `pos` on screen, `world` on the canvas: what it's dragging, or
    /// what a press there would pick up.
    fn cursor(&self, pos: Pos2, world: Point, xf: &Transform, rect: egui::Rect) -> CursorIcon {
        match &self.drag {
            // A canvas that can't move shows no hand.
            Drag::Pan { .. } if !self.view.can_scroll(rect) => CursorIcon::Default,
            Drag::Pan { .. } | Drag::Reconnect { .. } => CursorIcon::Grabbing,
            Drag::Move { .. } | Drag::Bend { .. } | Drag::Label { .. } => CursorIcon::Move,
            Drag::Resize { id, .. } => self.eng.laid(id).map_or(CursorIcon::Default, resize_cursor),
            Drag::Select { .. } | Drag::Connect { .. } => CursorIcon::Crosshair,
            Drag::Slide { id, .. } if T::slides_freely(&self.eng, id) => CursorIcon::Move,
            Drag::Slide { .. } => CursorIcon::ResizeVertical,
            Drag::None => self.cursor_over(pos, world, xf),
        }
    }

    /// The pointer's look while nothing's dragged.
    fn cursor_over(&self, pos: Pos2, world: Point, xf: &Transform) -> CursorIcon {
        let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
        if let Some((selected, _)) = self.handle_at(pos, xf)
            && self.tag.applying.is_none()
        {
            resize_cursor(selected)
        } else if self.arrow_end_at(&lines, pos, xf).is_some() {
            CursorIcon::Grab
        } else if self.vertex_at(&lines, pos, xf).is_some() {
            CursorIcon::Move
        } else if lines
            .iter()
            .any(|l| l.labels.iter().any(|(_, r)| r.contains_point(world)))
        {
            // A label that can be dragged along its arrow.
            CursorIcon::Grab
        } else if Self::element_at(&self.eng, world).is_some() {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Default
        }
    }

    /// The selected element and its resize handle at `pos` on screen.
    fn handle_at(&self, pos: Pos2, xf: &Transform) -> Option<(&Laid<T>, Corner)> {
        let selected = self.eng.selected()?;
        let corner = self.handles(selected).into_iter().find(|&corner| {
            let c = xf.pos(Engine::<T>::handle_position(selected, corner));
            egui::Rect::from_center_size(c, Vec2::splat(HANDLE_TARGET)).contains(pos)
        })?;
        Some((selected, corner))
    }
}
