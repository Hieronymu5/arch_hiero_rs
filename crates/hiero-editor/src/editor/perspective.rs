//! Perspectives: choosing one, badging the elements that have it, and fading those without it.

use std::collections::BTreeSet;

use egui::Pos2;
use hiero_core::engine::Conn;
use hiero_core::model::ConnectionId;
use hiero_core::perspectives::Perspective;

use super::{
    DiagramView, Editor, ElementId, Laid, Rect, Scene, Transform, Ui, paint_scene_hiding, palette,
    tags,
};

/// How much of what's outside the perspective shown is faded away.
const FADE: f32 = 0.7;

/// The text on a perspective's badge of its own colour, as on the diagrams' coloured shapes.
const BADGE_TEXT: &str = "#1b1f24";

/// How thick a perspective badge's border is, in canvas pixels.
const BADGE_BORDER: f64 = 2.0;

/// A perspective badge's padding either side of its text, in canvas pixels, its border
/// included.
fn badge_padding() -> f64 {
    hiero_core::look::ARROW_LABEL_SIZE * 0.5 + BADGE_BORDER
}

/// How tall a perspective badge is, in canvas pixels: a line of bold text at the arrows' text
/// size, with its padding and border above and below.
pub(super) fn badge_height() -> f64 {
    let size = hiero_core::look::ARROW_LABEL_SIZE;
    let metrics = hiero_core::text::font_metrics();
    let weight = hiero_core::text::Weight::Bold;
    (metrics.ascent(weight) - metrics.descent(weight)) * size + 2.0 * (size * 0.125 + BADGE_BORDER)
}

/// The outline of a pill filling `rect`, its ends half circles, as points round it, closed.
fn pill(rect: egui::Rect) -> Vec<Pos2> {
    let r = rect.height() / 2.0;
    let steps = 12;
    let mut points = Vec::with_capacity(2 * steps + 3);
    for (center, from) in [
        (
            egui::pos2(rect.right() - r, rect.center().y),
            -std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.center().y),
            std::f32::consts::FRAC_PI_2,
        ),
    ] {
        for i in 0..=steps {
            #[expect(clippy::cast_precision_loss, reason = "a few steps")]
            let angle = from + std::f32::consts::PI * i as f32 / steps as f32;
            points.push(center + r * egui::vec2(angle.cos(), angle.sin()));
        }
    }
    points.push(points[0]);
    points
}

/// The parts of `outer` that none of `holes` covers, as rectangles that meet without
/// overlapping, so filling them all with one see-through colour shows no seams: `outer` cut
/// by every edge of the holes into cells, each kept unless a hole covers it, and the cells
/// left in a row joined.
pub(super) fn uncovered(outer: egui::Rect, holes: &[egui::Rect]) -> Vec<egui::Rect> {
    let cuts = |lo: f32, hi: f32, edges: &mut dyn Iterator<Item = f32>| {
        let mut at: Vec<f32> = std::iter::once(lo)
            .chain(edges.filter(|v| *v > lo && *v < hi))
            .chain(std::iter::once(hi))
            .collect();
        at.sort_by(f32::total_cmp);
        at.dedup();
        at
    };
    let xs = cuts(
        outer.min.x,
        outer.max.x,
        &mut holes.iter().flat_map(|h| [h.min.x, h.max.x]),
    );
    let ys = cuts(
        outer.min.y,
        outer.max.y,
        &mut holes.iter().flat_map(|h| [h.min.y, h.max.y]),
    );
    let mut cells = Vec::new();
    for row in ys.windows(2) {
        let mut run: Option<(f32, f32)> = None;
        for column in xs.windows(2) {
            let middle = Pos2::new(
                f32::midpoint(column[0], column[1]),
                f32::midpoint(row[0], row[1]),
            );
            if holes.iter().any(|h| h.contains(middle)) {
                if let Some((from, to)) = run.take() {
                    cells.push(egui::Rect::from_x_y_ranges(from..=to, row[0]..=row[1]));
                }
            } else {
                run = Some(run.map_or((column[0], column[1]), |(from, _)| (from, column[1])));
            }
        }
        if let Some((from, to)) = run {
            cells.push(egui::Rect::from_x_y_ranges(from..=to, row[0]..=row[1]));
        }
    }
    cells
}

/// With a perspective shown, the elements faded for not having it, and those badged, each with
/// its perspective and how opaque its badge is.
type PerspectiveMarks<'a, T> = (Vec<&'a Laid<T>>, Vec<(&'a Laid<T>, Perspective, f32)>);

/// The ids of the arrows faded with the elements they join.
pub(super) type FadedArrows = BTreeSet<ConnectionId>;

/// How the arrows are drawn while a perspective fades some elements.
#[derive(Clone)]
pub(super) struct ArrowScenes {
    /// The whole diagram but the faded arrows, drawn first, under the elements' fades.
    pub(super) without_faded: Scene,
    /// The other arrows alone, drawn again over the fades.
    full: Scene,
    /// The faded arrows alone.
    faint: Scene,
}

impl<T: DiagramView> Editor<T> {
    /// The perspective shown, if any.
    pub fn perspective(&self) -> Option<&str> {
        self.perspective.as_deref()
    }

    /// With a perspective shown that fades some elements, how the arrows are drawn at `now`:
    /// faint to or from a faded element, and in full otherwise. Made again only when the content
    /// or what's faded changes, or while dragging.
    pub(super) fn perspective_arrows(
        &mut self,
        displayed: &[Laid<T>],
        hidden: &tags::Hidden,
        now: f64,
        dragging: bool,
    ) -> Option<ArrowScenes> {
        let name = self.perspective.as_deref()?;
        let (elements, _) = self.marks_of(name, displayed, hidden, now);
        if elements.is_empty() {
            return None;
        }
        let faded = self.arrows_of(&elements);
        let changes = self.eng.changes();
        if !dragging
            && let Some((c, f, scenes)) = &self.arrows_cache
            && *c == changes
            && *f == faded
        {
            return Some(scenes.clone());
        }
        let slide = self.slide();
        let drawing = |draw: &dyn Fn(&Conn<T>) -> bool| {
            T::scene(
                &self.eng.only(|_| true, true).drawing_arrows(draw),
                displayed,
                slide,
            )
        };
        let no_arrows = drawing(&|_| false);
        let without_faded = drawing(&|c| !faded.contains(&c.id));
        let scenes = ArrowScenes {
            full: without_faded.without(&no_arrows),
            faint: drawing(&|c| faded.contains(&c.id)).without(&no_arrows),
            without_faded,
        };
        if !dragging {
            self.arrows_cache = Some((changes, faded, scenes.clone()));
        }
        Some(scenes)
    }

    /// The arrows to or from any of `elements`.
    fn arrows_of(&self, elements: &[&Laid<T>]) -> FadedArrows {
        let ids: BTreeSet<&ElementId> = elements.iter().map(|e| e.id()).collect();
        self.eng
            .connections()
            .iter()
            .filter(|c| ids.contains(&c.source_id) || ids.contains(&c.target_id))
            .map(|c| c.id.clone())
            .collect()
    }

    /// With a perspective shown, the arrows faded at `now`, as an element at either end is.
    pub fn perspective_faded_arrows(&self, now: f64) -> FadedArrows {
        let Some(name) = &self.perspective else {
            return FadedArrows::new();
        };
        let displayed = self.displayed();
        let (faded, _) = self.marks_of(name, &displayed, &self.hidden_now(), now);
        self.arrows_of(&faded)
    }

    /// Where `element`'s badge is drawn for the perspective shown, in canvas pixels, if it has
    /// one: centred on its top-right corner, or for a type that tucks its badges, with only its
    /// rounded end past the right edge. It's as wide as its text in bold at the arrows' text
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
        let past = if T::TUCKS_BADGES { height } else { width } / 2.0;
        Some(Rect::new(
            corner.x + past - width,
            corner.y - height / 2.0,
            width,
            height,
        ))
    }

    /// With a perspective shown, the ids of the elements faded for not having it, and those
    /// badged, each with what its badge says and how opaque it's drawn now (see
    /// [`Editor::paint_badges`]).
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

    /// With a perspective chosen, fades each element that hasn't it, with its arrows, as
    /// [`Editor::marks_of`] picks them, at `now`. [`Editor::paint_badges`] badges the others.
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
        let (faded, _) = self.marks_of(&name, displayed, hidden, now);
        let paper = ui.visuals().extreme_bg_color;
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
            let color = paper.gamma_multiply(FADE);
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
        // An arrow fades whole, as an element at either end does. The others are drawn again
        // over the fades, so none is dimmed where it crosses a faded element, or its label cut
        // at its edge.
        if let Some(arrows) = self.perspective_arrows(displayed, hidden, now, dragging) {
            let hide = self.inline_hidden();
            for (scene, opacity) in [(&arrows.faint, 1.0 - FADE), (&arrows.full, 1.0)] {
                paint_scene_hiding(painter, scene, xf, &mut self.cache, opacity, dark, &hide);
            }
        }
    }

    /// With a perspective chosen, badges each element that has it with its value, or its name
    /// when it has none, as [`Editor::marks_of`] picks them, at `now`. Painted after every fade,
    /// so a badge reaching over a faded neighbour stays whole, and after the outlines of what's
    /// selected, focused, or pointed at, so none runs through it. A badge is in the page's text
    /// colour, or in its perspective's own colour, with a dashed border when it says so.
    pub(super) fn paint_badges(
        &self,
        painter: &egui::Painter,
        xf: Transform,
        displayed: &[Laid<T>],
        hidden: &tags::Hidden,
        now: f64,
        ui: &Ui,
    ) {
        let Some(name) = &self.perspective else {
            return;
        };
        let (_, badged) = self.marks_of(name, displayed, hidden, now);
        let paper = ui.visuals().extreme_bg_color;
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
            // The badge is at its own box's top-right corner, not above what stands on it.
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
