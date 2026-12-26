//! The pointer while viewing: moving the canvas, and opening the diagrams elements open.

use crate::editor::{CLICK_SLOP, CursorIcon, DiagramRequest, DiagramView, Drag, Editor, Ui};

impl<T: DiagramView> Editor<T> {
    /// While viewing: any button drags the canvas around, and clicking an element that opens a
    /// diagram opens it.
    pub(in crate::editor) fn view_pointer_input(
        &mut self,
        ui: &mut Ui,
        response: &egui::Response,
        rect: egui::Rect,
    ) {
        let (pressed, down, released, pos) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.primary_pressed()
                    || p.secondary_pressed()
                    || p.button_pressed(egui::PointerButton::Middle),
                p.primary_down() || p.secondary_down() || p.middle_down(),
                p.primary_released()
                    || p.secondary_released()
                    || p.button_released(egui::PointerButton::Middle),
                p.interact_pos(),
            )
        });
        let Some(pos) = pos else {
            return;
        };
        if pressed && response.hovered() {
            response.request_focus();
            self.drag = Drag::Pan {
                scroll: self.view.scroll,
                pointer: pos,
            };
        } else if down && let Drag::Pan { scroll, pointer } = self.drag {
            self.view.scroll = scroll + (pos - pointer);
            self.view.clamp(rect);
        }
        let xf = self.view.transform(rect);
        // A click that didn't move the canvas opens the diagram of the element under it.
        if released
            && response.hovered()
            && let Drag::Pan { pointer, .. } = self.drag
            && (pos - pointer).length() < CLICK_SLOP
            && let Some((id, _)) = self.opener_at(xf.world(pos))
        {
            self.request = Some(DiagramRequest::Open {
                diagram: id.clone(),
                viewing: true,
            });
        }
        if released {
            self.drag = Drag::None;
        }
        if response.hovered() {
            let opener = match self.drag {
                Drag::Pan { .. } => None,
                _ => self
                    .opener_at(xf.world(pos))
                    .map(|(_, name)| name.to_owned()),
            };
            // A canvas that can't move shows no hand.
            let movable = self.view.can_scroll(rect);
            ui.ctx().set_cursor_icon(match (&self.drag, &opener) {
                (Drag::Pan { .. }, _) if movable => CursorIcon::Grabbing,
                (Drag::Pan { .. }, _) => CursorIcon::Default,
                (_, Some(_)) => CursorIcon::PointingHand,
                _ if movable => CursorIcon::Grab,
                _ => CursorIcon::Default,
            });
            if let Some(name) = opener {
                egui::Tooltip::always_open(
                    ui.ctx().clone(),
                    ui.layer_id(),
                    self.salt.with("opens"),
                    egui::PopupAnchor::Pointer,
                )
                .show(|ui| ui.label(format!("Open “{name}”")));
            }
        }
    }
}
