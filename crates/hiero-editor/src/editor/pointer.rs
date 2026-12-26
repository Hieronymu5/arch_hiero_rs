//! Pointer input: pressing, dragging, and releasing on the canvas, while editing and viewing.

use hiero_core::engine::{Corner, DiagramType, Laid};
use hiero_core::model::Resizable;

use super::{
    ArrowLine, BEND_SNAP, CLICK_SLOP, CONNECT_RADIUS, CursorIcon, DiagramEditor, DiagramRequest,
    DiagramView, Drag, EDGE_SCROLL_SPEED, EDGE_SCROLL_ZONE, Editor, ElementId, Engine, Focus,
    HANDLE_TARGET, PaletteDrag, Point, Pos2, Rect, Routing, SELECT_THRESHOLD, Slide, Transform, Ui,
    Vec2, constrain_elbow_vertex, drop_overlapping_vertex, end_drag_place, position_along_polyline,
    snap_vertex, vertex_insert_index, with_inserted_vertex, with_moved_vertex,
};

/// The pointer over `element`'s resize handles: sideways for one resized only across.
fn resize_cursor<T: DiagramType>(element: &Laid<T>) -> CursorIcon {
    if element.info.resizable == Resizable::Width {
        CursorIcon::ResizeHorizontal
    } else {
        CursorIcon::ResizeNwSe
    }
}

impl<T: DiagramView> Editor<T> {
    pub(super) fn pointer_input(
        &mut self,
        ui: &mut Ui,
        response: &egui::Response,
        xf: Transform,
        rect: egui::Rect,
    ) {
        let kinds = T::palette().len();
        // Taken once: egui lets go of the payload as it hands it over.
        if let Some(payload) = response.dnd_release_payload::<PaletteDrag>()
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            let world = xf.world(p);
            if payload.0 >= kinds {
                // One of the type's other entries, such as a note.
                self.act(None, |eng| {
                    T::add_palette_extra(eng, payload.0 - kinds, Some(world));
                });
                self.focus = Focus::Canvas;
            } else if let Some(kind) = T::palette().get(payload.0) {
                self.act(None, |eng| eng.palette_drop_entry(kind, world));
                self.focus = self
                    .eng
                    .selected_id()
                    .cloned()
                    .map_or(Focus::Canvas, Focus::Element);
            }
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
        // Cursor hints.
        if response.hovered() {
            let cursor = match &self.drag {
                // A canvas that can't move shows no hand.
                Drag::Pan { .. } if !self.view.can_scroll(rect) => CursorIcon::Default,
                Drag::Pan { .. } | Drag::Reconnect { .. } => CursorIcon::Grabbing,
                Drag::Move { .. } | Drag::Bend { .. } | Drag::Label { .. } => CursorIcon::Move,
                Drag::Resize { id, .. } => {
                    self.eng.laid(id).map_or(CursorIcon::Default, resize_cursor)
                }
                Drag::Select { .. } | Drag::Connect { .. } => CursorIcon::Crosshair,
                Drag::Slide { id, .. } if T::slides_freely(&self.eng, id) => CursorIcon::Move,
                Drag::Slide { .. } => CursorIcon::ResizeVertical,
                Drag::None => {
                    let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
                    if let Some((selected, _)) = self.handle_at(pos, &xf)
                        && self.tag.applying.is_none()
                    {
                        resize_cursor(selected)
                    } else if self.arrow_end_at(&lines, pos, &xf).is_some() {
                        CursorIcon::Grab
                    } else if self.vertex_at(&lines, pos, &xf).is_some() {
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
            };
            ui.ctx().set_cursor_icon(cursor);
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

    /// While viewing: any button drags the canvas around, and clicking an element that opens a
    /// diagram opens it.
    pub(super) fn view_pointer_input(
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

    pub(super) fn press(
        &mut self,
        pos: Pos2,
        world: Point,
        modifiers: egui::Modifiers,
        xf: Transform,
    ) {
        // While a tag is applied, a press puts the element in it or takes it out, and moves
        // nothing; where tags hold arrows, as a sequence diagram's messages, the arrow.
        if self.tag.applying.is_some() && T::ID.tags_hold_arrows() {
            let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
            let hit = lines.iter().rev().find(|l| l.hit(pos, world, &xf));
            if let Some(line) = hit {
                let id = line.id.clone();
                self.toggle_arrow_in_applying(&id);
                return;
            }
        }
        if self.tag.applying.is_some()
            && let Some(id) = Self::element_at(&self.eng, world).map(|e| e.el.id.clone())
        {
            self.toggle_in_applying(&id);
            self.focus = Focus::Element(id);
            return;
        }
        // Handles of the selected element.
        if let Some((selected, corner)) = self.handle_at(pos, &xf) {
            let (id, rect) = (selected.id().clone(), selected.rect);
            self.drag = Drag::Resize {
                id: id.clone(),
                corner,
                start: world,
                rect,
            };
            self.focus = Focus::Handle(id, corner);
            return;
        }
        if let Some(selected) = self.eng.selected().cloned()
            && T::ID.has_arrows()
            && Engine::<T>::can_connect_from(&selected)
            && (self.connect_handle(&xf, &selected) - pos).length() <= CONNECT_RADIUS + 2.0
        {
            self.drag = Drag::Connect {
                source: selected.id().clone(),
                pointer: world,
            };
            return;
        }
        // Arrows.
        let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
        // An end of the selected arrow, to move it onto another element.
        if let Some((end, anchor)) = self.arrow_end_at(&lines, pos, &xf)
            && let Some(id) = self.eng.selected_connection.clone()
        {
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
            return;
        }
        // A corner of the selected arrow, to drag it.
        if let Some((bend, index)) = self.vertex_at(&lines, pos, &xf) {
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
            return;
        }
        // An arrow its tags hide isn't drawn, so can't be picked.
        let hidden = self.tag_hidden();
        let shown = |l: &&ArrowLine| {
            self.eng
                .connection(&l.id)
                .is_some_and(|c| !hidden.contains(&c.source_id) && !hidden.contains(&c.target_id))
        };
        // A label of an arrow, such as its caption, selects the arrow, and dragging it moves it
        // along the line.
        let label = lines.iter().rev().filter(shown).find_map(|l| {
            l.labels
                .iter()
                .find(|(_, r)| r.contains_point(world))
                .map(|(part, _)| (l.id.clone(), *part))
        });
        if !self.viewing
            && let Some((id, part)) = label
        {
            self.eng.select_connection(&id);
            self.focus = Focus::Canvas;
            self.drag = Drag::Label {
                id,
                part,
                start: world,
                moved: false,
                position: None,
            };
            return;
        }
        let hit = lines
            .iter()
            .rev()
            .filter(shown)
            .find(|l| l.hit(pos, world, &xf));
        if let Some(line) = hit {
            let id = line.id.clone();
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
                return;
            }
            self.drag = Drag::Slide {
                id,
                start: world,
                pointer: world,
                moved: false,
                offset: None,
            };
            return;
        }
        // Elements.
        if let Some(element) = Self::element_at(&self.eng, world).cloned() {
            let id = element.id().clone();
            self.focus = Focus::Element(id.clone());
            self.selection_before_focus = None;
            if modifiers.shift || modifiers.command || modifiers.ctrl {
                self.eng.toggle_selected(&id, None);
                return;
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
            return;
        }
        // Empty canvas: stop applying a tag, if one is, clear the selection, unless Shift,
        // Ctrl, or Cmd is held, and draw a selection box.
        if self.tag.applying.is_some() {
            self.apply_tag(None);
        }
        let base = if modifiers.shift || modifiers.command || modifiers.ctrl {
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

    /// The selection box being drawn, once the pointer has moved far enough to draw one.
    pub(super) fn select_area(&self) -> Option<Rect> {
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
    pub(super) fn select_inside(&mut self, area: Rect, base: Vec<ElementId>) {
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
    pub(super) fn dragging_on_canvas(&self) -> bool {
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
    pub(super) fn edge_scroll(&mut self, pos: Pos2, rect: egui::Rect) -> bool {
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

    pub(super) fn drag_to(&mut self, pos: Pos2, world: Point, rect: egui::Rect) {
        self.drag_pointer = world;
        match &mut self.drag {
            Drag::None => {}
            Drag::Pan { scroll, pointer } => {
                self.view.scroll = *scroll + (pos - *pointer);
                self.view.clamp(rect);
            }
            Drag::Select { end, .. } => *end = world,
            Drag::Move {
                id,
                grab,
                group,
                moved,
                placements,
            } => {
                let Some(element) = self.eng.laid(id).cloned() else {
                    return;
                };
                let desired = Point::new(world.x - grab.x, world.y - grab.y);
                if !*moved
                    && (desired.x - element.rect.x).abs() + (desired.y - element.rect.y).abs() < 3.0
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
            Drag::Reconnect {
                id,
                end,
                pointer,
                current,
                hover,
                edge,
                ..
            } => {
                *pointer = world;
                (*hover, *edge) = end_drag_place(&self.eng, id, *end, current.as_ref(), world);
                let preview = edge.map(|anchor| (id.clone(), *end, anchor));
                self.eng.set_anchor_preview(preview);
            }
            Drag::Slide {
                id,
                start,
                pointer,
                moved,
                offset,
            } => {
                *pointer = world;
                if !*moved && (world.x - start.x).abs() + (world.y - start.y).abs() > 3.0 {
                    *moved = true;
                }
                if *moved {
                    *offset = T::slide_offset(&self.eng, id, world);
                }
            }
            Drag::Bend {
                id,
                index,
                is_new,
                start,
                routing,
                base,
                before,
                moved,
                vertices,
            } => {
                if !*moved && (world.x - start.x).abs() + (world.y - start.y).abs() <= 3.0 {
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
            Drag::Label {
                id,
                part,
                start,
                moved,
                position,
            } => {
                if !*moved && (world.x - start.x).abs() + (world.y - start.y).abs() <= 3.0 {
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
    }

    pub(super) fn release(&mut self, world: Point) {
        let area = self.select_area();
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.eng.set_bend_preview(None);
        self.eng.set_label_preview(None);
        self.eng.set_anchor_preview(None);
        match drag {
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
            } => {
                if !moved {
                    if group {
                        self.eng.select(&id);
                    }
                } else if group {
                    self.act(None, |eng| eng.commit_group_move(&placements));
                } else if let Some((_, placement)) = placements.into_iter().next() {
                    self.act(None, |eng| eng.commit_move(&id, placement));
                }
            }
            Drag::Resize { id, rect, .. } => self.act(None, |eng| eng.commit_resize(&id, rect)),
            Drag::Connect { source, .. } => {
                if let Some(target) = self.eng.connect_target_at(&source, world) {
                    let mut added = None;
                    self.act(None, |eng| added = eng.add_connection(&source, &target));
                    // Select the new arrow, or the one already there, so its properties can be
                    // edited without a second click.
                    let drawn = added.or_else(|| {
                        self.eng
                            .connections()
                            .iter()
                            .find(|c| c.source_id == source && c.target_id == target)
                            .map(|c| c.id.clone())
                    });
                    if let Some(id) = drawn {
                        self.eng.select_connection(&id);
                    }
                }
            }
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
            _ => {}
        }
    }
}
