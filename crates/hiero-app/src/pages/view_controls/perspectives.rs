//! The toolbar's perspective button, shown when the diagram's elements have perspectives.

use egui::{RichText, Ui};
use hiero_editor::DiagramEditor;
use hiero_editor::theme::palette;

use super::icons::{CUBE, cube_icon};
use super::{BUTTON, CHEVRON, NAME_PADDING, name_and_chevron, name_font, name_width, quiet_button};

/// How wide the button is, showing `shown` or "None".
pub(super) fn width(ui: &Ui, shown: Option<&str>) -> f32 {
    let name = name_width(ui, shown.unwrap_or("None"), shown.is_some());
    2.0 * NAME_PADDING + CUBE + 4.0 + name + 4.0 + CHEVRON
}

/// The toolbar's perspective button, viewing or editing, when the diagram's elements have
/// perspectives: a cube with one face shaded, the perspective shown (or "None"), and a chevron,
/// which lists None and each perspective to choose from. Shaded while a perspective is shown
/// or the list is open.
pub(super) fn perspective_button(
    ui: &mut Ui,
    editor: &mut dyn DiagramEditor,
    names: &[String],
    shown: Option<&str>,
) {
    let menu_id = egui::Id::unique("hiero-app.perspective-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let width = width(ui, shown);
    let font = name_font(shown.is_some());
    let label = match shown {
        Some(name) => format!("Perspective: {name}. Choose another"),
        None => "Perspective: None. Choose a perspective".to_owned(),
    };
    let button = quiet_button(
        ui,
        egui::vec2(width, BUTTON.y),
        &label,
        true,
        Some(shown.is_some() || open),
        |p, c, col| {
            let left = c.x - width / 2.0 + NAME_PADDING;
            cube_icon(p, egui::pos2(left + CUBE / 2.0, c.y), col);
            name_and_chevron(
                p,
                egui::pos2(left + CUBE + 4.0, c.y),
                shown.unwrap_or("None"),
                &font,
                col,
            );
        },
    )
    .on_hover_text("Choose perspective");
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            hiero_editor::widgets::menu_heading(ui, "Perspective");
            let none = std::iter::once(None);
            for name in none.chain(names.iter().map(|n| Some(n.as_str()))) {
                let current = name == shown;
                let text = format!(
                    "{}  {}",
                    if current { "✓" } else { "   " },
                    name.unwrap_or("None")
                );
                let text = if current {
                    RichText::new(text).color(palette(ui).accent).strong()
                } else {
                    RichText::new(text)
                };
                if ui.button(text).clicked() {
                    chosen = Some(name.map(str::to_owned));
                }
            }
        });
    if let Some(name) = chosen {
        editor.set_perspective(name.as_deref());
    }
}
