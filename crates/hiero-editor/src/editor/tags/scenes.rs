//! Scene playback, transitions, and navigation for Editor.

use super::{
    APPEAR_SECONDS, BLANK_SECONDS, BTreeMap, BTreeSet, CAMERA_PAUSE_SECONDS, CAMERA_SECONDS,
    Camera, Changes, Conn, ConnectionId, DiagramView, Editor, ElementId, Frame, Hidden,
    LEAVE_SECONDS, Laid, Picture, Rect, SCENE_SECONDS, SWEEP, Scene, ShownElement, Step, Sweep,
    View, arrow_span, between, bounds_of, ease_in_out, hidden_in_scene, leftmost_active_section,
    scene_frame,
};

impl<T: DiagramView> Editor<T> {
    /// What a step from a scene hiding `before` to one hiding `hidden` changes, from what each
    /// end draws (`then` and `now`), what both show (`both`), and what's hidden throughout
    /// (`always`): what it takes away, which is what the one before drew that both don't; the
    /// elements it brings in, each on its own; the arrows it brings in, which are what's left
    /// of the scene coming in without what both draw and those elements; and the arrows faint
    /// at either end, but not throughout.
    #[expect(clippy::too_many_arguments, reason = "the pictures of a step")]
    pub(super) fn changes(
        &self,
        before: &Hidden,
        hidden: &Hidden,
        displayed: &[Laid<T>],
        then: &Picture,
        now: &Picture,
        both: &Picture,
        always: &Picture,
    ) -> Changes {
        let entering: Vec<(f64, Scene)> = displayed
            .iter()
            .filter(|e| before.elements.contains(e.id()) && !hidden.elements.contains(e.id()))
            .map(|e| {
                let alone = self.eng.only(|id| id == e.id(), false);
                (
                    T::drawn_rect(&self.eng, e).y,
                    T::scene(&alone, std::slice::from_ref(e), None),
                )
            })
            .collect();
        let arrows = entering
            .iter()
            .fold(now.shown.without(&both.shown), |arrows, (_, element)| {
                arrows.without(element)
            });
        // Each arrow it brings in on its own, routed with all the others, as it's drawn faint.
        let all = |draw: &dyn Fn(&Conn<T>) -> bool| {
            T::scene(
                &self.eng.only(|_| true, true).drawing_arrows(draw),
                displayed,
                None,
            )
        };
        let no_arrows = all(&|_| false);
        let spans = self.arrow_spans(displayed);
        let faint_entering: Vec<(f64, Scene)> = self
            .eng
            .connections()
            .iter()
            .filter(|c| before.hides_arrow(c) && !hidden.hides_arrow(c))
            .filter_map(|c| {
                let (top, _) = spans.get(&c.id)?;
                Some((*top, all(&|d| d.id == c.id).without(&no_arrows)))
            })
            .collect();
        let faint_arrows = faint_entering.iter().fold(
            both.faint_arrows.without(&always.faint_arrows),
            |faint, (_, arrow)| faint.without(arrow),
        );
        Changes {
            leaving: then.shown.without(&both.shown),
            faint_arrows,
            faint_entering,
            entering,
            arrows,
        }
    }

    /// Shows the scene at `index`. Stepping from another, the camera frames what it adds, and
    /// what it brings in is built from the top down.
    pub(super) fn show_scene(&mut self, index: usize, now: f64) {
        let Some(scene) = self.tag.scenes.get(index) else {
            return;
        };
        let stepped = self.tag.blank || self.active_scene().is_some_and(|(at, _)| at != index);
        let before = self.hidden_now();
        self.eng.announcement = format!(
            "Scene {} of {}: {}.",
            index + 1,
            self.tag.scenes.len(),
            scene.name
        );
        self.tag.scene = Some(index);
        self.tag.blank = false;
        self.tag.zoom_back = false;
        self.tag.stepped |= stepped;
        self.tag.reveal_section = !self.tag.stepped;
        if stepped {
            let sweep = self.sweep_from(&before);
            self.tag.frame = self.scene_frame(&before);
            self.tag.step = Some(Step {
                before,
                start: now,
                sweep,
                changes: None,
            });
        }
    }

    /// Each arrow's top and bottom on the canvas: where tags hold arrows, as a sequence
    /// diagram's messages, which run far from their ends' boxes, where it's drawn, with its text
    /// over it; otherwise between its ends.
    pub(super) fn arrow_spans(&self, displayed: &[Laid<T>]) -> BTreeMap<ConnectionId, (f64, f64)> {
        if T::ID.tags_hold_arrows() {
            return T::arrow_lines(&self.eng, displayed, None)
                .into_iter()
                .map(|line| {
                    let r = Self::message_area(&line);
                    (line.id, (r.y, r.bottom()))
                })
                .collect();
        }
        let rect_of = |id: &ElementId| {
            displayed
                .iter()
                .find(|e| e.id() == id)
                .map(|e| T::drawn_rect(&self.eng, e))
        };
        self.eng
            .connections()
            .iter()
            .filter_map(|c| {
                let span = arrow_span(rect_of(&c.source_id)?, rect_of(&c.target_id)?);
                Some((c.id.clone(), span))
            })
            .collect()
    }

    /// The area a message is drawn in, with its text above the line.
    pub(super) fn message_area(line: &super::super::ArrowLine) -> Rect {
        let ends = [
            Rect::new(line.from.x, line.from.y, 0.0, 0.0),
            Rect::new(line.to.x, line.to.y, 0.0, 0.0),
        ];
        let r = bounds_of(ends.into_iter().chain(line.boxes.iter().copied())).unwrap_or_default();
        Rect::new(r.x, r.y - 40.0, r.width, r.height + 60.0)
    }

    /// What the camera frames for the scene showing, coming from one that hid `before`: all
    /// that's drawn when it hides nothing, else what it shows that another scene hides, or all
    /// it shows when that's nothing. Where tags hold arrows, whose ends every scene shows, the
    /// arrows it brings in, or all it shows when it brings none.
    pub(super) fn scene_frame(&self, before: &Hidden) -> Option<Frame> {
        if T::ID.tags_hold_arrows() {
            return self.messages_frame(before);
        }
        let hidden = self.tag_hidden();
        if hidden.is_empty() {
            return Some(Frame::All);
        }
        let somewhere_hidden: BTreeSet<ElementId> = self
            .tag
            .scenes
            .iter()
            .flat_map(|scene| {
                self.hidden_by(&hidden_in_scene(&self.tag.tags, scene))
                    .elements
            })
            .collect();
        let shown: Vec<(Rect, bool)> = self
            .eng
            .layout()
            .iter()
            .filter(|e| !hidden.contains(e.id()))
            .flat_map(|e| {
                // With the badge of the perspective shown, so it isn't cut off at the edge.
                let somewhere = somewhere_hidden.contains(e.id());
                std::iter::once(T::drawn_rect(&self.eng, e))
                    .chain(self.badge_rect(e))
                    .map(move |r| (r, somewhere))
            })
            .collect();
        scene_frame(&shown).map(Frame::Area)
    }

    /// What the camera frames for a scene of a diagram whose tags hold its arrows: the arrows
    /// it brings in, coming from one that hid `before`, or all it shows when it brings none,
    /// rather than the whole diagram, whose participants every scene shows. Nothing when it
    /// shows none, so the camera stays where it is.
    pub(super) fn messages_frame(&self, before: &Hidden) -> Option<Frame> {
        let hidden = self.hidden_now();
        let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
        let area = |pick: &dyn Fn(&ConnectionId) -> bool| {
            bounds_of(lines.iter().filter(|l| pick(&l.id)).map(Self::message_area))
        };
        let shown = |id: &ConnectionId| !hidden.arrows.contains(id);
        area(&|id| before.arrows.contains(id) && shown(id))
            .or_else(|| area(&shown))
            .map(Frame::Area)
    }

    /// The line that builds what the scene showing brings in, coming from one that hid
    /// `before`: the elements it shows that were hidden, and the arrows it draws that weren't.
    pub(super) fn sweep_from(&self, before: &Hidden) -> Option<Sweep> {
        let hidden = self.hidden_now();
        let layout = self.eng.layout();
        let arrow_spans = self.arrow_spans(layout);
        let mut spans: Vec<(f64, f64)> = layout
            .iter()
            .filter(|e| before.elements.contains(e.id()) && !hidden.elements.contains(e.id()))
            .map(|e| {
                let r = T::drawn_rect(&self.eng, e);
                (r.y, r.bottom())
            })
            .collect();
        for c in self.eng.connections() {
            if !hidden.hides_arrow(c)
                && before.hides_arrow(c)
                && let Some(span) = arrow_spans.get(&c.id)
            {
                spans.push(*span);
            }
        }
        Sweep::over(&spans, SWEEP)
    }

    /// Moves the camera, called each frame once the canvas's `area` (all that's drawn) and
    /// `viewport` are known: starts framing what a scene asked for, eases on, and stops when
    /// the user has scrolled or zoomed since. Returns whether it's framing, so the section
    /// needn't be scrolled into view.
    pub(in crate::editor) fn move_camera(
        &mut self,
        ctx: &egui::Context,
        area: Rect,
        viewport: egui::Rect,
        now: f64,
    ) -> bool {
        if self.tag.camera_view.is_some_and(|v| v != self.view) {
            self.tag.camera = None;
            self.tag.camera_view = None;
        }
        if let Some(frame) = self.tag.frame.take() {
            let from = self.view.shown(viewport);
            // The view the camera first moves is the user's own, to go back to after.
            if self.tag.camera_view != Some(self.view) {
                self.tag.own_zoom = Some(self.view.zoom);
            }
            if !matches!(frame, Frame::Back { .. }) {
                self.tag.view_before.get_or_insert((from.x, from.y));
            }
            let target = match frame {
                Frame::Area(r) => View::framing(r, viewport),
                Frame::All => View::framing(area, viewport),
                // Where it was, at that zoom, as far as the view can go.
                Frame::Back { zoom, corner } => {
                    let (x, y) = corner.unwrap_or((area.x, area.y));
                    let (w, h) = (
                        f64::from(viewport.width() / zoom),
                        f64::from(viewport.height() / zoom),
                    );
                    Some(Rect::new(x, y, w, h))
                }
            };
            self.tag.camera = target.and_then(|to| {
                // No further than the view can go, so it moves straight there rather than
                // stopping short at the edge of the drawing.
                let mut there = self.view;
                there.show(to, viewport);
                let to = there.shown(viewport);
                // Already there, to within a pixel on the screen: nothing to move.
                let zoom = f64::from(viewport.width()) / to.width;
                let near = |a: f64, b: f64| ((a - b) * zoom).abs() < 1.0;
                let moves =
                    !(near(from.x, to.x) && near(from.y, to.y) && near(from.width, to.width));
                moves.then_some(Camera {
                    from,
                    to,
                    start: now,
                })
            });
            // The scene builds once the camera is there.
            if self.tag.camera.is_some()
                && let Some(step) = &mut self.tag.step
            {
                step.start = now + CAMERA_SECONDS + CAMERA_PAUSE_SECONDS;
            }
        }
        let Some(camera) = self.tag.camera else {
            return false;
        };
        let t = ((now - camera.start) / CAMERA_SECONDS).clamp(0.0, 1.0);
        self.view
            .show(between(camera.from, camera.to, ease_in_out(t)), viewport);
        self.tag.camera_view = Some(self.view);
        if t < 1.0 {
            ctx.request_repaint();
        } else {
            self.tag.camera = None;
        }
        true
    }

    /// Scrolls the leftmost section the scene showing is active in into view, if it isn't
    /// already, so the stage of the diagram it's about can be seen: its left end, if it's too
    /// wide to fit.
    pub(in crate::editor) fn reveal_scene_section(&mut self, viewport: egui::Rect) {
        if self.active_scene().is_none() {
            return;
        }
        let hidden = self.tag_hidden();
        let shown: Vec<(Rect, ShownElement)> = self
            .eng
            .layout()
            .iter()
            .filter(|e| !hidden.contains(e.id()))
            .map(|e| {
                let rect = T::drawn_rect(&self.eng, e);
                let element = ShownElement {
                    rect,
                    section: T::is_section(e),
                    tagged: !e.el.tags.is_empty(),
                };
                (rect, element)
            })
            .collect();
        let elements: Vec<ShownElement> = shown.iter().map(|(_, e)| *e).collect();
        let Some(index) = leftmost_active_section(&elements) else {
            return;
        };
        let r = shown[index].0;
        #[expect(clippy::cast_possible_truncation, reason = "canvas pixels")]
        let (left, right, top, bottom) =
            (r.x as f32, r.right() as f32, r.y as f32, r.bottom() as f32);
        self.view.reveal_x(left, right, viewport, 20.0);
        self.view.reveal_y(top, bottom, viewport, 20.0);
    }

    /// Shows the scene at `index`, stopping play.
    pub fn go_to_scene(&mut self, index: usize, now: f64) {
        self.tag.playing = None;
        self.tag.zoom_back = false;
        self.show_scene(index, now);
    }

    /// Plays the scenes on from the one showing, or pauses. From the last, they play from the
    /// start: everything fades, then the first scene comes in, and the others after it.
    pub fn toggle_play(&mut self, now: f64) {
        if self.tag.playing.take().is_some() {
            self.eng.announcement = "Paused.".into();
            return;
        }
        if self
            .scene_index()
            .is_some_and(|i| i + 1 >= self.tag.scenes.len())
        {
            self.clear_scenes(now);
        }
        self.tag.playing = Some(now);
    }

    /// Fades everything, as in no scene, to play the scenes from the start.
    pub(super) fn clear_scenes(&mut self, now: f64) {
        let before = self.hidden_now();
        self.tag.blank = true;
        self.tag.zoom_back = false;
        self.tag.stepped = true;
        self.tag.reveal_section = false;
        self.tag.step = Some(Step {
            before,
            start: now,
            sweep: None,
            changes: None,
        });
        self.eng.announcement = "Playing the scenes from the start.".into();
    }

    /// Steps to the next scene while they play, stopping at the last; ends a step that's
    /// over; once the last scene played is in, eases back to the user's own zoom; and asks for
    /// the frames they need.
    pub(in crate::editor) fn tick_scenes(&mut self, ctx: &egui::Context, now: f64) {
        if let Some(since) = self.tag.playing {
            let wait = if self.tag.blank {
                BLANK_SECONDS
            } else {
                SCENE_SECONDS
            };
            if self.active_scene().is_none() {
                self.tag.playing = None;
            } else if now - since >= wait {
                let next = self.scene_index().map_or(0, |i| i + 1);
                let count = self.tag.scenes.len();
                if next < count {
                    self.show_scene(next, now);
                }
                self.tag.playing = (next + 1 < count).then_some(now);
                self.tag.zoom_back = next + 1 >= count;
            } else {
                #[expect(clippy::cast_possible_truncation, reason = "seconds")]
                ctx.request_repaint_after(std::time::Duration::from_secs_f32(
                    (wait - (now - since)) as f32,
                ));
            }
        }
        if let Some(step) = &self.tag.step {
            let end = step
                .sweep
                .map_or(0.0, |s| s.end(APPEAR_SECONDS))
                .max(LEAVE_SECONDS);
            if now - step.start >= end {
                self.tag.step = None;
            } else {
                ctx.request_repaint();
            }
        }
        // Once the camera has stopped and the last scene is in.
        let settled = self.tag.step.is_none() && self.tag.camera.is_none();
        if self.tag.zoom_back && settled && self.tag.frame.is_none() && self.tag.playing.is_none() {
            self.tag.zoom_back = false;
            // The camera doesn't move when the view is there already.
            self.tag.frame = Some(Frame::Back {
                zoom: self.tag.own_zoom.unwrap_or(self.view.zoom),
                corner: self.tag.view_before.take(),
            });
            ctx.request_repaint();
        }
    }
}
