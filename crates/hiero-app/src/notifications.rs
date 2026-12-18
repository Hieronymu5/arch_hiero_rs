//! Toast notifications: short messages in the window's top-right corner, under the toolbar and
//! over the page, so they
//! never move what's under them, as the prototype has them.
//!
//! Information goes after 5 seconds and a warning after 8; an error stays until it's closed.
//! The time stops while the pointer is over a toast or its close button has focus. At most five
//! show at once, the oldest dropped first. Each is announced as it comes: politely, or at once
//! for an error.

use egui::{Color32, RichText};

use hiero_editor::theme::palette;

/// How serious a toast is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Info,
    Warning,
    Error,
}

impl Kind {
    /// How long it shows, in seconds, or `None` to stay until closed.
    fn duration(self) -> Option<f64> {
        match self {
            Self::Info => Some(5.0),
            Self::Warning => Some(8.0),
            Self::Error => None,
        }
    }
}

/// The most toasts shown at once.
const MAX: usize = 5;
/// How wide a toast is, at most.
const WIDTH: f32 = 360.0;
/// How big a toast's close button is, and the room kept for it right of the text.
const CLOSE_SIZE: f32 = 22.0;
const CLOSE_ROOM: f32 = 20.0;

/// A toast showing.
#[derive(Debug, Clone)]
struct Toast {
    id: u64,
    kind: Kind,
    message: String,
    /// The seconds left before it goes, or `None` while it stays until closed.
    left: Option<f64>,
}

/// The toasts showing, oldest first.
#[derive(Debug, Default)]
pub struct Notifications {
    items: Vec<Toast>,
    next: u64,
}

impl Notifications {
    /// Shows `message`, returning its id, to close it with [`Notifications::dismiss`].
    pub fn show(&mut self, kind: Kind, message: impl Into<String>) -> u64 {
        self.next += 1;
        let id = self.next;
        self.items.push(Toast {
            id,
            kind,
            message: message.into(),
            left: kind.duration(),
        });
        while self.items.len() > MAX {
            self.items.remove(0);
        }
        id
    }

    pub fn info(&mut self, message: impl Into<String>) -> u64 {
        self.show(Kind::Info, message)
    }

    pub fn error(&mut self, message: impl Into<String>) -> u64 {
        self.show(Kind::Error, message)
    }

    /// Closes the toast `id`, if it's still showing.
    pub fn dismiss(&mut self, id: u64) {
        self.items.retain(|t| t.id != id);
    }

    /// Whether the toast `id` is still showing.
    pub fn showing(&self, id: u64) -> bool {
        self.items.iter().any(|t| t.id == id)
    }

    /// The messages showing, oldest first.
    #[cfg(test)]
    pub fn messages(&self) -> Vec<&str> {
        self.items.iter().map(|t| t.message.as_str()).collect()
    }

    /// Counts down `elapsed` seconds on each toast but those in `paused`, closing those whose
    /// time is up.
    fn tick(&mut self, elapsed: f64, paused: &[u64]) {
        for toast in &mut self.items {
            if let Some(left) = &mut toast.left
                && !paused.contains(&toast.id)
            {
                *left -= elapsed;
            }
        }
        self.items.retain(|t| t.left.is_none_or(|left| left > 0.0));
    }

    /// Draws the toasts in the window's top-right corner, below the header, each with a close
    /// button in its own top-right corner.
    pub fn ui(&mut self, ctx: &egui::Context) {
        if self.items.is_empty() {
            return;
        }
        let dark = ctx.global_style().visuals.dark_mode;
        let mut close = None;
        let mut paused = Vec::new();
        egui::Area::new(egui::Id::unique("hiero-app.notifications"))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-16.0, 86.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_max_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 8.0;
                let colors = palette(ui);
                for toast in &self.items {
                    let (fill, border) = tones(toast.kind, dark);
                    let frame = egui::Frame::new()
                        .fill(fill)
                        .stroke(egui::Stroke::new(1.0, border))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(12, 10))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 12,
                            spread: 0,
                            color: Color32::from_black_alpha(50),
                        });
                    let shown = frame.show(ui, |ui| {
                        ui.set_width(WIDTH - 24.0);
                        // The text, leaving room on its right for the close button.
                        ui.allocate_ui(egui::vec2(WIDTH - 24.0 - CLOSE_ROOM, 0.0), |ui| {
                            let text = ui.add(
                                egui::Label::new(RichText::new(&toast.message).color(colors.text))
                                    .wrap(),
                            );
                            // Announced politely, or at once for an error.
                            ui.ctx().accesskit_node_builder(text.id, |node| {
                                node.set_live(if toast.kind == Kind::Error {
                                    egui::accesskit::Live::Assertive
                                } else {
                                    egui::accesskit::Live::Polite
                                });
                            });
                        });
                    });
                    // The close button, in the toast's top-right corner.
                    let corner = shown.response.rect.right_top();
                    let place = egui::Rect::from_min_size(
                        corner + egui::vec2(-CLOSE_SIZE - 4.0, 4.0),
                        egui::vec2(CLOSE_SIZE, CLOSE_SIZE),
                    );
                    let x = ui
                        .put(
                            place,
                            egui::Button::new(RichText::new("×").size(18.0)).frame(false),
                        )
                        .on_hover_text("Close");
                    x.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            "Close the notification",
                        )
                    });
                    let escape = x.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if x.clicked() || escape {
                        close = Some(toast.id);
                    }
                    let (focused, rect) = (x.has_focus(), shown.response);
                    if focused || rect.contains_pointer() {
                        paused.push(toast.id);
                    }
                }
            });
        if let Some(id) = close {
            self.dismiss(id);
        }
        let elapsed = f64::from(ctx.input(|i| i.stable_dt).min(0.25));
        self.tick(elapsed, &paused);
        if self.items.iter().any(|t| t.left.is_some()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

/// A toast's fill and border for `kind`, in the light or dark theme: tinted by how serious it
/// is, with the text the theme's own, at AA contrast on either.
fn tones(kind: Kind, dark: bool) -> (Color32, Color32) {
    match (kind, dark) {
        (Kind::Info, false) => (
            Color32::from_rgb(0xee, 0xf4, 0xfb),
            Color32::from_rgb(0x6b, 0x9b, 0xd1),
        ),
        (Kind::Info, true) => (
            Color32::from_rgb(0x1c, 0x2a, 0x3a),
            Color32::from_rgb(0x4f, 0x7d, 0xb3),
        ),
        (Kind::Warning, false) => (
            Color32::from_rgb(0xfd, 0xf5, 0xe0),
            Color32::from_rgb(0xc9, 0x93, 0x1e),
        ),
        (Kind::Warning, true) => (
            Color32::from_rgb(0x33, 0x2a, 0x14),
            Color32::from_rgb(0xb3, 0x86, 0x22),
        ),
        (Kind::Error, false) => (
            Color32::from_rgb(0xfc, 0xec, 0xec),
            Color32::from_rgb(0xc9, 0x4a, 0x4a),
        ),
        (Kind::Error, true) => (
            Color32::from_rgb(0x3a, 0x1d, 0x1d),
            Color32::from_rgb(0xc0, 0x55, 0x55),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn information_and_warnings_go_in_time_and_errors_stay() {
        let mut toasts = Notifications::default();
        toasts.info("Saved.");
        toasts.show(Kind::Warning, "Reloaded.");
        let error = toasts.error("Couldn't save.");
        toasts.tick(6.0, &[]);
        assert_eq!(toasts.messages(), ["Reloaded.", "Couldn't save."]);
        toasts.tick(3.0, &[]);
        assert_eq!(toasts.messages(), ["Couldn't save."]);
        toasts.dismiss(error);
        assert!(toasts.messages().is_empty());
    }

    #[test]
    fn a_paused_toast_waits_and_only_five_show() {
        let mut toasts = Notifications::default();
        let held = toasts.info("Held.");
        toasts.tick(10.0, &[held]);
        assert!(toasts.showing(held));
        for i in 0..5 {
            toasts.info(format!("{i}"));
        }
        assert_eq!(toasts.messages(), ["0", "1", "2", "3", "4"]);
    }
}
