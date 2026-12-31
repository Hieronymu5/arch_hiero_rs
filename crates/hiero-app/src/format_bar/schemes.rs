//! Choosing a diagram's colour scheme, on the toolbar and in Settings.

use std::collections::BTreeMap;

use egui::{Color32, RichText, Ui};
use hiero_editor::widgets::shown_color;

use super::{BUTTON, DROPDOWN_GAP, DROPDOWN_PADDING, menu_text};
use crate::ui_controls::{CHEVRON, chevron, quiet_button};

/// How a scheme's four key colours are drawn, each a dot overlapping the last.
struct Dots {
    size: f32,
    /// How far along each next one is.
    step: f32,
    /// Whether each has a faint dark edge inside its ring.
    edged: bool,
}

const TOOLBAR_DOTS: Dots = Dots {
    size: 14.0,
    step: 10.0,
    edged: true,
};
const SETTINGS_DOTS: Dots = Dots {
    size: 16.0,
    step: 12.0,
    edged: false,
};

const DOTS_WIDTH: f32 = TOOLBAR_DOTS.size + 3.0 * TOOLBAR_DOTS.step;

pub(super) const SCHEME_WIDTH: f32 = 2.0 * DROPDOWN_PADDING + DOTS_WIDTH + DROPDOWN_GAP + CHEVRON;

impl Dots {
    /// Paints `colors`, ringed in `ring`, from the middle of their left.
    fn paint(&self, painter: &egui::Painter, left: egui::Pos2, colors: &[Color32], ring: Color32) {
        let radius = self.size / 2.0;
        for (i, color) in colors.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "four dots")]
            let center = left + egui::vec2(radius + i as f32 * self.step, 0.0);
            painter.circle(center, radius, *color, egui::Stroke::new(1.5, ring));
            if self.edged {
                let edge = egui::Stroke::new(1.0, Color32::from_black_alpha(51));
                painter.circle_stroke(center, radius - 0.75, edge);
            }
        }
    }
}

/// The key colours among a diagram's, as they're shown.
fn shown_keys(ui: &Ui, colors: &BTreeMap<String, String>) -> Vec<Color32> {
    hiero_core::color_schemes::SCHEME_KEY_COLORS
        .iter()
        .map(|key| shown_color(ui, colors.get(*key).map_or("", String::as_str)))
        .collect()
}

/// The colour scheme dropdown: the four key colours of the scheme the diagram is, and a
/// chevron, listing the schemes, each with its name and colours. Every colour of the one
/// chosen, unless it's the one already.
pub(super) fn scheme_menu(
    ui: &mut Ui,
    colors: &BTreeMap<String, String>,
) -> Option<BTreeMap<String, String>> {
    use hiero_core::color_schemes::{DIAGRAM_COLOR_SCHEMES, scheme_of};
    let menu_id = egui::Id::unique("hiero-app.color-scheme-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let current = scheme_of(colors);
    let name = current.map_or("Custom", |s| s.name);
    let dots = shown_keys(ui, colors);
    let ring = ui.visuals().panel_fill;
    let button = quiet_button(
        ui,
        egui::vec2(SCHEME_WIDTH, BUTTON.y),
        &format!("Color scheme: {name}. Choose another"),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - SCHEME_WIDTH / 2.0 + DROPDOWN_PADDING;
            TOOLBAR_DOTS.paint(p, egui::pos2(left, c.y), &dots, ring);
            chevron(
                p,
                egui::pos2(left + DOTS_WIDTH + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text(format!("Color scheme: {name}"));
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            // As wide as the prototype's 17rem, so long names wrap less.
            ui.set_min_width(272.0);
            hiero_editor::widgets::menu_heading(ui, "Color scheme");
            let ring = ui.visuals().window_fill;
            for scheme in &DIAGRAM_COLOR_SCHEMES {
                let is_current = current.is_some_and(|c| c.id == scheme.id);
                let button = ui.button(menu_text(ui, is_current, scheme.name));
                let keys: Vec<Color32> = scheme
                    .key_colors()
                    .iter()
                    .map(|c| shown_color(ui, c))
                    .collect();
                let left = button.rect.right() - DROPDOWN_PADDING - DOTS_WIDTH;
                let at = egui::pos2(left, button.rect.center().y);
                TOOLBAR_DOTS.paint(ui.painter(), at, &keys, ring);
                if button.clicked() && !is_current {
                    chosen = Some(scheme.colors());
                }
            }
        });
    chosen
}

/// The Scheme dropdown above a conceptual diagram's colours: the scheme they are, or Custom
/// once one has been changed by hand, with their four key colours, dropping down the schemes,
/// each with its name and key colours. Picking one sets every colour to it.
pub fn scheme_picker(ui: &mut Ui, colors: &mut BTreeMap<String, String>) {
    use hiero_core::color_schemes::{DIAGRAM_COLOR_SCHEMES, colors_with, scheme_of};
    let all = colors_with(colors);
    let current = scheme_of(&all);
    let dots = shown_keys(ui, &all);
    ui.label(RichText::new("Scheme").strong());
    let mut picked = None;
    let combo = ui.horizontal(|ui| {
        let response = egui::ComboBox::from_id_salt("color-scheme")
            .width(240.0)
            .selected_text(current.map_or("Custom", |s| s.name))
            .show_ui(ui, |ui| {
                for scheme in &DIAGRAM_COLOR_SCHEMES {
                    let chosen = current.is_some_and(|c| c.id == scheme.id);
                    let (rect, row) =
                        ui.allocate_exact_size(egui::vec2(240.0, 30.0), egui::Sense::click());
                    row.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::RadioButton,
                            true,
                            chosen,
                            scheme.name,
                        )
                    });
                    let visuals = ui.visuals();
                    if row.hovered() || row.has_focus() {
                        ui.painter()
                            .rect_filled(rect, 4, visuals.widgets.hovered.weak_bg_fill);
                    }
                    if chosen {
                        ui.painter().rect_stroke(
                            rect.shrink(1.0),
                            4,
                            egui::Stroke::new(2.0, visuals.text_color()),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        egui::pos2(rect.left() + 10.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        scheme.name,
                        egui::TextStyle::Body.resolve(ui.style()),
                        visuals.text_color(),
                    );
                    let keys = scheme.key_colors().map(|c| shown_color(ui, c));
                    let ring = ui.visuals().extreme_bg_color;
                    let at = egui::pos2(rect.right() - 60.0, rect.center().y);
                    SETTINGS_DOTS.paint(ui.painter(), at, &keys, ring);
                    if row.clicked() {
                        picked = Some(scheme);
                    }
                }
            });
        // The colours in use, beside the name.
        let rect = response.response.rect;
        let (space, _) =
            ui.allocate_exact_size(egui::vec2(56.0, rect.height()), egui::Sense::hover());
        let ring = ui.visuals().extreme_bg_color;
        let at = egui::pos2(space.left(), rect.center().y);
        SETTINGS_DOTS.paint(ui.painter(), at, &dots, ring);
        response.response
    });
    combo.inner.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::ComboBox,
            true,
            format!("Scheme: {}", current.map_or("Custom", |s| s.name)),
        )
    });
    if let Some(scheme) = picked {
        *colors = scheme.colors();
    }
}
