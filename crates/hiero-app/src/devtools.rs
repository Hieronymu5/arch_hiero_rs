//! Development aids for checking the app without clicking through it, set by environment
//! variables:
//!
//! - `ARCH_HIERO_DB`: the database file to use instead of the usual one. The list of recent
//!   databases is neither read nor changed, and the app's settings (`app.ron`: theme, zooms,
//!   window) are kept beside the database, as `<db>.app.ron`, not with the user's.
//! - `ARCH_HIERO_SAMPLES`: set to load the sample diagrams on start, into an empty database.
//! - `ARCH_HIERO_OPEN`: the name of a diagram to open on start, or several separated by " > "
//!   to open in turn, as clicking from one to the next would.
//! - `ARCH_HIERO_NEW`: a diagram type, such as `physical`, to create a diagram of and open.
//! - `ARCH_HIERO_IMPORT`: a file to import on start, as Import Diagram does: a diagram's zip,
//!   or a Structurizr workspace, which opens the dialog asking how to import it.
//! - `ARCH_HIERO_SELECT`: the name of an element to select in the open diagram.
//! - `ARCH_HIERO_VIEW`: set to view the open diagram rather than edit it.
//! - `ARCH_HIERO_THEME`: `light` or `dark`, to show this run in that theme without saving it
//!   (read in `main.rs`).
//! - `ARCH_HIERO_WINDOW`: `maximized`, `fullscreen`, or `windowed`, to make the window so once
//!   the app has started, as the title bar's double-click or the green button does; several
//!   separated by `,`, such as `fullscreen,windowed`, are made a few seconds apart.
//! - `ARCH_HIERO_DETAILS`: set to show the open diagram's Settings page, on the tab it
//!   names, such as `tags`, if any.
//! - `ARCH_HIERO_SCREENSHOT`: a PNG path; the window is saved there after it has settled, and
//!   the app quits.
//! - `ARCH_HIERO_SCREENSHOT_AFTER`: how many seconds to wait before the screenshot.
//! - `ARCH_HIERO_MODEL_TAB`: for an open C4 model, the tab to show: `views`, `properties`,
//!   `dsl`, `json`, `styles`, or `snapshots`; for an open sequence diagram, `diagram` or `dsl`.
//! - `ARCH_HIERO_CLICKS`: clicks to make once the app has settled, in points from the window's
//!   top left, separated by `;`, such as `400,300;420,310`, one after another. `x,y>x2,y2`
//!   drags from the first point to the second. A click that isn't a point, such as
//!   `Perspective;Crate`, clicks the middle of the widget with that label (case ignored; the
//!   smallest one whose label starts with it when none is named so), waiting up to 5 seconds
//!   for it to show. An element's name or an arrow's text on the canvas works too, when no
//!   widget has it; `canvas:` before it looks only there.
//! - `ARCH_HIERO_LABELS`: a file to write each labelled widget's label and place to, then what's
//!   on the canvas, with `canvas:` before its name, once the clicks are made, for finding what `ARCH_HIERO_CLICKS` can name.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::App;

#[derive(Default)]
pub struct DevTools {
    samples: bool,
    open: Option<String>,
    new: Option<String>,
    import: Option<std::path::PathBuf>,
    select: Option<String>,
    view: bool,
    /// The Settings tab to show, by its label, such as "Tags"; empty for the first.
    details: Option<String>,
    /// The C4 model tab to show, by its label.
    model_tab: Option<String>,
    /// The window commands still to send, the next first, and when the last was sent.
    window: Vec<egui::ViewportCommand>,
    window_sent: Option<std::time::Instant>,
    /// The clicks and drags still to make, the next first.
    clicks: Vec<Gesture>,
    /// Where to list the labelled widgets, once the clicks are made.
    labels: Option<std::path::PathBuf>,
    /// The frame the next named click began looking for its widget.
    looking_since: Option<u32>,
    /// Each labelled widget the last frame drew, and where, once a click or list needs them.
    widgets: Vec<(String, egui::Rect)>,
    /// How far into the click or drag being made.
    step: u32,
    screenshot: Option<std::path::PathBuf>,
    frame: u32,
    started: Option<std::time::Instant>,
    delay: f32,
    requested: bool,
    done: Arc<AtomicBool>,
}

impl DevTools {
    pub fn from_env() -> Self {
        Self {
            samples: std::env::var_os("ARCH_HIERO_SAMPLES").is_some(),
            open: std::env::var("ARCH_HIERO_OPEN").ok(),
            new: std::env::var("ARCH_HIERO_NEW").ok(),
            import: std::env::var_os("ARCH_HIERO_IMPORT").map(Into::into),
            select: std::env::var("ARCH_HIERO_SELECT").ok(),
            view: std::env::var_os("ARCH_HIERO_VIEW").is_some(),
            details: std::env::var("ARCH_HIERO_DETAILS").ok(),
            model_tab: std::env::var("ARCH_HIERO_MODEL_TAB").ok(),
            window: std::env::var("ARCH_HIERO_WINDOW")
                .unwrap_or_default()
                .split(',')
                .filter_map(|state| match state.trim() {
                    "maximized" => Some(egui::ViewportCommand::Maximized(true)),
                    "fullscreen" => Some(egui::ViewportCommand::Fullscreen(true)),
                    "windowed" => Some(egui::ViewportCommand::Fullscreen(false)),
                    _ => None,
                })
                .collect(),
            clicks: std::env::var("ARCH_HIERO_CLICKS")
                .unwrap_or_default()
                .split(';')
                .filter_map(Gesture::parse)
                .collect(),
            labels: std::env::var_os("ARCH_HIERO_LABELS").map(Into::into),
            delay: std::env::var("ARCH_HIERO_SCREENSHOT_AFTER")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            screenshot: std::env::var_os("ARCH_HIERO_SCREENSHOT").map(Into::into),
            ..Self::default()
        }
    }

    /// Makes the next click or drag, once the app has settled: the pointer moved to where it
    /// starts, pressed, moved to where it ends a step at a time, and let go.
    pub fn raw_input(&mut self, raw: &mut egui::RawInput) {
        /// The frames a drag's move takes.
        const MOVES: u32 = 12;
        if self.frame < 20 {
            return;
        }
        let Some(&Gesture::At(from, to)) = self.clicks.first() else {
            return;
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let moves = if from == to { 0 } else { MOVES };
        match self.step {
            0 => raw.events.push(egui::Event::PointerMoved(from)),
            1 => raw.events.push(button(from, true)),
            n if n < 2 + moves => {
                #[allow(clippy::cast_precision_loss, reason = "a dozen steps")]
                let t = (n - 1) as f32 / moves as f32;
                raw.events.push(egui::Event::PointerMoved(from.lerp(to, t)));
            }
            n if n == 2 + moves => raw.events.push(button(to, false)),
            n if n > 6 + moves => {
                self.clicks.remove(0);
                self.step = 0;
                return;
            }
            _ => {}
        }
        self.step += 1;
    }

    pub fn frame(&mut self, app: &mut App, ctx: &egui::Context) {
        self.frame += 1;
        if self.frame == 1 && (self.labels.is_some() || self.clicks.iter().any(Gesture::is_named)) {
            // Widgets' labels and places come from the accessibility tree.
            ctx.enable_accesskit();
        }
        self.find_named_click(ctx);
        // Each window change a few seconds after the last, once it has finished.
        if self.frame > 5
            && !self.window.is_empty()
            && self
                .window_sent
                .is_none_or(|at| at.elapsed().as_secs_f32() >= 3.0)
        {
            ctx.send_viewport_cmd(self.window.remove(0));
            self.window_sent = Some(std::time::Instant::now());
        }
        if !self.window.is_empty() {
            ctx.request_repaint();
        }
        if std::mem::take(&mut self.samples) && app.list.is_empty() {
            app.load_samples();
        }
        // Several names, such as "Sales > Payments", open each in turn, as clicking through
        // them would.
        // An imported diagram reaches the list a few frames in, so the first is waited for.
        let listed = |name: &str| app.list.iter().any(|s| s.meta.name == name);
        if let Some(names) = self.open.take() {
            let first = names.split(" > ").next().unwrap_or_default();
            if !listed(first) && self.frame < 300 {
                self.open = Some(names);
                ctx.request_repaint();
            } else {
                for name in names.split(" > ") {
                    if let Some(summary) = app.list.iter().find(|s| s.meta.name == name).cloned() {
                        app.open_diagram(&summary.meta.id, self.view);
                    }
                }
            }
        }
        if let Some(kind) = self.new.take()
            && let Some(t) = hiero_core::model::DiagramTypeId::parse(&kind)
        {
            app.form = crate::app::DetailsForm {
                name: format!("New {}", t.label()),
                diagram_type: Some(t),
                ..Default::default()
            };
            app.create();
        }
        if let Some(path) = self.import.take() {
            app.import_path(&path);
        }
        // These wait for the diagram to open.
        let opened = self.frame > 5 && self.open.is_none() && app.open.is_some();
        if opened
            && let Some(label) = self.select.take()
            && let Some(open) = &mut app.open
        {
            open.editor.select_by_label(&label);
        }
        if opened
            && let Some(open) = &mut app.open
            && let Some(tab) = self.model_tab.take()
            && let Some(any) = open.editor.as_any_mut()
        {
            if let Some(model) = any.downcast_mut::<crate::c4_model::ModelEditor>() {
                model.show_tab_named(&tab);
            } else if let Some(page) = any.downcast_mut::<crate::sequence_page::SequencePage>() {
                page.show_tab_named(&tab);
            }
        }
        if opened
            && std::mem::take(&mut self.view)
            && let Some(open) = &mut app.open
        {
            open.editor.set_viewing(true);
        }
        if opened && let Some(tab) = self.details.take() {
            app.start_details();
            if let Some(tab) = crate::app::DetailsTab::ALL
                .into_iter()
                .find(|t| t.label().eq_ignore_ascii_case(&tab))
            {
                app.form.tab = tab;
            }
        }
        if self.clicks.is_empty()
            && self.frame > 40
            && let Some(path) = self.labels.take()
        {
            let mut list = self.widgets.clone();
            list.sort_by(|a, b| {
                (a.1.min.y, a.1.min.x)
                    .partial_cmp(&(b.1.min.y, b.1.min.x))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let text: String = list
                .iter()
                .map(|(label, r)| {
                    format!(
                        "{label}\t{:.0},{:.0} {:.0}×{:.0}\n",
                        r.center().x,
                        r.center().y,
                        r.width(),
                        r.height()
                    )
                })
                .collect();
            if let Err(e) = std::fs::write(&path, text) {
                eprintln!("ARCH_HIERO_LABELS: {e}");
            }
        }
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        if self.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // The wait starts once the clicks are made.
        if !self.clicks.is_empty() {
            ctx.request_repaint();
            return;
        }
        let started = *self.started.get_or_insert_with(std::time::Instant::now);
        if self.frame > 40 && started.elapsed().as_secs_f32() >= self.delay && !self.requested {
            self.requested = true;
            let done = self.done.clone();
            let repaint = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    let [w, h] = image.size;
                    let bytes: Vec<u8> = image
                        .pixels
                        .iter()
                        .flat_map(egui::Color32::to_array)
                        .collect();
                    if let Some(buffer) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                        let _ = buffer.save(&path);
                    }
                    done.store(true, Ordering::SeqCst);
                    repaint.request_repaint();
                }),
            ));
        }
        ctx.request_repaint();
    }

    /// Called once the frame's UI is drawn, to note its labelled widgets.
    pub fn after_ui(&mut self, ctx: &egui::Context) {
        if self.labels.is_some() || self.clicks.iter().any(Gesture::is_named) {
            self.widgets = labelled_widgets(ctx);
            let names = hiero_editor::canvas_names::take(ctx).into_iter();
            self.widgets
                .extend(names.map(|(name, at)| (format!("{CANVAS}{name}"), at)));
        }
    }

    /// Turns the next click, when it names a widget, into a click on that widget's middle once
    /// it shows, or drops it after 5 seconds' looking.
    fn find_named_click(&mut self, ctx: &egui::Context) {
        if self.frame < 20 || self.step != 0 {
            return;
        }
        let Some(Gesture::Named(name)) = self.clicks.first() else {
            return;
        };
        let since = *self.looking_since.get_or_insert(self.frame);
        let list = &self.widgets;
        let name = name.to_lowercase();
        let smallest = |found: Vec<&(String, egui::Rect)>| {
            found
                .into_iter()
                .min_by(|a, b| a.1.area().total_cmp(&b.1.area()))
                .map(|(_, r)| r.center())
        };
        let exact = smallest(
            list.iter()
                .filter(|(l, _)| l.to_lowercase() == name)
                .collect(),
        );
        let starting = |name: &str| {
            smallest(
                list.iter()
                    .filter(|(l, _)| l.to_lowercase().starts_with(name))
                    .collect(),
            )
        };
        let found = exact
            .or_else(|| starting(&name))
            .or_else(|| starting(&format!("{CANVAS}{name}")));
        if let Some(at) = found {
            self.clicks[0] = Gesture::At(at, at);
            self.looking_since = None;
        } else if self.frame - since > 300 {
            eprintln!("ARCH_HIERO_CLICKS: nothing is labelled “{name}”");
            self.clicks.remove(0);
            self.looking_since = None;
        }
        ctx.request_repaint();
    }
}

/// What's before the name of something on the canvas, in the list of labels and in a click.
const CANVAS: &str = "canvas:";

/// A click or drag `ARCH_HIERO_CLICKS` asks for.
#[derive(Debug, Clone, PartialEq)]
enum Gesture {
    /// From one point to another, in points; the same point for a click.
    At(egui::Pos2, egui::Pos2),
    /// A click on the widget with this label.
    Named(String),
}

impl Gesture {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let point = |xy: &str| {
            let (x, y) = xy.split_once(',')?;
            Some(egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?))
        };
        let at = match text.split_once('>') {
            Some((from, to)) => point(from).zip(point(to)),
            None => point(text).map(|p| (p, p)),
        };
        Some(at.map_or_else(|| Self::Named(text.to_owned()), |(a, b)| Self::At(a, b)))
    }

    fn is_named(&self) -> bool {
        matches!(self, Self::Named(_))
    }
}

/// Each widget with a label this frame has drawn so far, and where it is, from its
/// accessibility tree, which egui hands on at the end of the frame.
fn labelled_widgets(ctx: &egui::Context) -> Vec<(String, egui::Rect)> {
    ctx.viewport(|v| {
        v.this_pass
            .accesskit_state
            .as_ref()
            .map(|state| {
                state
                    .nodes
                    .values()
                    .filter_map(|node| {
                        let label = node.label()?.trim();
                        let b = node.bounds()?;
                        #[allow(clippy::cast_possible_truncation, reason = "screen points")]
                        let rect = egui::Rect::from_min_max(
                            egui::pos2(b.x0 as f32, b.y0 as f32),
                            egui::pos2(b.x1 as f32, b.y1 as f32),
                        );
                        (!label.is_empty() && rect.is_positive()).then(|| (label.to_owned(), rect))
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_are_points_drags_or_labels() {
        let p = egui::pos2;
        assert_eq!(
            Gesture::parse("400, 300"),
            Some(Gesture::At(p(400.0, 300.0), p(400.0, 300.0)))
        );
        assert_eq!(
            Gesture::parse("1,2>3,4"),
            Some(Gesture::At(p(1.0, 2.0), p(3.0, 4.0)))
        );
        assert_eq!(
            Gesture::parse(" Crate "),
            Some(Gesture::Named("Crate".into()))
        );
        assert_eq!(
            Gesture::parse("Save > Close"),
            Some(Gesture::Named("Save > Close".into()))
        );
        assert_eq!(Gesture::parse(""), None);
    }
}
