//! What's painted under and over the drawing while editing: the grid, and what's selected,
//! focused, pointed at, and dragged.

use hiero_core::model::{ConnectionId, ElementId};

use crate::editor::{
    Align2, ArrowEnd, ArrowLine, CONNECT_RADIUS, Color32, DiagramView, Drag, END_DOT, END_TARGET,
    Editor, Engine, Focus, GRID, GridMode, HANDLE, Laid, PaletteDrag, Point, Pos2, Rect, Size,
    Stroke, Transform, Ui, VERTEX_DOT, Vec2, dark_canvas, palette, selection_color, world_line,
};

/// How overlays are painted: where, and in which colours.
struct Overlay<'a> {
    painter: &'a egui::Painter,
    xf: Transform,
    /// The colour of what's selected.
    selection: Color32,
    /// Handles are drawn as the prototype's are: in the theme's accent, filled with its
    /// surface, so they're light lines on dark in the dark theme and dark on light in the
    /// light one.
    handle_line: Color32,
    handle_fill: Color32,
    /// A handle's fill while it's focused or pointed at.
    lit: Color32,
    /// Whether the canvas has the keyboard's focus.
    focused: bool,
}

impl Overlay<'_> {
    /// The selection's outline round `r`, on screen.
    fn outline(&self, r: egui::Rect, corner: f32) {
        self.painter.rect_stroke(
            r,
            corner,
            Stroke::new(2.0, self.selection),
            egui::StrokeKind::Outside,
        );
    }

    /// The outline of the element something dragged would go to, if it's in `layout`.
    fn target<T: DiagramView>(&self, layout: &[Laid<T>], id: &ElementId) {
        if let Some(t) = layout.iter().find(|l| l.id() == id) {
            self.outline(self.xf.rect(t.rect).expand(3.0), 4.0);
        }
    }

    /// A dashed box round `r`, on screen.
    fn dashed(&self, r: egui::Rect, stroke: Stroke, dash: f32) {
        let corners = [
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
            r.left_top(),
        ];
        self.painter
            .extend(egui::Shape::dashed_line(&corners, stroke, dash, 3.0));
    }

    /// The line of an arrow being drawn or moved.
    fn dragged_line(&self, points: &[Point]) {
        let stroke = Stroke::new(2.0, self.selection);
        world_line(self.painter, self.xf, points, stroke, true);
    }

    /// The handle to make a new arrow from, at `c` on screen: a circle with a plus in it, a 6px
    /// bar across and one down, 2px thick.
    fn connect_handle(&self, c: Pos2) {
        let line = Stroke::new(2.0, self.handle_line);
        self.painter
            .circle(c, CONNECT_RADIUS, self.handle_fill, line);
        for arm in [Vec2::new(3.0, 0.0), Vec2::new(0.0, 3.0)] {
            self.painter.line_segment([c - arm, c + arm], line);
        }
    }
}

impl<T: DiagramView> Editor<T> {
    /// Paints the grid on the paper as `mode`: a dot at each point elements snap to, or lines
    /// through them, fainter than the dots.
    pub(super) fn paint_grid(
        &self,
        painter: &egui::Painter,
        xf: Transform,
        clip: egui::Rect,
        mode: GridMode,
    ) {
        let step = GRID as f32 * xf.zoom;
        if step < 6.0 || mode == GridMode::None {
            return;
        }
        // The light grid's grey, as the dark canvas shows it, lighter or darker with the
        // accent's brightness.
        let dark = dark_canvas(painter.ctx());
        let gray = if dark {
            hiero_core::dark::map([200; 3], hiero_core::scene::Tone::Element)
        } else {
            [200; 3]
        };
        let (light_text, dark_text) = crate::theme::foregrounds(painter.ctx());
        let text = if dark { dark_text } else { light_text };
        let dot = text.grid(Color32::from_rgb(gray[0], gray[1], gray[2]));
        let paper = xf.rect(self.editing_paper(clip)).intersect(clip);
        let first_x = ((paper.min.x - xf.origin.x) / step).ceil();
        let first_y = ((paper.min.y - xf.origin.y) / step).ceil();
        if mode == GridMode::Lines {
            let stroke = egui::Stroke::new(1.0, dot.gamma_multiply(0.6));
            let mut x = xf.origin.x + first_x * step;
            while x <= paper.max.x {
                painter.vline(x, paper.y_range(), stroke);
                x += step;
            }
            let mut y = xf.origin.y + first_y * step;
            while y <= paper.max.y {
                painter.hline(paper.x_range(), y, stroke);
                y += step;
            }
            return;
        }
        let mut y = xf.origin.y + first_y * step;
        while y <= paper.max.y {
            let mut x = xf.origin.x + first_x * step;
            while x <= paper.max.x {
                painter.circle_filled(Pos2::new(x, y), 1.0, dot);
                x += step;
            }
            y += step;
        }
    }

    /// How the marks over the drawing are painted.
    fn overlay<'p>(
        painter: &'p egui::Painter,
        xf: Transform,
        response: &egui::Response,
        ui: &Ui,
    ) -> Overlay<'p> {
        let theme = palette(ui);
        Overlay {
            painter,
            xf,
            selection: selection_color(ui.ctx()),
            handle_line: theme.accent,
            handle_fill: theme.surface,
            lit: theme.text,
            focused: response.has_focus(),
        }
    }

    /// Paints the selected arrow, the handles, and what's dragged over the drawing. The
    /// outlines of the elements are apart ([`Editor::paint_outlines`]), under the badges.
    pub(super) fn paint_overlays(
        &self,
        painter: &egui::Painter,
        xf: Transform,
        layout: &[Laid<T>],
        response: &egui::Response,
        ui: &Ui,
    ) {
        let overlay = Self::overlay(painter, xf, response, ui);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let lines = T::arrow_lines(&self.eng, layout, self.slide());
        if let Some(selected) = &self.eng.selected_connection
            && let Some(line) = lines.iter().find(|l| l.id == *selected)
        {
            self.paint_selected_arrow(&overlay, selected, line, &lines, pointer);
        }
        self.paint_handles(&overlay, layout);
        self.paint_dragged_arrow(&overlay, layout);
        // The selection box.
        if let Some(area) = self.select_area() {
            let r = xf.rect(area);
            painter.rect_filled(r, 0.0, overlay.selection.gamma_multiply(0.1));
            overlay.dashed(r, Stroke::new(1.0, overlay.selection), 4.0);
        }
        if let Some(payload) = response.dnd_hover_payload::<PaletteDrag>()
            && let Some(p) = pointer
        {
            self.paint_palette_ghost(&overlay, *payload, p);
        }
    }

    /// The selected arrow, `line` of `lines`, with its corners and ends to drag.
    fn paint_selected_arrow(
        &self,
        overlay: &Overlay<'_>,
        id: &ConnectionId,
        line: &ArrowLine,
        lines: &[ArrowLine],
        pointer: Option<Pos2>,
    ) {
        let (painter, xf) = (overlay.painter, overlay.xf);
        painter.add(egui::Shape::line(
            line.points().into_iter().map(|p| xf.pos(p)).collect(),
            Stroke::new(6.0, overlay.selection.gamma_multiply(0.45)),
        ));
        // Its corners, to drag or double-click away.
        for v in line.bend.iter().flat_map(|b| &b.line.geometry.vertices) {
            painter.circle(
                xf.pos(*v),
                VERTEX_DOT,
                overlay.handle_fill,
                Stroke::new(2.0, overlay.handle_line),
            );
        }
        for b in &line.boxes {
            overlay.outline(xf.rect(*b).expand(2.0), 3.0);
        }
        // Its ends, filled, to drag onto other elements: darker when focused or pointed at.
        for (end, at) in self.arrow_ends(lines) {
            let c = xf.pos(at);
            let lit = (overlay.focused && self.focus == Focus::End(id.clone(), end))
                || pointer.is_some_and(|h| (h - c).length() <= END_TARGET);
            let (fill, width) = if lit {
                (overlay.lit, 2.5)
            } else {
                (overlay.handle_line, 2.0)
            };
            painter.circle(c, END_DOT, fill, Stroke::new(width, overlay.handle_fill));
        }
    }

    /// The outlines of the elements selected, and the one with the keyboard's focus.
    pub(super) fn paint_outlines(
        &self,
        painter: &egui::Painter,
        xf: Transform,
        layout: &[Laid<T>],
        response: &egui::Response,
        ui: &Ui,
    ) {
        let overlay = Self::overlay(painter, xf, response, ui);
        for element in layout {
            let selected = self.eng.is_selected(element.id());
            let focused = overlay.focused && self.focus == Focus::Element(element.id().clone());
            if !selected && !focused {
                continue;
            }
            let r = overlay
                .xf
                .rect(T::drawn_rect(&self.eng, element))
                .expand(3.0);
            if selected {
                overlay.outline(r, 4.0);
            }
            if focused {
                let orange = Color32::from_rgb(234, 88, 12);
                overlay.dashed(r, Stroke::new(1.5, orange), 5.0);
            }
        }
    }

    /// The handles of the element selected alone: to resize it, and to make an arrow from it.
    fn paint_handles(&self, overlay: &Overlay<'_>, layout: &[Laid<T>]) {
        let Some(element) = self
            .eng
            .selected()
            .and_then(|s| layout.iter().find(|l| l.id() == s.id()))
        else {
            return;
        };
        for corner in self.handles(element) {
            let c = overlay
                .xf
                .pos(Engine::<T>::handle_position(element, corner));
            let r = egui::Rect::from_center_size(c, Vec2::splat(HANDLE));
            let focused =
                overlay.focused && self.focus == Focus::Handle(element.id().clone(), corner);
            let width = if focused { 3.0 } else { 2.0 };
            overlay.painter.rect_filled(r, 2.0, overlay.handle_fill);
            overlay.painter.rect_stroke(
                r,
                2.0,
                Stroke::new(width, overlay.handle_line),
                egui::StrokeKind::Inside,
            );
        }
        if T::ID.has_arrows() && Engine::<T>::can_connect_from(element) {
            overlay.connect_handle(self.connect_handle(&overlay.xf, element));
        }
    }

    /// An arrow being drawn, or one whose end is being moved, and the element it would go to.
    fn paint_dragged_arrow(&self, overlay: &Overlay<'_>, layout: &[Laid<T>]) {
        match &self.drag {
            Drag::Connect { source, pointer } => {
                let Some(element) = layout.iter().find(|l| l.id() == source) else {
                    return;
                };
                let from = T::connect_handle_at(&self.eng, element)
                    .unwrap_or_else(|| T::arrow_rect(&self.eng, element).center());
                overlay.dragged_line(&[from, *pointer]);
                if let Some(target) = self.eng.connect_target_at(source, *pointer) {
                    overlay.target(layout, &target);
                }
            }
            // Moved along its element's border, the arrow itself is drawn there.
            Drag::Reconnect {
                end,
                anchor,
                pointer,
                hover,
                edge: None,
                ..
            } => {
                let free = T::reconnect_point(&self.eng, *anchor, *pointer);
                overlay.dragged_line(&match end {
                    ArrowEnd::Source => [free, *anchor],
                    ArrowEnd::Target => [*anchor, free],
                });
                if let Some(target) = hover {
                    overlay.target(layout, target);
                }
            }
            _ => {}
        }
    }

    /// The palette entry `index` being dragged over the canvas, with the pointer at `p`: a box
    /// the size it would be, with its name.
    fn paint_palette_ghost(&self, overlay: &Overlay<'_>, dragged: PaletteDrag, p: Pos2) {
        let entry = match dragged {
            PaletteDrag::Item(item) => Some((T::pack_item_size(&self.eng, item.id), item.label)),
            PaletteDrag::Entry(index) => T::palette()
                .get(index)
                .map(|kind| (T::new_size_of(&self.eng, kind), kind.entry_label()))
                .or_else(|| {
                    // One of the type's other entries, such as a note: a small box.
                    let extras = T::palette_extras(&self.eng);
                    let extra = extras.get(index.checked_sub(T::palette().len())?)?;
                    Some((Size::new(100.0, 32.0), extra.label))
                }),
        };
        let Some((size, label)) = entry else {
            return;
        };
        let xf = overlay.xf;
        let world = xf.world(p);
        let ghost = Rect::new(
            world.x - size.width / 2.0,
            world.y - size.height / 2.0,
            size.width,
            size.height,
        );
        overlay.painter.rect_stroke(
            xf.rect(ghost),
            4.0,
            Stroke::new(1.5, overlay.selection),
            egui::StrokeKind::Middle,
        );
        overlay.painter.text(
            xf.pos(ghost.center()),
            Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.0 * xf.zoom.max(0.6)),
            overlay.selection,
        );
    }
}
