//! The canvas: what's displayed, hit testing, and painting the scene, the grid, and the overlays.

use super::{
    Align2, ArrowEnd, ArrowLine, Bend, CONNECT_RADIUS, Color32, Corner, Cow, DiagramEditor,
    DiagramView, Drag, END_DOT, END_TARGET, Editor, Engine, Focus, GRID, GridMode, HANDLE, Laid,
    PaletteDrag, Point, Pos2, Rect, Scene, Sense, Size, Slide, Stamp, Stroke, Transform, Ui,
    VERTEX_DOT, VERTEX_TARGET, Vec2, ZOOMED_OUT_PERCENT, color, dark_canvas, grid_mode,
    paint_scene_hiding, palette, paper_colors, selection_color, viewed_area, wheel_scroll,
    without_vertex, world_line,
};

impl<T: DiagramView> Editor<T> {
    /// The text hidden while it's typed over in place.
    pub(super) fn inline_hidden(&self) -> Vec<hiero_core::scene::PlacedText> {
        self.inline
            .as_ref()
            .map(|e| e.hidden.clone())
            .unwrap_or_default()
    }

    pub(super) fn displayed(&self) -> Cow<'_, [Laid<T>]> {
        match &self.drag {
            Drag::Move {
                placements,
                moved: true,
                ..
            } => Cow::Owned(self.eng.preview_placements(placements)),
            Drag::Resize { id, rect, .. } => Cow::Owned(self.eng.preview_resize(id, *rect)),
            _ => Cow::Borrowed(self.eng.layout()),
        }
    }

    pub(super) fn slide(&self) -> Option<Slide<'_>> {
        match &self.drag {
            Drag::Slide {
                id,
                start,
                pointer,
                moved: true,
                offset: Some(offset),
            } => Some(Slide {
                id,
                start: *start,
                pointer: *pointer,
                offset: *offset,
            }),
            _ => None,
        }
    }

    /// The corner of the selected arrow under the screen point `pos`, of `lines`, with the
    /// arrow it bends.
    pub(super) fn vertex_at<'a>(
        &self,
        lines: &'a [ArrowLine],
        pos: Pos2,
        xf: &Transform,
    ) -> Option<(&'a Bend, usize)> {
        let selected = self.eng.selected_connection.as_ref()?;
        let bend = lines.iter().find(|l| l.id == *selected)?.bend.as_ref()?;
        let index = bend
            .line
            .geometry
            .vertices
            .iter()
            .position(|v| (xf.pos(*v) - pos).length() <= VERTEX_TARGET)?;
        Some((bend, index))
    }

    /// The selected arrow's ends, while editing, where they can be dragged onto other
    /// elements: each, and where it's drawn. An arrow drawn on the line of one back the other
    /// way, as a physical diagram's are, starts where that one ends.
    pub(super) fn arrow_ends(&self, lines: &[ArrowLine]) -> Vec<(ArrowEnd, Point)> {
        if self.viewing {
            return Vec::new();
        }
        let Some(id) = self.eng.selected_connection.as_ref() else {
            return Vec::new();
        };
        let (Some(line), Some(connection)) =
            (lines.iter().find(|l| l.id == *id), self.eng.connection(id))
        else {
            return Vec::new();
        };
        if !T::reconnectable(&self.eng, connection) {
            return Vec::new();
        }
        let reversed = line.bend.as_ref().is_some_and(|b| b.id != line.id);
        let (start, end) = if reversed {
            (line.to, line.from)
        } else {
            (line.from, line.to)
        };
        vec![(ArrowEnd::Source, start), (ArrowEnd::Target, end)]
    }

    /// The end of the selected arrow under the screen point `pos`, and where its other end is.
    pub(super) fn arrow_end_at(
        &self,
        lines: &[ArrowLine],
        pos: Pos2,
        xf: &Transform,
    ) -> Option<(ArrowEnd, Point)> {
        let ends = self.arrow_ends(lines);
        let (end, _) = ends
            .iter()
            .find(|(_, p)| (xf.pos(*p) - pos).length() <= END_TARGET)?;
        let anchor = ends.iter().find(|(e, _)| *e == end.other())?.1;
        Some((*end, anchor))
    }

    /// Takes away the corner of the selected arrow under the screen point `pos`, if there is
    /// one. Returns whether there was.
    pub(crate) fn remove_vertex_at(&mut self, pos: Pos2, xf: &Transform) -> bool {
        let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
        let Some((bend, index)) = self.vertex_at(&lines, pos, xf) else {
            return false;
        };
        let (id, geometry) = (bend.id.clone(), &bend.line.geometry);
        let (routing, vertices) = (geometry.routing, without_vertex(&geometry.vertices, index));
        self.act(None, |eng| {
            eng.set_arrow_corners(&id, routing, vertices, "corner removed");
        });
        true
    }

    /// The element under a world point: figures and boxes over the containers they're in.
    pub(super) fn element_at(eng: &Engine<T>, p: Point) -> Option<&Laid<T>> {
        let layout = eng.layout();
        let hit = |e: &&Laid<T>| T::drawn_rect(eng, e).contains_point(p);
        layout
            .iter()
            .rev()
            .find(|e| !e.is_container && hit(e))
            .or_else(|| layout.iter().rev().find(hit))
    }

    pub(super) fn connect_handle(&self, xf: &Transform, element: &Laid<T>) -> Pos2 {
        if let Some(at) = T::connect_handle_at(&self.eng, element) {
            return xf.pos(at);
        }
        // Centred on the middle of the right edge, as in the prototype.
        let r = T::arrow_rect(&self.eng, element);
        xf.pos(Point::new(r.right(), r.y + r.height / 2.0))
    }

    /// Whether the connect handle is over one of `element`'s resize handles, so one of them
    /// can't be pressed.
    #[cfg(feature = "testing")]
    pub(crate) fn connect_handle_covers_a_resize_handle(&self, element: &Laid<T>) -> bool {
        let xf = self.view.transform(egui::Rect::ZERO);
        let connect = self.connect_handle(&xf, element);
        self.handles(element).into_iter().any(|corner| {
            let at = xf.pos(Engine::<T>::handle_position(element, corner));
            (at - connect).length() < CONNECT_RADIUS
        })
    }

    pub(super) fn handles(&self, element: &Laid<T>) -> Vec<Corner> {
        if self.resizing && element.is_resizable {
            vec![Corner::TopLeft, Corner::BottomRight]
        } else {
            Vec::new()
        }
    }

    /// Each element's name and arrow's text, and where on screen to click it.
    fn names_on_canvas(&self, xf: &Transform) -> Vec<(String, egui::Rect)> {
        let layout = self.eng.layout();
        let elements = layout.iter().map(|e| {
            let spot = crate::canvas_names::element_spot(xf.rect(e.rect));
            (e.el.label.clone(), spot)
        });
        let texts =
            T::arrow_texts(&self.eng, layout)
                .into_iter()
                .filter_map(|(id, field, rect)| {
                    let text = T::arrow_text(&self.eng.connection(&id)?.props, field);
                    Some((text, xf.rect(rect)))
                });
        elements.chain(texts).collect()
    }

    pub(super) fn canvas_ui(&mut self, ui: &mut Ui, rect: egui::Rect) {
        let id = self.salt.with("canvas");
        let response = ui.interact(rect, id, Sense::click_and_drag());
        // Screen readers hear the focused element's name and details, as the prototype's
        // hidden text gave them.
        let focused_label = self
            .focused_element()
            .map(|e| self.eng.accessible_label(&e))
            .or_else(|| {
                self.eng
                    .selected_connection
                    .as_ref()
                    .and_then(|c| self.eng.connection(c))
                    .map(|c| self.eng.connection_name(c))
            });
        let label = match focused_label {
            _ if self.viewing => format!(
                "Diagram, {} elements, view only. Use the arrow keys to move around.{}",
                self.eng.elements().len(),
                self.legend_label
                    .as_ref()
                    .map_or_else(String::new, |l| format!(" {l}"))
            ),
            Some(l) => format!("Diagram canvas: {l}"),
            None => format!(
                "Diagram canvas, {} elements. Press Tab to move through them.",
                self.eng.elements().len()
            ),
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, &label));
        // While viewing, the paper is only as big as the drawing, so there's no empty paper to
        // scroll to.
        let area = if self.viewing {
            // The legend can reach past the canvas's edge, and the paper holds it, as it does
            // the badges of the perspective shown, centred on their elements' corners.
            let badges: Vec<Rect> = self
                .eng
                .layout()
                .iter()
                .filter_map(|e| self.badge_rect(e))
                .collect();
            let bounds = hiero_core::tags::bounds_of(
                std::iter::once(self.still_scene().bounds).chain(badges),
            )
            .unwrap_or_default();
            viewed_area(bounds, self.eng.canvas())
        } else {
            self.editing_paper(rect)
        };
        self.view = self.view.with_paper(area);
        // While viewing, a drawing smaller than the window sits in its top-left corner.
        self.view.centred = !self.viewing;
        self.view.clamp(rect);
        // Kept until the diagram is first viewed, if it opens for editing, unless it's a fit
        // to the drawing's size, which is made either way.
        if self.fit_pending && (self.viewing || self.fit_exact) {
            self.fit_pending = false;
            self.start_pending = false;
            let exact = std::mem::take(&mut self.fit_exact);
            // A fit to the drawing's size is to the drawing, editing too, not the canvas.
            let fitted = if exact && !self.viewing {
                viewed_area(self.still_scene().bounds, self.eng.canvas())
            } else {
                area
            };
            self.fit_view(fitted, rect, exact);
        } else if std::mem::take(&mut self.start_pending) {
            let zoom = f64::from(self.view.zoom);
            let shown = Rect::new(
                area.x,
                area.y,
                f64::from(rect.width()) / zoom,
                f64::from(rect.height()) / zoom,
            );
            self.view.show(shown, rect);
        }
        // The camera framing a scene stands in for scrolling to its section.
        let now = ui.input(|i| i.time);
        let framing = self.move_camera(ui.ctx(), area, rect, now);
        if std::mem::take(&mut self.tag.reveal_section) && !framing {
            self.reveal_scene_section(rect);
        }
        let painter = ui.painter_at(rect);
        let dark = dark_canvas(ui.ctx());
        let (paper_color, around) = paper_colors(dark);
        // While viewing, the paper fills the window to its edges, though it scrolls only as far
        // as the drawing goes.
        painter.rect_filled(rect, 0.0, if self.viewing { paper_color } else { around });
        let xf = self.view.transform(rect);
        let paper = xf.rect(area);
        painter.rect_filled(paper, 0.0, paper_color);
        // Viewing never shows the grid.
        if !self.viewing {
            self.paint_grid(&painter, xf, rect, grid_mode(ui.ctx()));
        }

        // Input that changes the view. Cmd or Ctrl with the wheel, and pinching, zoom through
        // egui's `zoom_delta`. Other wheel events, from a mouse wheel or a trackpad, scroll as
        // they come, sideways with Shift.
        let options = ui.ctx().options(|o| o.input_options);
        let (pinch, wheel, hover) = ui.input(|i| {
            let mut wheel = Vec2::ZERO;
            for event in &i.events {
                if let egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } = event
                    && !modifiers.matches_any(options.zoom_modifier)
                {
                    wheel += wheel_scroll(*unit, *delta, modifiers.shift, &options, rect);
                }
            }
            (i.zoom_delta(), wheel, i.pointer.hover_pos())
        });
        if response.hovered() {
            if pinch != 1.0
                && let Some(p) = hover
            {
                self.view.zoom_around(self.view.zoom * pinch, p, rect);
            }
            if wheel != Vec2::ZERO {
                self.view.scroll += wheel;
                self.view.clamp(rect);
            }
        }
        self.zoom_keys(ui, rect);
        let xf = self.view.transform(rect);

        if self.viewing {
            self.view_pointer_input(ui, &response, rect);
        } else {
            self.pointer_input(ui, &response, xf, rect);
        }
        // Text fields cut, copy, and paste their own text.
        if !self.viewing && (response.has_focus() || ui.memory(|m| m.focused().is_none())) {
            self.clipboard_input(ui);
        }
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
            self.keyboard_input(ui, rect);
        }

        self.note_zoomed_out();
        // A corner's drag that ended any way but being let go, such as with Escape, leaves the
        // arrow as it was.
        if !matches!(self.drag, Drag::Bend { .. }) {
            self.eng.set_bend_preview(None);
        }
        if !matches!(self.drag, Drag::Reconnect { .. }) {
            self.eng.set_anchor_preview(None);
        }
        // While elements are dragged, the corners of arrows whose ends all move go with them.
        let shifts = match &self.drag {
            Drag::Move { moved: true, .. } => {
                let displayed = self.displayed();
                self.eng.moved_arrow_shifts(self.eng.layout(), &displayed)
            }
            _ => std::collections::HashMap::new(),
        };
        self.eng.set_shift_preview(shifts);

        // Paint the diagram.
        let xf = self.view.transform(rect);
        crate::canvas_names::note(ui.ctx(), rect, || self.names_on_canvas(&xf));
        let dragging = !matches!(
            self.drag,
            Drag::None | Drag::Pan { .. } | Drag::Select { .. }
        );
        let displayed = self.displayed().into_owned();
        self.tick_scenes(ui.ctx(), now);
        let hidden = self.hidden_now();
        let scene = match self.paint_tagged(&painter, xf, &displayed, dragging, dark, &hidden, now)
        {
            Some(scene) => scene,
            None => {
                let scene = if dragging {
                    T::scene(&self.eng, &displayed, self.slide())
                } else {
                    self.still_scene().clone()
                };
                let hide = self.inline_hidden();
                paint_scene_hiding(&painter, &scene, xf, &mut self.cache, 1.0, dark, &hide);
                scene
            }
        };
        self.paint_link_marks(&painter, &scene, xf, &displayed, dragging, &hidden.elements);
        // Viewing or editing.
        self.paint_perspective(&painter, xf, &displayed, &hidden, now, ui, dragging, dark);
        if !self.viewing {
            self.paint_applying_rings(&painter, xf, &displayed, palette(ui).accent);
        }
        self.paint_link_hover(&painter, xf, &response, ui);
        if !self.viewing {
            self.paint_overlays(&painter, xf, &displayed, &response, ui);
        }
        if self.viewing {
            self.inline = None;
        } else {
            self.inline_ui(ui, xf, id);
        }
    }

    /// Tells the engine whether the diagram is shown at `ZOOMED_OUT_PERCENT` or less, where a
    /// type may draw it simpler, and draws it again when that changes.
    pub(super) fn note_zoomed_out(&mut self) {
        let zoomed_out = self.zoom_percent() <= ZOOMED_OUT_PERCENT;
        if zoomed_out != self.eng.zoomed_out() {
            self.eng.set_zoomed_out(zoomed_out);
            self.scene_cache = None;
            self.tag.cache.clear();
        }
    }

    /// The scene when nothing is being dragged, built again only when the content changed.
    pub(super) fn still_scene(&mut self) -> &Scene {
        let changes = self.eng.changes();
        if self.scene_cache.as_ref().is_none_or(|(c, _)| *c != changes) {
            let mut scene = T::scene(&self.eng, &self.displayed(), None);
            // While viewing, the legend beside the drawing, stamped as an export now would be.
            let legend = self
                .viewing
                .then(|| T::legend(&self.eng, Stamp::today(self.legend_version.clone())))
                .flatten();
            if let Some(legend) = &legend {
                legend.add_to_canvas(&mut scene);
            }
            self.legend_label = legend.map(|l| l.legend.description());
            self.scene_cache = Some((changes, scene));
        }
        let (_, scene) = self.scene_cache.as_ref().expect("built above");
        scene
    }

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

    pub(super) fn paint_overlays(
        &self,
        painter: &egui::Painter,
        xf: Transform,
        layout: &[Laid<T>],
        response: &egui::Response,
        ui: &Ui,
    ) {
        let focused = response.has_focus();
        let selection = selection_color(ui.ctx());
        // Handles are drawn as the prototype's are: in the theme's accent, filled with its
        // surface, so they're light lines on dark in the dark theme and dark on light in the
        // light one.
        let theme = palette(ui);
        let (handle_line, handle_fill) = (theme.accent, theme.surface);
        // Selected arrow.
        let lines = T::arrow_lines(&self.eng, layout, self.slide());
        if let Some(selected) = &self.eng.selected_connection
            && let Some(line) = lines.iter().find(|l| l.id == *selected)
        {
            painter.add(egui::Shape::line(
                line.points().into_iter().map(|p| xf.pos(p)).collect(),
                Stroke::new(6.0, selection.gamma_multiply(0.45)),
            ));
            // Its corners, to drag or double-click away.
            for v in line.bend.iter().flat_map(|b| &b.line.geometry.vertices) {
                painter.circle(
                    xf.pos(*v),
                    VERTEX_DOT,
                    handle_fill,
                    Stroke::new(2.0, handle_line),
                );
            }
            for b in &line.boxes {
                painter.rect_stroke(
                    xf.rect(*b).expand(2.0),
                    3.0,
                    Stroke::new(2.0, selection),
                    egui::StrokeKind::Outside,
                );
            }
            // Its ends, filled, to drag onto other elements: darker when focused or pointed at.
            let hovered = ui.input(|i| i.pointer.hover_pos());
            for (end, at) in self.arrow_ends(&lines) {
                let c = xf.pos(at);
                let lit = (focused && self.focus == Focus::End(selected.clone(), end))
                    || hovered.is_some_and(|h| (h - c).length() <= END_TARGET);
                let (fill, width) = if lit {
                    (theme.text, 2.5)
                } else {
                    (handle_line, 2.0)
                };
                painter.circle(c, END_DOT, fill, Stroke::new(width, handle_fill));
            }
        }
        for element in layout {
            let selected = self.eng.is_selected(element.id());
            let is_focused = focused && self.focus == Focus::Element(element.id().clone());
            if !selected && !is_focused {
                continue;
            }
            let r = xf.rect(T::drawn_rect(&self.eng, element)).expand(3.0);
            if selected {
                painter.rect_stroke(
                    r,
                    4.0,
                    Stroke::new(2.0, selection),
                    egui::StrokeKind::Outside,
                );
            }
            if is_focused {
                let corners = [
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ];
                painter.extend(egui::Shape::dashed_line(
                    &corners,
                    Stroke::new(1.5, Color32::from_rgb(234, 88, 12)),
                    5.0,
                    3.0,
                ));
            }
        }
        if let Some(element) = self
            .eng
            .selected()
            .and_then(|s| layout.iter().find(|l| l.id() == s.id()))
        {
            for corner in self.handles(element) {
                let c = xf.pos(Engine::<T>::handle_position(element, corner));
                let r = egui::Rect::from_center_size(c, Vec2::splat(HANDLE));
                let focused_handle =
                    focused && self.focus == Focus::Handle(element.id().clone(), corner);
                painter.rect_filled(r, 2.0, handle_fill);
                painter.rect_stroke(
                    r,
                    2.0,
                    Stroke::new(if focused_handle { 3.0 } else { 2.0 }, handle_line),
                    egui::StrokeKind::Inside,
                );
            }
            if T::ID.has_arrows() && Engine::<T>::can_connect_from(element) {
                let c = self.connect_handle(&xf, element);
                // A circle with a plus in it: a 6px bar across and one down, 2px thick, so it
                // reads as a handle to make a new arrow from.
                painter.circle(
                    c,
                    CONNECT_RADIUS,
                    handle_fill,
                    Stroke::new(2.0, handle_line),
                );
                painter.line_segment(
                    [c - Vec2::new(3.0, 0.0), c + Vec2::new(3.0, 0.0)],
                    Stroke::new(2.0, handle_line),
                );
                painter.line_segment(
                    [c - Vec2::new(0.0, 3.0), c + Vec2::new(0.0, 3.0)],
                    Stroke::new(2.0, handle_line),
                );
            }
        }
        if let Drag::Connect { source, pointer } = &self.drag
            && let Some(element) = layout.iter().find(|l| l.id() == source)
        {
            let from = T::connect_handle_at(&self.eng, element)
                .unwrap_or_else(|| T::arrow_rect(&self.eng, element).center());
            world_line(
                painter,
                xf,
                &[from, *pointer],
                Stroke::new(2.0, selection),
                true,
            );
            if let Some(target) = self.eng.connect_target_at(source, *pointer)
                && let Some(t) = layout.iter().find(|l| *l.id() == target)
            {
                painter.rect_stroke(
                    xf.rect(t.rect).expand(3.0),
                    4.0,
                    Stroke::new(2.0, selection),
                    egui::StrokeKind::Outside,
                );
            }
        }
        // Moved along its element's border, the arrow itself is drawn there.
        if let Drag::Reconnect {
            end,
            anchor,
            pointer,
            hover,
            edge: None,
            ..
        } = &self.drag
        {
            let free = T::reconnect_point(&self.eng, *anchor, *pointer);
            let points = match end {
                ArrowEnd::Source => [free, *anchor],
                ArrowEnd::Target => [*anchor, free],
            };
            world_line(painter, xf, &points, Stroke::new(2.0, selection), true);
            if let Some(target) = hover
                && let Some(t) = layout.iter().find(|l| l.id() == target)
            {
                painter.rect_stroke(
                    xf.rect(t.rect).expand(3.0),
                    4.0,
                    Stroke::new(2.0, selection),
                    egui::StrokeKind::Outside,
                );
            }
        }
        // The selection box.
        if let Some(area) = self.select_area() {
            let r = xf.rect(area);
            painter.rect_filled(r, 0.0, selection.gamma_multiply(0.1));
            let corners = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            painter.extend(egui::Shape::dashed_line(
                &corners,
                Stroke::new(1.0, selection),
                4.0,
                3.0,
            ));
        }
        // A palette item being dragged over the canvas.
        if let Some(payload) = response.dnd_hover_payload::<PaletteDrag>()
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
            && let Some((size, label)) = T::palette()
                .get(payload.0)
                .map(|kind| (T::new_size_of(&self.eng, kind), kind.entry_label()))
                .or_else(|| {
                    // One of the type's other entries, such as a note: a small box.
                    let extras = T::palette_extras(&self.eng);
                    let extra = extras.get(payload.0.checked_sub(T::palette().len())?)?;
                    Some((Size::new(100.0, 32.0), extra.label))
                })
        {
            let world = xf.world(p);
            let ghost = Rect::new(
                world.x - size.width / 2.0,
                world.y - size.height / 2.0,
                size.width,
                size.height,
            );
            painter.rect_stroke(
                xf.rect(ghost),
                4.0,
                Stroke::new(1.5, selection),
                egui::StrokeKind::Middle,
            );
            painter.text(
                xf.pos(ghost.center()),
                Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(13.0 * xf.zoom.max(0.6)),
                selection,
            );
        }
        let _ = color;
    }
}
