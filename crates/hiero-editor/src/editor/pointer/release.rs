//! Letting go on the canvas: what was dragged is changed, as one undoable step.

use crate::editor::{
    DiagramView, Drag, Editor, ElementId, Placement, Point, Slide, drop_overlapping_vertex,
    end_drag_place,
};

impl<T: DiagramView> Editor<T> {
    /// Lets go of what's being dragged, at `world` on the canvas.
    pub(in crate::editor) fn release(&mut self, world: Point) {
        let area = self.select_area();
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.eng.set_bend_preview(None);
        self.eng.set_label_preview(None);
        self.eng.set_anchor_preview(None);
        match drag {
            Drag::Select { base, .. } => {
                if let Some(area) = area {
                    self.select_inside(area, base);
                }
            }
            Drag::Move {
                id,
                group,
                moved,
                placements,
                ..
            } => self.drop_elements(&id, group, moved, placements),
            Drag::Resize { id, rect, .. } => self.act(None, |eng| eng.commit_resize(&id, rect)),
            Drag::Connect { source, .. } => self.drop_new_arrow(&source, world),
            Drag::Reconnect {
                id,
                end,
                start,
                current,
                ..
            } => match end_drag_place(&self.eng, &id, end, current.as_ref(), world) {
                (Some(target), _) => {
                    self.act(None, |eng| {
                        eng.reconnect(&id, end, &target);
                    });
                }
                // Pressed and let go without moving, it stays where it's routed.
                (None, Some(anchor)) if start.distance(world) >= 3.0 => {
                    self.act(None, |eng| {
                        eng.set_arrow_anchor(&id, end, anchor);
                    });
                }
                _ => {}
            },
            Drag::Slide {
                id,
                start,
                pointer,
                moved: true,
                offset: Some(offset),
            } => {
                let slide = Slide {
                    id: &id,
                    start,
                    pointer,
                    offset,
                };
                self.act(None, |eng| T::commit_slide(eng, slide));
            }
            Drag::Label {
                id,
                part,
                moved: true,
                position: Some(position),
                ..
            } => {
                self.act(None, |eng| {
                    eng.set_label_position(&id, part, Some(position));
                });
            }
            Drag::Bend {
                id,
                index,
                is_new,
                routing,
                moved: true,
                vertices,
                ..
            } => {
                let (vertices, dropped) = drop_overlapping_vertex(&vertices, index);
                let what = if dropped {
                    "corner removed"
                } else if is_new {
                    "corner added"
                } else {
                    "corner moved"
                };
                self.act(None, |eng| {
                    eng.set_arrow_corners(&id, routing, vertices, what);
                });
            }
            _ => {}
        }
    }

    /// Puts the elements moved where they were let go, or, when one of several selected was
    /// only clicked, selects it alone.
    fn drop_elements(
        &mut self,
        id: &ElementId,
        group: bool,
        moved: bool,
        placements: Vec<(ElementId, Placement)>,
    ) {
        if !moved {
            if group {
                self.eng.select(id);
            }
        } else if group {
            self.act(None, |eng| eng.commit_group_move(&placements));
        } else if let Some((_, placement)) = placements.into_iter().next() {
            self.act(None, |eng| eng.commit_move(id, placement));
        }
    }

    /// Adds an arrow from `source` to the element at `world`, if one can be there.
    fn drop_new_arrow(&mut self, source: &ElementId, world: Point) {
        let Some(target) = self.eng.connect_target_at(source, world) else {
            return;
        };
        let mut added = None;
        self.act(None, |eng| added = eng.add_connection(source, &target));
        // Select the new arrow, or the one already there, so its properties can be
        // edited without a second click.
        let drawn = added.or_else(|| {
            self.eng
                .connections()
                .iter()
                .find(|c| c.source_id == *source && c.target_id == target)
                .map(|c| c.id.clone())
        });
        if let Some(id) = drawn {
            self.eng.select_connection(&id);
        }
    }
}
