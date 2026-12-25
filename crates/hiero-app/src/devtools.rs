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
//!   drags from the first point to the second.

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
    /// Clicks still to make, in points, the next first.
    /// Where each click or drag still to make starts and ends, the next first.
    clicks: Vec<(egui::Pos2, egui::Pos2)>,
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
                .filter_map(|gesture| {
                    let point = |xy: &str| {
                        let (x, y) = xy.split_once(',')?;
                        Some(egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?))
                    };
                    match gesture.split_once('>') {
                        Some((from, to)) => Some((point(from)?, point(to)?)),
                        None => point(gesture).map(|p| (p, p)),
                    }
                })
                .collect(),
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
        let Some(&(from, to)) = self.clicks.first() else {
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
        if let Some(names) = self.open.take() {
            for name in names.split(" > ") {
                if let Some(summary) = app.list.iter().find(|s| s.meta.name == name).cloned() {
                    app.open_diagram(&summary.meta.id, self.view);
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
        if self.frame > 5
            && let Some(label) = self.select.take()
            && let Some(open) = &mut app.open
        {
            open.editor.select_by_label(&label);
        }
        if self.frame > 5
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
        if self.frame > 5
            && std::mem::take(&mut self.view)
            && let Some(open) = &mut app.open
        {
            open.editor.set_viewing(true);
        }
        if self.frame > 5
            && app.open.is_some()
            && let Some(tab) = self.details.take()
        {
            app.start_details();
            if let Some(tab) = crate::app::DetailsTab::ALL
                .into_iter()
                .find(|t| t.label().eq_ignore_ascii_case(&tab))
            {
                app.form.tab = tab;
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
}
