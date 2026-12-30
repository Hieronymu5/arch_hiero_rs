//! The canvas: what's displayed, the view of it, and painting the scene.

mod hit;
mod overlays;

use super::{
    Cow, DiagramEditor, DiagramView, Drag, Editor, Laid, Rect, Scene, Sense, Slide, Stamp,
    Transform, Ui, Vec2, ZOOMED_OUT_PERCENT, dark_canvas, grid_mode, paint_scene_hiding, palette,
    paper_colors, viewed_area, wheel_scroll,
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

    /// Each element's name and arrow's text, and where on screen to click it.
    fn names_on_canvas(&self, xf: &Transform) -> Vec<(String, egui::Rect)> {
        let layout = self.eng.layout();
        let elements = layout.iter().map(|e| {
            let area = xf.rect(e.rect);
            let mut spot = crate::canvas_names::element_spot(area);
            // On the border of one that's picked through, such as a physical overlay.
            if !T::is_at(&self.eng, e, xf.world(spot.center())) {
                spot = spot.translate(area.center_top() - spot.center());
            }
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

    /// The canvas, a frame at a time: its view, what the pointer and keys do to it, and then
    /// the drawing as that leaves it.
    pub(super) fn canvas_ui(&mut self, ui: &mut Ui, rect: egui::Rect) {
        let id = self.salt.with("canvas");
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let label = self.canvas_label();
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, &label));

        let area = self.paper_area(rect);
        self.place_view(area, rect);
        // The camera framing a scene stands in for scrolling to its section.
        let now = ui.input(|i| i.time);
        let framing = self.move_camera(ui.ctx(), area, rect, now);
        if std::mem::take(&mut self.tag.reveal_section) && !framing {
            self.reveal_scene_section(rect);
        }
        let painter = ui.painter_at(rect);
        self.paint_paper(&painter, area, rect);

        self.wheel_input(ui, &response, rect);
        self.zoom_keys(ui, rect);
        if self.viewing {
            self.view_pointer_input(ui, &response, rect);
        } else {
            let xf = self.view.transform(rect);
            self.pointer_input(ui, &response, xf, rect);
        }
        self.key_input(ui, &response, rect);

        self.note_zoomed_out();
        self.preview_drag();
        self.paint_diagram(ui, &painter, &response, rect, now);
        if self.viewing {
            self.inline = None;
        } else {
            self.inline_ui(ui, self.view.transform(rect), id);
        }
    }

    /// What screen readers hear of the canvas: the focused element's name and details, as the
    /// prototype's hidden text gave them.
    fn canvas_label(&self) -> String {
        let count = self.eng.elements().len();
        if self.viewing {
            let legend = self.legend_label.as_ref();
            return format!(
                "Diagram, {count} elements, view only. Use the arrow keys to move around.{}",
                legend.map_or_else(String::new, |l| format!(" {l}"))
            );
        }
        let focused = self
            .focused_element()
            .map(|e| self.eng.accessible_label(&e))
            .or_else(|| {
                let arrow = self.eng.selected_connection.as_ref()?;
                Some(self.eng.connection_name(self.eng.connection(arrow)?))
            });
        focused.map_or_else(
            || format!("Diagram canvas, {count} elements. Press Tab to move through them."),
            |l| format!("Diagram canvas: {l}"),
        )
    }

    /// The paper shown in `rect`. While viewing, it's only as big as the drawing, so there's no
    /// empty paper to scroll to.
    fn paper_area(&mut self, rect: egui::Rect) -> Rect {
        if !self.viewing {
            return self.editing_paper(rect);
        }
        // The legend can reach past the canvas's edge, and the paper holds it, as it does the
        // badges of the perspective shown, at their elements' corners.
        let badges: Vec<Rect> = self
            .eng
            .layout()
            .iter()
            .filter_map(|e| self.badge_rect(e))
            .collect();
        let bounds =
            hiero_core::tags::bounds_of(std::iter::once(self.still_scene().bounds).chain(badges))
                .unwrap_or_default();
        viewed_area(bounds, self.eng.canvas())
    }

    /// Keeps the view on the paper, `area`, and makes the fit or the move to its start that's
    /// waiting for the canvas's size, `rect`.
    fn place_view(&mut self, area: Rect, rect: egui::Rect) {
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
            let start = if self.viewing {
                hiero_core::geometry::Point::new(area.x, area.y)
            } else {
                super::editing_start(&self.eng)
            };
            let shown = Rect::new(
                start.x,
                start.y,
                f64::from(rect.width()) / zoom,
                f64::from(rect.height()) / zoom,
            );
            self.view.show(shown, rect);
        }
    }

    /// Paints the paper, `area`, and while editing, the grid on it.
    fn paint_paper(&self, painter: &egui::Painter, area: Rect, rect: egui::Rect) {
        let (paper_color, around) = paper_colors(dark_canvas(painter.ctx()));
        // While viewing, the paper fills the window to its edges, though it scrolls only as far
        // as the drawing goes.
        painter.rect_filled(rect, 0.0, if self.viewing { paper_color } else { around });
        let xf = self.view.transform(rect);
        painter.rect_filled(xf.rect(area), 0.0, paper_color);
        // Viewing never shows the grid.
        if !self.viewing {
            self.paint_grid(painter, xf, rect, grid_mode(painter.ctx()));
        }
    }

    /// Cmd or Ctrl with the wheel, and pinching, zoom through egui's `zoom_delta`. Other wheel
    /// events, from a mouse wheel or a trackpad, scroll as they come, sideways with Shift.
    fn wheel_input(&mut self, ui: &Ui, response: &egui::Response, rect: egui::Rect) {
        if !response.hovered() {
            return;
        }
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

    /// The clipboard's keys and, while the canvas has the focus, its own.
    fn key_input(&mut self, ui: &mut Ui, response: &egui::Response, rect: egui::Rect) {
        // Text fields cut, copy, and paste their own text.
        if !self.viewing && (response.has_focus() || ui.memory(|m| m.focused().is_none())) {
            self.clipboard_input(ui);
        }
        if self.takes_direction_key(ui) {
            response.request_focus();
        }
        if response.has_focus() {
            let filter = egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            };
            ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
            self.keyboard_input(ui, rect);
        }
    }

    /// Tells the engine what's being dragged that arrows are drawn by.
    fn preview_drag(&mut self) {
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
    }

    /// Paints the diagram as it is at `now`, with its marks and, while editing, its overlays.
    fn paint_diagram(
        &mut self,
        ui: &mut Ui,
        painter: &egui::Painter,
        response: &egui::Response,
        rect: egui::Rect,
        now: f64,
    ) {
        let dark = dark_canvas(ui.ctx());
        let xf = self.view.transform(rect);
        crate::canvas_names::note(ui.ctx(), rect, || self.names_on_canvas(&xf));
        let dragging = !matches!(
            self.drag,
            Drag::None | Drag::Pan { .. } | Drag::Select { .. }
        );
        let displayed = self.displayed().into_owned();
        self.tick_scenes(ui.ctx(), now);
        let hidden = self.hidden_now();
        let scene = match self.paint_tagged(painter, xf, &displayed, dragging, dark, &hidden, now) {
            Some(scene) => scene,
            None => {
                let scene = if dragging {
                    T::scene(&self.eng, &displayed, self.slide())
                } else {
                    self.still_scene().clone()
                };
                let hide = self.inline_hidden();
                // Without the arrows the perspective fades, which are drawn faint with it.
                let without = self
                    .perspective_arrows(&displayed, &hidden, now, dragging)
                    .map(|arrows| arrows.without_faded);
                let painted = without.as_ref().unwrap_or(&scene);
                paint_scene_hiding(painter, painted, xf, &mut self.cache, 1.0, dark, &hide);
                scene
            }
        };
        self.paint_link_marks(painter, &scene, xf, &displayed, dragging, &hidden.elements);
        // Viewing or editing.
        self.paint_perspective(painter, xf, &displayed, &hidden, now, ui, dragging, dark);
        if !self.viewing {
            self.paint_applying_rings(painter, xf, &displayed, palette(ui).accent);
        }
        self.paint_link_hover(painter, xf, response, ui);
        if !self.viewing {
            self.paint_outlines(painter, xf, &displayed, response, ui);
        }
        self.paint_badges(painter, xf, &displayed, &hidden, now, ui);
        if !self.viewing {
            self.paint_overlays(painter, xf, &displayed, response, ui);
        }
    }

    /// Tells the engine whether the diagram is shown at `ZOOMED_OUT_PERCENT` or less, where a
    /// type may draw it simpler, and draws it again when that changes.
    pub(super) fn note_zoomed_out(&mut self) {
        let zoomed_out = self.zoom_percent() <= ZOOMED_OUT_PERCENT;
        if zoomed_out != self.eng.zoomed_out() {
            self.eng.set_zoomed_out(zoomed_out);
            self.scene_cache = None;
            self.arrows_cache = None;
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
}
