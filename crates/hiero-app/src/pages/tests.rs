use egui::{Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput};

#[test]
fn the_moon_stays_inside_its_icon_wherever_it_lands() {
    // The window's width moves the theme picker by fractions of a pixel; at none of them
    // may the outline's tessellation spike out of the icon.
    let scale = 18.0 / 24.0;
    let stroke = egui::Stroke::new(2.0 * scale, egui::Color32::WHITE);
    for pixels_per_point in [1.0, 2.0] {
        for step in 0..64 {
            #[expect(clippy::cast_precision_loss, reason = "small counts")]
            let offset = step as f32 / 64.0;
            let center = egui::pos2(1000.0 + offset * 3.0, 30.0 + offset);
            let mut tessellator = egui::epaint::Tessellator::new(
                pixels_per_point,
                egui::epaint::TessellationOptions::default(),
                [1, 1],
                Vec::new(),
            );
            let mut mesh = egui::epaint::Mesh::default();
            for arc in super::theme_picker::crescent(center, scale) {
                tessellator.tessellate_shape(egui::Shape::line(arc, stroke), &mut mesh);
            }
            let bounds = egui::Rect::from_center_size(center, egui::vec2(18.0, 18.0));
            for vertex in &mesh.vertices {
                assert!(
                    bounds.contains(vertex.pos),
                    "a vertex at {:?} is outside the moon's icon around {center:?}",
                    vertex.pos
                );
            }
        }
    }
}

use super::theme_picker::{BrightnessChange, brightness_picker, steps_text};
use hiero_editor::theme::Brightness;

/// The brightness picker in a window, driven by input a frame at a time.
struct Window {
    ctx: egui::Context,
    foreground: Brightness,
    background: Brightness,
    toggle: Id,
}

impl Window {
    /// Tabs to the picker's button, with both brightnesses as designed.
    fn new() -> Self {
        let mut w = Self {
            ctx: egui::Context::default(),
            foreground: Brightness::default(),
            background: Brightness::default(),
            toggle: Id::NULL,
        };
        w.frame(vec![]);
        w.key(Key::Tab);
        w.toggle = w.focused().unwrap();
        w
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        let (foreground, background, mut changed) = (self.foreground, self.background, None);
        self.ctx
            .run_ui(input, |ui| {
                let header = crate::brand::HeaderColors::new(false, egui::Color32::WHITE);
                changed = brightness_picker(ui, foreground, background, &header);
            })
            .textures_delta
            .clear();
        match changed {
            Some(BrightnessChange::Foreground(b)) => self.foreground = b,
            Some(BrightnessChange::Background(b)) => self.background = b,
            None => {}
        }
    }

    fn key(&mut self, key: Key) {
        let press = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
        self.frame(vec![]);
    }

    fn click(&mut self, id: Id) {
        let pos: Pos2 = self.ctx.read_response(id).unwrap().rect.center();
        let press = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
        self.frame(vec![]);
    }

    fn popup(&self) -> Id {
        egui::Popup::default_response_id(&self.ctx.read_response(self.toggle).unwrap())
    }

    fn is_open(&self) -> bool {
        egui::Popup::is_id_open(&self.ctx, self.popup())
    }

    fn focused(&self) -> Option<Id> {
        self.ctx.memory(egui::Memory::focused)
    }
}

#[test]
fn opens_on_the_foreground_slider_and_closes_on_escape() {
    let mut w = Window::new();
    assert!(!w.is_open());
    w.click(w.toggle);
    assert!(w.is_open());
    // Focus goes to the first slider, so the arrow keys move it.
    let slider = w.focused().unwrap();
    assert_ne!(slider, w.toggle);
    w.key(Key::ArrowUp);
    // In the theme showing, egui's dark one.
    assert_eq!(w.foreground, Brightness { light: 0, dark: 1 });
    assert_eq!(w.background, Brightness::default());
    assert!(w.is_open());

    w.key(Key::Escape);
    assert!(!w.is_open());
    assert_eq!(w.focused(), Some(w.toggle));
}

#[test]
fn closes_on_a_click_elsewhere() {
    let mut w = Window::new();
    w.click(w.toggle);
    assert!(w.is_open());
    let far = Pos2::new(700.0, 500.0);
    for pressed in [true, false] {
        w.frame(vec![Event::PointerButton {
            pos: far,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    w.frame(vec![]);
    assert!(!w.is_open());
    assert_eq!(w.foreground, Brightness::default());
}

#[test]
fn says_a_brightness_in_words() {
    assert_eq!(steps_text(0), "As designed");
    assert_eq!(steps_text(1), "1 step lighter");
    assert_eq!(steps_text(-3), "3 steps darker");
}
