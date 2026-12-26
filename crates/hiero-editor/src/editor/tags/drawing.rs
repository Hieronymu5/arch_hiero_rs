//! Drawing scenes and faded elements on the canvas.

use super::{
    APPEAR_SECONDS, Conn, DiagramView, EDIT_FAINT, Editor, Hidden, LEAVE_SECONDS, Laid, Picture,
    SCENE_FAINT, Scene, Stamp, Transform, ease, paint_scene_hiding,
};

impl<T: DiagramView> Editor<T> {
    /// What's drawn while the elements `hidden` are hidden: the elements shown, with the arrows
    /// between them and, while viewing, the legend; and those hidden, with no arrows. While a
    /// scene shows, every arrow stays, routed with all the others, so none moves as the scenes
    /// step on: in full between two elements shown, and faint to or from one hidden.
    pub(super) fn picture(
        &mut self,
        hidden: &Hidden,
        displayed: &[Laid<T>],
        dragging: bool,
    ) -> Picture {
        let changes = self.eng.changes();
        let every_arrow = self.viewing && self.active_scene().is_some();
        if !dragging
            && let Some((_, _, _, picture)) = self
                .tag
                .cache
                .iter()
                .find(|(c, h, e, _)| *c == changes && h == hidden && *e == every_arrow)
        {
            return picture.clone();
        }
        let is_hidden = |e: &Laid<T>| hidden.elements.contains(&e.el.id);
        let shown_layout: Vec<Laid<T>> = displayed
            .iter()
            .filter(|e| !is_hidden(e))
            .cloned()
            .collect();
        let hidden_layout: Vec<Laid<T>> =
            displayed.iter().filter(|e| is_hidden(e)).cloned().collect();
        let all = |draw: &dyn Fn(&Conn<T>) -> bool| {
            T::scene(
                &self.eng.only(|_| true, true).drawing_arrows(draw),
                displayed,
                None,
            )
        };
        let shown_only = self.eng.only(|id| !hidden.elements.contains(id), true);
        let (mut shown, faint_arrows) = if every_arrow {
            let is_faint = |c: &Conn<T>| hidden.hides_arrow(c);
            let no_arrows = all(&|_| false);
            let mut shown = T::scene(&shown_only.drawing_arrows(|_| false), &shown_layout, None);
            let full = all(&|c| !is_faint(c)).without(&no_arrows);
            shown.nodes.extend(full.nodes);
            (shown, all(&is_faint).without(&no_arrows))
        } else if hidden.arrows.is_empty() {
            let shown = T::scene(&shown_only, &shown_layout, self.slide());
            let none = shown.clone_empty();
            (shown, none)
        } else {
            // The arrows their own tags hide, faint, so they can still be picked while editing.
            let no_arrows = all(&|_| false);
            let shown = T::scene(
                &shown_only.drawing_arrows(|c| !hidden.arrows.contains(&c.id)),
                &shown_layout,
                self.slide(),
            );
            (
                shown,
                all(&|c| hidden.arrows.contains(&c.id)).without(&no_arrows),
            )
        };
        let faint = T::scene(
            &self.eng.only(|id| hidden.elements.contains(id), false),
            &hidden_layout,
            None,
        );
        // While viewing, the legend sits beside the whole drawing, where it would without tags.
        if self.viewing
            && let Some(legend) = T::legend(&self.eng, Stamp::today(self.legend_version.clone()))
        {
            shown.bounds = T::scene(&self.eng, displayed, None).bounds;
            legend.add_to_canvas(&mut shown);
        }
        let picture = Picture {
            shown,
            faint,
            faint_arrows,
        };
        if !dragging {
            if self.tag.cache.len() >= 5 {
                self.tag.cache.remove(0);
            }
            self.tag
                .cache
                .push((changes, hidden.clone(), every_arrow, picture.clone()));
        }
        picture
    }

    /// Paints the diagram as its tags and scenes show it, and returns the scene of what's
    /// shown; or paints nothing and returns `None` when they hide nothing.
    #[expect(clippy::too_many_arguments, reason = "what the canvas is painting")]
    pub(in crate::editor) fn paint_tagged(
        &mut self,
        painter: &egui::Painter,
        xf: Transform,
        displayed: &[Laid<T>],
        dragging: bool,
        dark: bool,
        hidden: &Hidden,
        now: f64,
    ) -> Option<Scene> {
        let step = self
            .tag
            .step
            .take()
            .filter(|_| self.active_scene().is_some());
        if hidden.is_empty() && step.is_none() {
            return None;
        }
        // Gone while viewing without scenes, and faint otherwise.
        let faint = if !self.viewing {
            Some(EDIT_FAINT)
        } else if self.active_scene().is_some() {
            Some(SCENE_FAINT)
        } else {
            None
        };
        let now_picture = self.picture(hidden, displayed, dragging);
        // Each picture's elements shown, at `opacity`, and with `faint`, those it hides. A step
        // draws faint only what's hidden at either end, once, so it stays as faint as ever.
        // Leaving out the text typed over in place.
        let hide = self.inline_hidden();
        let paint_faint = |editor: &mut Self, scenes: &[&Scene]| {
            if let Some(faint) = faint {
                for scene in scenes {
                    paint_scene_hiding(painter, scene, xf, &mut editor.cache, faint, dark, &hide);
                }
            }
        };
        match step {
            Some(mut step) => {
                let elapsed = now - step.start;
                let before = step.before.clone();
                // What both show.
                let either = before.union(hidden);
                let always = before.intersection(hidden);
                let changing = either.difference(&always);
                let both = self.picture(&either, displayed, dragging);
                let always_picture = self.picture(&always, displayed, dragging);
                paint_scene_hiding(painter, &both.shown, xf, &mut self.cache, 1.0, dark, &hide);
                let changes = match step.changes.take() {
                    Some(changes) if !dragging => changes,
                    _ => {
                        let then = self.picture(&before, displayed, dragging);
                        self.changes(
                            &before,
                            hidden,
                            displayed,
                            &then,
                            &now_picture,
                            &both,
                            &always_picture,
                        )
                    }
                };
                // Faint, what this step takes away or brings in, under it, so it fades to its
                // faint self or comes up from it. What both hide is drawn faint last, over all
                // that's drawn again, such as a container both show, so it never goes.
                let changing_picture = self.picture(&changing, displayed, dragging);
                paint_faint(self, &[&changing_picture.faint, &changes.faint_arrows]);
                // An arrow it brings in stays faint until the line reaches its top.
                let line_at = step.sweep.map(|sweep| sweep.line_at(elapsed));
                let waiting: Vec<&Scene> = changes
                    .faint_entering
                    .iter()
                    .filter(|(top, _)| line_at.is_none_or(|line| line < *top))
                    .map(|(_, arrow)| arrow)
                    .collect();
                paint_faint(self, &waiting);
                let mut paint = |scene: &Scene, painter: &egui::Painter, opacity: f64| {
                    #[expect(clippy::cast_possible_truncation, reason = "a fraction")]
                    let opacity = opacity as f32;
                    if opacity > 0.0 {
                        paint_scene_hiding(
                            painter,
                            scene,
                            xf,
                            &mut self.cache,
                            opacity,
                            dark,
                            &hide,
                        );
                    }
                };
                // What the one before showed and this one doesn't fades to its faint self.
                paint(
                    &changes.leaving,
                    painter,
                    1.0 - ease(elapsed / LEAVE_SECONDS),
                );
                // What this one brings in: each element fades in whole as the line moving down
                // reaches its top, and the arrows are drawn down as it passes.
                if let Some(sweep) = step.sweep {
                    for (top, scene) in &changes.entering {
                        let delay = sweep.start + (top - sweep.top) / sweep.speed;
                        paint(scene, painter, ease((elapsed - delay) / APPEAR_SECONDS));
                    }
                    let clip = painter.clip_rect();
                    let line = xf
                        .pos(hiero_core::geometry::Point::new(
                            0.0,
                            sweep.line_at(elapsed),
                        ))
                        .y;
                    if line > clip.top() {
                        let above = egui::Rect::from_x_y_ranges(clip.x_range(), clip.top()..=line);
                        paint(&changes.arrows, &painter.with_clip_rect(above), 1.0);
                    }
                }
                paint_faint(self, &[&always_picture.faint, &always_picture.faint_arrows]);
                step.changes = Some(changes);
                self.tag.step = Some(step);
            }
            None => {
                paint_scene_hiding(
                    painter,
                    &now_picture.shown,
                    xf,
                    &mut self.cache,
                    1.0,
                    dark,
                    &hide,
                );
                paint_faint(self, &[&now_picture.faint, &now_picture.faint_arrows]);
            }
        }
        Some(now_picture.shown)
    }
}
