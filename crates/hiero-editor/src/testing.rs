//! A diagram editor in a window with no screen, driven a frame at a time by pointer and key
//! events, for each type's UI tests. On with the `testing` feature: a diagram crate takes it as a
//! dev-dependency, `hiero-editor = { workspace = true, features = ["testing"] }`.
//!
//! ```ignore
//! let mut w = Window::<Conceptual>::with(json!([
//!     { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300 },
//! ]));
//! let at = w.screen(Point::new(60.0, 320.0), Vec2::ZERO);
//! w.double_click(at);
//! w.type_text("ERP");
//! w.key(egui::Key::Enter);
//! assert_eq!(w.label("a1"), "ERP");
//! ```

use egui::{Event, Id, Modifiers, PointerButton, Pos2, RawInput, Vec2};
use hiero_core::engine::Engine;
use hiero_core::geometry::Point;
use hiero_core::model::ElementId;
use hiero_core::text::EstimateText;

use crate::view::View;
use crate::{DiagramEditor, DiagramView, Editor};

static ESTIMATE: EstimateText = EstimateText;

/// The window's size, in points.
pub const SIZE: Vec2 = Vec2::new(1600.0, 1000.0);

/// An editor in a window, driven by events a frame at a time.
pub struct Window<T: DiagramView> {
    pub ctx: egui::Context,
    pub editor: Editor<T>,
    /// The editor's id salt, which its widgets' ids are made from.
    pub salt: Id,
    /// The text last put on the system clipboard.
    pub copied: Option<String>,
    /// The pointer's look after the last frame.
    pub cursor: egui::CursorIcon,
    /// The time the next frame is drawn at, in seconds, when it's set.
    pub time: Option<f64>,
}

impl<T: DiagramView> Window<T> {
    /// A window on a diagram of `elements` (JSON, as stored) and no arrows, measuring text as
    /// the MCP server does, after its first frame.
    pub fn with(elements: serde_json::Value) -> Self {
        Self::with_arrows(elements, serde_json::json!([]))
    }

    /// A window on a diagram of `elements` and `connections`, as stored.
    pub fn with_arrows(elements: serde_json::Value, connections: serde_json::Value) -> Self {
        let elements = serde_json::from_value(elements).expect("elements of this type");
        let connections = serde_json::from_value(connections).expect("arrows of this type");
        let eng =
            Engine::<T>::new(elements, connections, T::Colors::default()).with_measure(&ESTIMATE);
        let salt = Id::unique("test");
        let mut window = Self {
            ctx: egui::Context::default(),
            editor: Editor::new(eng, salt),
            salt,
            copied: None,
            cursor: egui::CursorIcon::Default,
            time: None,
        };
        window.frame(vec![], Modifiers::NONE);
        window
    }

    /// Draws one frame, given `events` and the keys held.
    pub fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, SIZE)),
            events: [Event::ModifiersChanged(modifiers)]
                .into_iter()
                .chain(events)
                .collect(),
            time: self.time,
            ..RawInput::default()
        };
        let editor = &mut self.editor;
        // Nothing draws the output, so its new textures are let go.
        let mut output = self.ctx.run_ui(input, |ui| editor.ui(ui));
        output.textures_delta.clear();
        self.cursor = output.platform_output.cursor_icon;
        for command in output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                self.copied = Some(text);
            }
        }
    }

    /// Draws frames with nothing happening, long enough after a click that the next one
    /// doesn't make a double-click with it.
    pub fn settle(&mut self) {
        for _ in 0..20 {
            self.frame(vec![], Modifiers::NONE);
        }
    }

    /// Where a canvas point is on screen, with the canvas scrolled by `scroll`.
    pub fn screen(&self, p: Point, scroll: Vec2) -> Pos2 {
        let canvas = self
            .ctx
            .read_response(self.salt.with("canvas"))
            .expect("the canvas was drawn")
            .rect;
        // Where the paper starts: the canvas's corner, or while viewing, the drawing's.
        View {
            scroll,
            corner: self.editor.view().corner,
            ..View::default()
        }
        .transform(canvas)
        .pos(p)
    }

    /// Where a canvas point is on screen, unscrolled.
    pub fn at(&self, x: f64, y: f64) -> Pos2 {
        self.screen(Point::new(x, y), Vec2::ZERO)
    }

    /// Clicks at `at`, holding `modifiers`.
    pub fn click(&mut self, at: Pos2, modifiers: Modifiers) {
        let press = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        };
        self.settle();
        self.frame(vec![Event::PointerMoved(at)], modifiers);
        self.frame(vec![press(true)], modifiers);
        self.frame(vec![press(false)], modifiers);
        self.frame(vec![], Modifiers::NONE);
    }

    /// Drags from `from` to `to` with `button`, holding `modifiers`, in a few steps.
    pub fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton, modifiers: Modifiers) {
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers,
        };
        self.settle();
        self.frame(vec![Event::PointerMoved(from)], modifiers);
        self.frame(vec![press(from, true)], modifiers);
        for t in [0.25, 0.5, 0.75, 1.0] {
            self.frame(vec![Event::PointerMoved(from + (to - from) * t)], modifiers);
        }
        self.frame(vec![press(to, false)], modifiers);
        self.frame(vec![], Modifiers::NONE);
    }

    /// Double-clicks at `at`.
    pub fn double_click(&mut self, at: Pos2) {
        let press = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.settle();
        self.frame(vec![Event::PointerMoved(at)], Modifiers::NONE);
        self.frame(vec![press(true), press(false)], Modifiers::NONE);
        self.frame(vec![press(true), press(false)], Modifiers::NONE);
        // A field opens, focused, with its text selected.
        self.frame(vec![], Modifiers::NONE);
    }

    /// Presses and lets go of `key`.
    pub fn key(&mut self, key: egui::Key) {
        self.key_with(key, Modifiers::NONE);
    }

    /// Presses and lets go of `key`, holding `modifiers`.
    pub fn key_with(&mut self, key: egui::Key, modifiers: Modifiers) {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.frame(vec![event], modifiers);
        self.frame(vec![], Modifiers::NONE);
    }

    /// Types `text` over what's selected in the focused field.
    pub fn type_text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.into())], Modifiers::NONE);
    }

    /// The label of the element `id`.
    pub fn label(&self, id: &str) -> String {
        self.editor
            .eng
            .element(&id.into())
            .expect("an element with that id")
            .label
            .clone()
    }

    /// The ids of the selected elements, sorted.
    pub fn selection(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self
            .editor
            .eng
            .selection
            .iter()
            .map(ElementId::as_str)
            .collect();
        ids.sort_unstable();
        ids
    }
}
