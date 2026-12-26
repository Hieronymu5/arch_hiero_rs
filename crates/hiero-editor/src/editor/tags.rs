//! A diagram's tags and scenes in the editor.
//!
//! The Tags panel, under the palette, shows or hides each tag's elements: faint while editing,
//! so they can still be picked, and gone while viewing. While editing, clicking a tag's name
//! applies it, so clicking elements puts them in it or takes them out, and the heading opens
//! Settings, where tags are added, renamed, and deleted. Which tags are hidden isn't saved:
//! each visit starts with all of them shown.
//!
//! A sequence diagram's tags hold its messages instead: its participants show throughout, and
//! a message its tags hide is faint while editing, and gone or faint while viewing, as an
//! element would be. Applying a tag, clicking a message puts it in or takes it out.
//!
//! While viewing a diagram with scenes, a Scenes panel takes the tags' place: Previous, Play or
//! Pause, and Next, then the scenes. Viewing opens on the last scene. What a scene doesn't show
//! stays very faint, and so does every arrow to or from it: all the arrows stay, routed
//! together, so none moves as the scenes step on. As they do, the camera first eases to frame
//! what the scene adds. Once it's there, what the scene takes away fades, arrows and all, and
//! what it brings in is built from the top down: each element fades in as a line moving down
//! the canvas reaches it, and each arrow, faint until then, is drawn down as the line passes.
//! Playing from the last scene starts again from the first: everything fades first, as in no
//! scene. Once the last scene played is in, the camera eases back to where the view was before
//! it first moved, at the user's own zoom.
//! Scrolling or zooming stops the camera.

use std::collections::BTreeSet;

use egui::{Color32, CursorIcon, Pos2, RichText, Sense, Stroke, Ui};
use std::collections::BTreeMap;

use hiero_core::engine::{Conn, Laid};
use hiero_core::geometry::Rect;
use hiero_core::legend::Stamp;
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::scene::Scene;
use hiero_core::tags::{
    DiagramScene, DiagramTag, ShownElement, Sweep, SweepPace, bounds_of, ease, ease_in_out,
    hidden_arrow_ids, hidden_element_ids, hidden_in_scene, leftmost_active_section, scene_frame,
};

use super::{DiagramRequest, DiagramView, Editor};
use crate::paint::{Transform, paint_scene_hiding};
use crate::theme::{choice_button, icon_button, palette};
use crate::view::View;

/// How faint an element its tags hide is drawn while editing, and while viewing a scene that
/// doesn't show it.
const EDIT_FAINT: f32 = 0.3;
const SCENE_FAINT: f32 = 0.08;
/// How long each scene shows while the scenes play, in seconds.
const SCENE_SECONDS: f64 = 3.0;
/// How long everything shows faint before the first scene comes in, when the scenes play from
/// the start, in seconds.
const BLANK_SECONDS: f64 = 1.2;
/// How long the camera takes to frame a scene, and how long after it's there the scene starts
/// to build, in seconds.
const CAMERA_SECONDS: f64 = 0.9;
const CAMERA_PAUSE_SECONDS: f64 = 0.1;
/// How a scene is built from the top down, once the camera is there: the line moves at 350
/// canvas pixels a second, or faster so it takes at most 1.4 seconds, so a step fits in the
/// `SCENE_SECONDS` the scenes play for.
const SWEEP: SweepPace = SweepPace {
    start: 0.0,
    speed: 350.0,
    longest: 1.4,
};
/// How long an element the line reaches takes to fade in, in seconds.
const APPEAR_SECONDS: f64 = 0.35;
/// How long what a scene takes away takes to fade, in seconds.
const LEAVE_SECONDS: f64 = 0.3;
/// The size of the panel's quiet icon buttons.
const ICON_BUTTON: f32 = 24.0;

/// The diagram's tags and scenes, and what's shown of them.
#[derive(Default)]
pub(super) struct TagState {
    pub tags: Vec<DiagramTag>,
    pub scenes: Vec<DiagramScene>,
    /// The ids of the tags hidden by hand.
    hidden: BTreeSet<String>,
    /// The tag being applied to elements by clicking them, while editing.
    pub applying: Option<String>,
    /// Where the scene showing is in the scenes, while viewing: unset for the last, which
    /// viewing opens on.
    scene: Option<usize>,
    /// Whether the scenes are about to play from the start: everything shows faint, as in no
    /// scene, until the first comes in.
    blank: bool,
    /// Whether to ease back to where the view was once the last scene played is in.
    zoom_back: bool,
    /// The zoom the view had before the camera first moved it, the user's own, to go back to.
    own_zoom: Option<f32>,
    /// Where the view's top left was, in canvas pixels, before the camera first moved it, to go
    /// back to once the scenes have played. Only the first move's is kept, so the camera's
    /// moves between scenes don't change it. Unset while the view is the user's own.
    view_before: Option<(f64, f64)>,
    /// While the scenes play: when the scene showing started showing, or everything faded, in
    /// egui's time.
    playing: Option<f64>,
    /// While the scenes step from one to another: what's shown changing.
    step: Option<Step>,
    /// What the camera is to frame, once the canvas is drawn.
    frame: Option<Frame>,
    /// The camera's move under way.
    camera: Option<Camera>,
    /// The view the camera last set, to tell when the user moves it, which stops the camera.
    pub(super) camera_view: Option<View>,
    /// Set when the first scene is shown, until the section it's about is scrolled into view.
    pub reveal_section: bool,
    /// Whether the scenes have stepped on since viewing started. From then on the camera
    /// frames each scene, so the section isn't scrolled into view for it.
    stepped: bool,
    /// What's drawn for the content, the elements hidden, and whether every arrow is kept. At
    /// most five, for a step's two ends, what both show, and what's faint throughout it and
    /// what isn't.
    pub cache: Vec<(u64, Hidden, bool, Picture)>,
}

/// What tags hide: elements, and where tags hold arrows, as a sequence diagram's messages,
/// arrows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Hidden {
    pub elements: BTreeSet<ElementId>,
    pub arrows: BTreeSet<ConnectionId>,
}

impl Hidden {
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.arrows.is_empty()
    }

    /// What either hides.
    fn union(&self, other: &Self) -> Self {
        Self {
            elements: self.elements.union(&other.elements).cloned().collect(),
            arrows: self.arrows.union(&other.arrows).cloned().collect(),
        }
    }

    /// What both hide.
    fn intersection(&self, other: &Self) -> Self {
        Self {
            elements: self
                .elements
                .intersection(&other.elements)
                .cloned()
                .collect(),
            arrows: self.arrows.intersection(&other.arrows).cloned().collect(),
        }
    }

    /// What this hides and `other` doesn't.
    fn difference(&self, other: &Self) -> Self {
        Self {
            elements: self.elements.difference(&other.elements).cloned().collect(),
            arrows: self.arrows.difference(&other.arrows).cloned().collect(),
        }
    }

    /// Whether the arrow `c` is hidden: by its own tags, or with an element at either end.
    fn hides_arrow<A>(&self, c: &hiero_core::model::Connection<A>) -> bool {
        self.arrows.contains(&c.id)
            || self.elements.contains(&c.source_id)
            || self.elements.contains(&c.target_id)
    }
}

/// What's drawn while some elements are hidden.
#[derive(Clone)]
pub(super) struct Picture {
    /// The elements shown, with the arrows drawn in full, and while viewing, the legend.
    shown: Scene,
    /// The elements hidden, with no arrows.
    faint: Scene,
    /// While a scene shows, the arrows to or from an element it hides, which stay, faint.
    faint_arrows: Scene,
}

/// The scenes stepping from one to another.
struct Step {
    /// What was hidden before.
    before: Hidden,
    /// When it started, in egui's time.
    start: f64,
    /// The line building what the scene adds, if it adds anything.
    sweep: Option<Sweep>,
    /// What changes, once worked out.
    changes: Option<Changes>,
}

/// What a step changes, each drawn on its own, so what both scenes draw, such as a container
/// both show, isn't drawn again over what's faint in it.
struct Changes {
    /// The elements the scene takes away, with their arrows, which fade together.
    leaving: Scene,
    /// The arrows faint at either end of the step, but not to or from what's hidden throughout
    /// it, which are drawn with that, nor those it brings in.
    faint_arrows: Scene,
    /// Each arrow the scene brings in, faint, with its top: it stays until the line reaches
    /// that, then goes, so below the line nothing of it shows until the line passes.
    faint_entering: Vec<(f64, Scene)>,
    /// Each element the scene brings in, with its top, which fades in whole as the line
    /// reaches it.
    entering: Vec<(f64, Scene)>,
    /// The arrows the scene brings in, with their connectors and text, drawn down as the line
    /// passes.
    arrows: Scene,
}

/// What the camera frames: an area of the canvas, all that's drawn, legend and all, or the
/// view at `zoom` with its top left at `corner`, or the drawing's top left without one.
#[derive(Debug, Clone, Copy)]
enum Frame {
    Area(Rect),
    All,
    Back {
        zoom: f32,
        corner: Option<(f64, f64)>,
    },
}

/// The camera easing the view from one part of the canvas to another.
#[derive(Debug, Clone, Copy)]
struct Camera {
    from: Rect,
    to: Rect,
    start: f64,
}

/// Between `a` and `b`, `k` of the way.
fn between(a: Rect, b: Rect, k: f64) -> Rect {
    let at = |x: f64, y: f64| x + (y - x) * k;
    Rect::new(
        at(a.x, b.x),
        at(a.y, b.y),
        at(a.width, b.width),
        at(a.height, b.height),
    )
}

/// An arrow's top and bottom between elements at `a` and `b`: between their facing sides when
/// one is above the other, else across where they overlap.
fn arrow_span(a: Rect, b: Rect) -> (f64, f64) {
    let (bottom, top) = (a.bottom().min(b.bottom()), a.y.max(b.y));
    (bottom.min(top), bottom.max(top))
}

impl TagState {
    /// Whether the diagram has tags or scenes, so the panel for them shows.
    pub fn has_any(&self) -> bool {
        !self.tags.is_empty() || !self.scenes.is_empty()
    }

    /// Viewing starts or stops: the scenes start again from the last, and applying stops.
    pub fn viewing_changed(&mut self) {
        self.scene = None;
        self.blank = false;
        self.zoom_back = false;
        self.view_before = None;
        self.playing = None;
        self.step = None;
        self.frame = None;
        self.camera = None;
        self.stepped = false;
        self.applying = None;
        self.cache.clear();
        // Viewing starts at the last scene, whose section is scrolled into view.
        self.reveal_section = !self.scenes.is_empty();
    }
}

/// The eye on a tag's row: open while the tag shows, struck through while it's hidden.
fn eye_icon(painter: &egui::Painter, center: Pos2, color: Color32, open: bool) {
    let scale = 16.0 / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let stroke = Stroke::new(1.7 * scale, color);
    // The lid: two curves from corner to corner, through (10, 4.5) and (10, 15.5).
    let lid = |sign: f32| {
        (0..=16).map(move |i| {
            #[expect(clippy::cast_precision_loss, reason = "a few points")]
            let t = i as f32 / 16.0;
            let x = 1.5 + 17.0 * t;
            let bulge = 1.0 - (2.0 * t - 1.0).powi(2);
            (x, 10.0 - sign * 5.5 * bulge.powf(0.75))
        })
    };
    let points: Vec<Pos2> = lid(1.0)
        .chain(lid(-1.0).collect::<Vec<_>>().into_iter().rev().skip(1))
        .map(|(x, y)| at(x, y))
        .collect();
    painter.add(egui::Shape::closed_line(points, stroke));
    if open {
        painter.circle_stroke(at(10.0, 10.0), 2.5 * scale, stroke);
    } else {
        painter.line_segment([at(3.0, 3.0), at(17.0, 17.0)], stroke);
    }
}

fn scale_at(center: Pos2) -> impl Fn(f32, f32) -> Pos2 {
    move |x, y| center + egui::vec2(x - 10.0, y - 10.0) * (16.0 / 20.0)
}

fn previous_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let at = scale_at(center);
    painter.rect_filled(
        egui::Rect::from_min_max(at(4.0, 4.0), at(6.0, 16.0)),
        0,
        color,
    );
    painter.add(egui::Shape::convex_polygon(
        vec![at(16.0, 4.0), at(16.0, 16.0), at(7.0, 10.0)],
        color,
        Stroke::NONE,
    ));
}

fn next_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let at = scale_at(center);
    painter.rect_filled(
        egui::Rect::from_min_max(at(14.0, 4.0), at(16.0, 16.0)),
        0,
        color,
    );
    painter.add(egui::Shape::convex_polygon(
        vec![at(4.0, 4.0), at(13.0, 10.0), at(4.0, 16.0)],
        color,
        Stroke::NONE,
    ));
}

fn play_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let at = scale_at(center);
    painter.add(egui::Shape::convex_polygon(
        vec![at(6.0, 4.0), at(16.0, 10.0), at(6.0, 16.0)],
        color,
        Stroke::NONE,
    ));
}

fn pause_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let at = scale_at(center);
    painter.rect_filled(
        egui::Rect::from_min_max(at(5.0, 4.0), at(8.5, 16.0)),
        0,
        color,
    );
    painter.rect_filled(
        egui::Rect::from_min_max(at(11.5, 4.0), at(15.0, 16.0)),
        0,
        color,
    );
}

/// A quiet icon button in the panel: no face, its icon muted, shaded in the accent while
/// hovered. Named `name` for screen readers, and toggled when `pressed` is given.
fn quiet_icon(
    ui: &mut Ui,
    name: &str,
    hint: &str,
    pressed: Option<bool>,
    icon: impl FnOnce(&egui::Painter, Pos2, Color32),
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ICON_BUTTON, ICON_BUTTON), Sense::click());
    let response = response
        .on_hover_text(hint)
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| match pressed {
        Some(on) => egui::WidgetInfo::selected(egui::Role::Button, true, on, name),
        None => egui::WidgetInfo::labeled(egui::Role::Button, true, name),
    });
    let colors = palette(ui);
    let color = if response.hovered() {
        ui.painter()
            .rect_filled(rect, 6, colors.accent.gamma_multiply(0.12));
        colors.accent
    } else {
        colors.text_muted
    };
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            6,
            Stroke::new(2.0, colors.accent),
            egui::StrokeKind::Inside,
        );
    }
    icon(ui.painter(), rect.center(), color);
    response
}

impl<T: DiagramView> Editor<T> {
    /// Sets the diagram's tags and scenes. Tags hidden or applied that it no longer has are
    /// forgotten.
    pub fn set_tags(&mut self, tags: &[DiagramTag], scenes: &[DiagramScene]) {
        let state = &mut self.tag;
        if state.tags == tags && state.scenes == scenes {
            return;
        }
        state.tags = tags.to_vec();
        state.scenes = scenes.to_vec();
        state.hidden.retain(|id| tags.iter().any(|t| t.id == *id));
        if state
            .applying
            .as_ref()
            .is_some_and(|id| !tags.iter().any(|t| t.id == *id))
        {
            state.applying = None;
        }
        state.scene = state.scene.map(|i| i.min(scenes.len().saturating_sub(1)));
        state.step = None;
        state.cache.clear();
    }

    /// The scene showing, and where it is in the scenes, while viewing a diagram with scenes.
    pub(super) fn active_scene(&self) -> Option<(usize, &DiagramScene)> {
        if !self.viewing || self.tag.scenes.is_empty() {
            return None;
        }
        let last = self.tag.scenes.len() - 1;
        let index = self.tag.scene.unwrap_or(last).min(last);
        Some((index, &self.tag.scenes[index]))
    }

    /// Where the scene showing is in the scenes, while viewing: none while the scenes are
    /// about to play from the start, with everything faint.
    fn scene_index(&self) -> Option<usize> {
        self.active_scene()
            .filter(|_| !self.tag.blank)
            .map(|(i, _)| i)
    }

    /// The tags hidden: while viewing a scene, those it doesn't show; otherwise those hidden by
    /// hand.
    fn hidden_tag_ids(&self) -> BTreeSet<String> {
        match self.active_scene() {
            Some((_, scene)) => hidden_in_scene(&self.tag.tags, scene),
            None => self.tag.hidden.clone(),
        }
    }

    /// What's hidden while the tags `hidden` are: elements, or where tags hold arrows, arrows.
    fn hidden_by(&self, hidden: &BTreeSet<String>) -> Hidden {
        if T::ID.tags_hold_arrows() {
            let arrows = hidden_arrow_ids(
                self.eng
                    .connections()
                    .iter()
                    .map(|c| (c.id.0.as_str(), c.tags.as_slice())),
                hidden,
            );
            return Hidden {
                elements: BTreeSet::new(),
                arrows: arrows.into_iter().map(ConnectionId).collect(),
            };
        }
        let elements = hidden_element_ids(
            self.eng.elements().iter().map(|e| {
                (
                    e.id.0.as_str(),
                    e.parent_id.as_ref().map(|p| p.0.as_str()),
                    e.tags.as_slice(),
                )
            }),
            hidden,
        );
        Hidden {
            elements: elements.into_iter().map(ElementId).collect(),
            arrows: BTreeSet::new(),
        }
    }

    /// How opaque `element` is drawn at `now`, as its tags and scenes show it: whole when
    /// shown, faint when tags hide it while editing or a scene hides it while viewing, and in
    /// between as a step brings it in or takes it away, in step with how it's painted; `None`
    /// when it isn't drawn at all, as when tags hide it while viewing without scenes. `hidden`
    /// is what they hide now.
    pub(super) fn opacity_of(&self, element: &Laid<T>, hidden: &Hidden, now: f64) -> Option<f32> {
        let faint = if self.viewing {
            self.active_scene().map(|_| SCENE_FAINT)
        } else {
            Some(EDIT_FAINT)
        };
        let id = element.id();
        let between = |shown: f64| {
            #[expect(clippy::cast_possible_truncation, reason = "a fraction")]
            let shown = shown.clamp(0.0, 1.0) as f32;
            faint.map(|faint| faint + (1.0 - faint) * shown)
        };
        if let Some(step) = self
            .tag
            .step
            .as_ref()
            .filter(|_| self.active_scene().is_some())
        {
            let elapsed = now - step.start;
            let was_hidden = step.before.elements.contains(id);
            match (was_hidden, hidden.elements.contains(id)) {
                (true, false) => {
                    let shown = step.sweep.map_or(1.0, |sweep| {
                        let top = T::drawn_rect(&self.eng, element).y;
                        let delay = sweep.start + (top - sweep.top) / sweep.speed;
                        ease((elapsed - delay) / APPEAR_SECONDS)
                    });
                    return between(shown);
                }
                (false, true) => return between(1.0 - ease(elapsed / LEAVE_SECONDS)),
                _ => {}
            }
        }
        if hidden.elements.contains(id) {
            faint
        } else {
            Some(1.0)
        }
    }

    /// What its tags hide now: while the scenes are about to play from the start, everything a
    /// scene could show, which is every element, or where tags hold arrows, every arrow.
    pub(super) fn hidden_now(&self) -> Hidden {
        if self.tag.blank && self.active_scene().is_some() {
            return if T::ID.tags_hold_arrows() {
                Hidden {
                    elements: BTreeSet::new(),
                    arrows: self
                        .eng
                        .connections()
                        .iter()
                        .map(|c| c.id.clone())
                        .collect(),
                }
            } else {
                Hidden {
                    elements: self.eng.elements().iter().map(|e| e.id.clone()).collect(),
                    arrows: BTreeSet::new(),
                }
            };
        }
        self.hidden_by(&self.hidden_tag_ids())
    }

    /// The elements their tags hide now.
    pub fn tag_hidden(&self) -> BTreeSet<ElementId> {
        self.hidden_now().elements
    }

    /// The arrows their own tags hide now, where tags hold arrows, as a sequence diagram's
    /// messages.
    pub fn arrows_tag_hidden(&self) -> BTreeSet<ConnectionId> {
        self.hidden_now().arrows
    }

    // Tags

    /// Shows a tag's elements, or hides them.
    pub fn toggle_tag(&mut self, id: &str) {
        let hidden = !self.tag.hidden.remove(id);
        if hidden {
            self.tag.hidden.insert(id.to_owned());
        }
        if let Some(tag) = self.tag.tags.iter().find(|t| t.id == id) {
            self.eng.announcement =
                format!("{} {}.", tag.name, if hidden { "hidden" } else { "shown" });
        }
    }

    /// Shows every tag, or hides every one.
    pub fn set_all_tags(&mut self, shown: bool) {
        self.tag.hidden = if shown {
            BTreeSet::new()
        } else {
            self.tag.tags.iter().map(|t| t.id.clone()).collect()
        };
        self.eng.announcement = if shown {
            "All tags shown.".into()
        } else {
            "All tags hidden.".into()
        };
    }

    /// The tag being applied, if any.
    pub fn applying_tag(&self) -> Option<&str> {
        self.tag.applying.as_deref()
    }

    /// Puts an element in the tag being applied, or takes it out when it's in it.
    pub(super) fn toggle_in_applying(&mut self, id: &ElementId) {
        let (Some(tag), Some(element)) = (self.tag.applying.clone(), self.eng.element(id)) else {
            return;
        };
        let into = !element.tags.contains(&tag);
        self.set_element_tag(id, &tag, into);
    }

    /// Puts an arrow in the tag being applied, or takes it out when it's in it, where tags hold
    /// arrows.
    pub(super) fn toggle_arrow_in_applying(&mut self, id: &ConnectionId) {
        let (Some(tag), Some(arrow)) = (self.tag.applying.clone(), self.eng.connection(id)) else {
            return;
        };
        let into = !arrow.tags.contains(&tag);
        self.set_arrow_tag(id, &tag, into);
    }

    /// Puts an arrow in the tag `tag_id`, or takes it out, as one undo step, and says so, where
    /// tags hold arrows, as a sequence diagram's messages.
    pub(super) fn set_arrow_tag(&mut self, id: &ConnectionId, tag_id: &str, into: bool) {
        if !T::ID.tags_hold_arrows() {
            return;
        }
        let Some(tag) = self.tag.tags.iter().find(|t| t.id == tag_id).cloned() else {
            return;
        };
        let Some(arrow) = self.eng.connection(id) else {
            return;
        };
        if arrow.tags.contains(&tag.id) == into {
            return;
        }
        let mut tags = arrow.tags.clone();
        if into {
            tags.push(tag.id.clone());
        } else {
            tags.retain(|t| *t != tag.id);
        }
        let tags = hiero_core::tags::in_tag_order(&tags, &self.tag.tags);
        let name = self.eng.connection_name(arrow);
        let id = id.clone();
        self.act(None, move |eng| eng.set_connection_tags(&id, tags));
        self.eng.announcement = format!(
            "{name} {} {}.",
            if into { "put in" } else { "taken out of" },
            tag.name
        );
    }

    /// Puts an element in the tag `tag_id`, or takes it out, as one undo step, and says so.
    /// Where tags hold arrows, elements are in none.
    pub(super) fn set_element_tag(&mut self, id: &ElementId, tag_id: &str, into: bool) {
        if T::ID.tags_hold_arrows() {
            return;
        }
        let Some(tag) = self.tag.tags.iter().find(|t| t.id == tag_id).cloned() else {
            return;
        };
        let Some(element) = self.eng.element(id) else {
            return;
        };
        if element.tags.contains(&tag.id) == into {
            return;
        }
        let label = element.label.clone();
        let order: Vec<String> = self.tag.tags.iter().map(|t| t.id.clone()).collect();
        self.act(None, |eng| {
            eng.replace(id, |mut e| {
                if into {
                    e.tags.push(tag.id.clone());
                    e.tags.sort_by_key(|t| order.iter().position(|o| o == t));
                } else {
                    e.tags.retain(|t| *t != tag.id);
                }
                e
            });
        });
        self.eng.announcement = format!(
            "{label} {} {}.",
            if into { "put in" } else { "taken out of" },
            tag.name
        );
    }

    /// Rings each element in the tag being applied in the accent.
    pub(super) fn paint_applying_rings(
        &self,
        painter: &egui::Painter,
        xf: Transform,
        displayed: &[Laid<T>],
        accent: Color32,
    ) {
        let Some(applying) = &self.tag.applying else {
            return;
        };
        // A message in it is drawn over in the accent, thicker.
        if T::ID.tags_hold_arrows() {
            let stroke = Stroke::new(4.0, accent);
            for line in T::arrow_lines(&self.eng, displayed, self.slide()) {
                if self
                    .eng
                    .connection(&line.id)
                    .is_some_and(|c| c.tags.contains(applying))
                {
                    painter.line_segment([xf.pos(line.from), xf.pos(line.to)], stroke);
                    for b in &line.boxes {
                        painter.rect_stroke(xf.rect(*b), 2, stroke, egui::StrokeKind::Middle);
                    }
                }
            }
            return;
        }
        for element in displayed.iter().filter(|e| e.el.tags.contains(applying)) {
            let rect = xf
                .rect(T::drawn_rect(&self.eng, element))
                .expand(3.0 * xf.zoom + 1.5);
            painter.rect_stroke(rect, 6, Stroke::new(3.0, accent), egui::StrokeKind::Middle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arrow_spans_between_facing_sides_or_across_the_overlap() {
        let above = Rect::new(0.0, 0.0, 100.0, 60.0);
        let below = Rect::new(0.0, 200.0, 100.0, 60.0);
        assert_eq!(arrow_span(above, below), (60.0, 200.0));
        assert_eq!(arrow_span(below, above), (60.0, 200.0));
        // Side by side, overlapping from 30 to 60: across the overlap.
        let beside = Rect::new(300.0, 30.0, 100.0, 60.0);
        assert_eq!(arrow_span(above, beside), (30.0, 60.0));
    }

    #[test]
    fn the_camera_eases_between_two_areas() {
        let a = Rect::new(0.0, 0.0, 100.0, 50.0);
        let b = Rect::new(100.0, 100.0, 300.0, 150.0);
        assert_eq!(between(a, b, 0.0), a);
        assert_eq!(between(a, b, 1.0), b);
        assert_eq!(between(a, b, 0.5), Rect::new(50.0, 50.0, 200.0, 100.0));
    }
}

mod drawing;
mod panel;
mod scenes;
