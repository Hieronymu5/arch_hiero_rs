//! Perspectives: choosing one, badging the elements that have it, and fading those without it.

use super::{
    BADGE_BORDER, BADGE_TEXT, DiagramView, Editor, ElementId, Laid, PerspectiveMarks, Rect, Scene,
    Transform, Ui, badge_height, badge_padding, paint_scene_hiding, palette, pill, tags, uncovered,
};

impl<T: DiagramView> Editor<T> {
    /// The names of the perspectives the diagram's elements have, in alphabetical order.
    pub fn perspective_names(&self) -> Vec<String> {
        let mut names = T::perspectives(&self.eng);
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    /// The perspective shown, if any.
    pub fn perspective(&self) -> Option<&str> {
        self.perspective.as_deref()
    }

    /// Shows the perspective `name`, or none, as choosing it on the page's toolbar does, and
    /// says so to screen readers.
    pub fn set_perspective(&mut self, name: Option<&str>) {
        let name = name.map(str::to_owned);
        if self.perspective != name {
            self.eng.announcement = match &name {
                Some(name) => format!("Showing the {name} perspective."),
                None => "Showing no perspective.".into(),
            };
        }
        self.perspective = name;
    }

    /// The arrows of the diagram drawn alone: its scene less the same scene drawn without
    /// arrows. Made again only when the content changes, or while dragging.
    pub(super) fn arrows_alone(&mut self, displayed: &[Laid<T>], dragging: bool) -> Scene {
        let changes = self.eng.changes();
        if !dragging
            && let Some((c, scene)) = &self.arrows_cache
            && *c == changes
        {
            return scene.clone();
        }
        let slide = self.slide();
        let with = T::scene(&self.eng, displayed, slide);
        let without = T::scene(
            &self.eng.only(|_| true, true).drawing_arrows(|_| false),
            displayed,
            slide,
        );
        let arrows = with.without(&without);
        if !dragging {
            self.arrows_cache = Some((changes, arrows.clone()));
        }
        arrows
    }

    /// Where `element`'s badge is drawn for the perspective shown, in canvas pixels, if it has
    /// one: centred on its top-right corner, as wide as its text in bold at the arrows' text
    /// size, with its padding.
    pub(super) fn badge_rect(&self, element: &Laid<T>) -> Option<Rect> {
        let name = self.perspective.as_deref()?;
        let Some(Some(perspective)) = T::perspective_of(element, name) else {
            return None;
        };
        let text = hiero_core::perspectives::badge_text(&perspective);
        let width = hiero_core::text::MeasureText::width(
            hiero_core::text::font_metrics(),
            text,
            hiero_core::look::ARROW_LABEL_SIZE,
            hiero_core::text::Weight::Bold,
        ) + 2.0 * badge_padding();
        let height = badge_height();
        let corner = T::badge_corner(&self.eng, element);
        Some(Rect::new(
            corner.x - width / 2.0,
            corner.y - height / 2.0,
            width,
            height,
        ))
    }

    /// With a perspective shown, the ids of the elements faded for not having it, and those
    /// badged, each with what its badge says and how opaque it's drawn now (see
    /// [`Editor::paint_perspective`]).
    pub fn perspective_marks(&self, now: f64) -> (Vec<ElementId>, Vec<(ElementId, String, f32)>) {
        let Some(name) = &self.perspective else {
            return (Vec::new(), Vec::new());
        };
        let displayed = self.displayed();
        let (faded, badged) = self.marks_of(name, &displayed, &self.hidden_now(), now);
        (
            faded.into_iter().map(|e| e.id().clone()).collect(),
            badged
                .into_iter()
                .map(|(e, p, opacity)| {
                    let text = hiero_core::perspectives::badge_text(&p).to_owned();
                    (e.id().clone(), text, opacity)
                })
                .collect(),
        )
    }

    /// Of `displayed`, the elements faded for not having the perspective `name`, and those
    /// badged with it, each with how opaque its badge is drawn at `now`. While tags or scenes
    /// hide some elements (`hidden`), or a scene is shown, they decide what's seen: a badge is
    /// drawn as its element is, faint with it when a scene hides it and fading in and out with
    /// it, and gone with it when tags hide it; and none is faded for want of the perspective.
    pub(super) fn marks_of<'a>(
        &self,
        name: &str,
        displayed: &'a [Laid<T>],
        hidden: &tags::Hidden,
        now: f64,
    ) -> PerspectiveMarks<'a, T> {
        let scenes_in_play = !hidden.is_empty() || self.active_scene().is_some();
        let mut faded = Vec::new();
        let mut badged = Vec::new();
        for element in displayed {
            match T::perspective_of(element, name) {
                Some(Some(perspective)) => {
                    if let Some(opacity) = self.opacity_of(element, hidden, now) {
                        badged.push((element, perspective, opacity));
                    }
                }
                Some(None) if !scenes_in_play => faded.push(element),
                _ => {}
            }
        }
        (faded, badged)
    }

    /// With a perspective chosen, fades each element that hasn't it, and badges each that has
    /// it with its value, or its name when it has none, as [`Editor::marks_of`] picks them, at
    /// `now`. Every fade is painted before any badge, so a badge reaching over a faded
    /// neighbour stays whole. A badge is in the accent colour, or in its perspective's own
    /// colour, with a dashed border when it says so: a badge without a colour then has the
    /// page's colours inside an accent border.
    #[allow(clippy::too_many_arguments)] // reason: the canvas's paint state, passed on as is
    pub(super) fn paint_perspective(
        &mut self,
        painter: &egui::Painter,
        xf: Transform,
        displayed: &[Laid<T>],
        hidden: &tags::Hidden,
        now: f64,
        ui: &Ui,
        dragging: bool,
        dark: bool,
    ) {
        let Some(name) = &self.perspective else {
            return;
        };
        let name = name.clone();
        let (faded, badged) = self.marks_of(&name, displayed, hidden, now);
        let paper = ui.visuals().extreme_bg_color;
        let any_faded = !faded.is_empty();
        for element in faded {
            let drawn = xf.rect(T::drawn_rect(&self.eng, element)).expand(2.0);
            // What's drawn over it, such as the components an application holds, fades or
            // not on its own, as its perspective says, so the fade leaves it out.
            let index = displayed
                .iter()
                .position(|e| e.id() == element.id())
                .unwrap_or(displayed.len());
            let above: Vec<egui::Rect> = displayed[index + 1..]
                .iter()
                .map(|e| xf.rect(T::drawn_rect(&self.eng, e)))
                .filter(|r| r.intersects(drawn))
                .collect();
            let color = paper.gamma_multiply(0.7);
            if above.is_empty() {
                painter.rect_filled(drawn, 4, color);
            } else {
                let mut mesh = egui::Mesh::default();
                for cell in uncovered(drawn, &above) {
                    mesh.add_colored_rect(cell, color);
                }
                painter.add(egui::Shape::mesh(mesh));
            }
        }
        // Only elements fade, as in the prototype: the arrows are drawn again over the fades,
        // so none is dimmed where it crosses a faded element, or its label cut at its edge.
        if any_faded {
            let arrows = self.arrows_alone(displayed, dragging);
            let hide = self.inline_hidden();
            paint_scene_hiding(painter, &arrows, xf, &mut self.cache, 1.0, dark, &hide);
        }
        let colors = palette(ui);
        // In the arrows' text's font and size, scaled with the zoom as it is.
        let font_size = xf.len(hiero_core::look::ARROW_LABEL_SIZE);
        if font_size < 1.0 {
            return;
        }
        let border_width = xf.len(BADGE_BORDER);
        for (element, perspective, opacity) in badged {
            let (fill, border, text) = match perspective.color {
                Some(color) => {
                    let (fill, border) = color.colors();
                    (
                        crate::widgets::shown_color(ui, fill),
                        Some(crate::widgets::shown_color(ui, border)),
                        crate::widgets::shown_color(ui, BADGE_TEXT),
                    )
                }
                // Neutral, as the canvas's text and paper are, not the app's accent.
                None if perspective.dashed => (paper, Some(colors.text), colors.text),
                None => (colors.text, None, paper),
            };
            // The badge is on its own box's top-right corner, not above what stands on it.
            let Some(at) = self.badge_rect(element) else {
                continue;
            };
            let badge = xf.rect(at);
            let galley = painter.layout_no_wrap(
                hiero_core::perspectives::badge_text(&perspective).to_owned(),
                crate::fonts::font_id(font_size, hiero_core::text::Weight::Bold),
                text.gamma_multiply(opacity),
            );
            let radius = badge.height() / 2.0;
            painter.rect_filled(badge, radius, fill.gamma_multiply(opacity));
            if let Some(border) = border {
                let stroke = egui::Stroke::new(border_width, border.gamma_multiply(opacity));
                let edge = badge.shrink(border_width / 2.0);
                if perspective.dashed {
                    let dash = border_width * 2.5;
                    painter.extend(egui::Shape::dashed_line(
                        &pill(edge),
                        stroke,
                        dash,
                        dash * 0.6,
                    ));
                } else {
                    painter.rect_stroke(
                        edge,
                        edge.height() / 2.0,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                }
            }
            let at = badge.center() - galley.size() / 2.0;
            painter.galley(at, galley, text.gamma_multiply(opacity));
        }
    }
}
