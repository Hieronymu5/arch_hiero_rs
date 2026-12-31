//! The diagram's own look, on the toolbar while nothing is selected.

use std::collections::BTreeMap;

use egui::{Color32, Ui};
use hiero_core::model::LineWeight;
use hiero_editor::theme::palette;

use super::icons::ICON;
use super::schemes::{SCHEME_WIDTH, scheme_menu};
use super::{
    BUTTON, DIVIDER_MARGIN, DROPDOWN_GAP, DROPDOWN_PADDING, GAP, GROUP_GAP, divider, menu_text,
};
use crate::ui_controls::{CHEVRON, chevron, quiet_button};

/// The diagram's own look, offered while editing with nothing selected: its line thickness,
/// and a conceptual diagram's colours, every one by key, to switch between its schemes.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramLook {
    pub line_weight: LineWeight,
    pub colors: Option<BTreeMap<String, String>>,
    /// Whether an ArchiMate diagram shows its elements' domain letters; None for another type.
    pub domain_letters: Option<bool>,
    /// Whether a conceptual diagram shows its entities' attributes, while one has any; None
    /// otherwise.
    pub entity_attributes: Option<bool>,
}

/// A change to the diagram's look from the toolbar.
#[derive(Debug, Clone, PartialEq)]
pub enum Restyle {
    LineWeight(LineWeight),
    /// Every colour, as a scheme sets them.
    Colors(BTreeMap<String, String>),
    /// An ArchiMate diagram's domain letters shown or hidden.
    DomainLetters(bool),
    /// A conceptual diagram's entities' attributes shown or hidden: for the diagram while it's
    /// edited, and only for now while it's viewed.
    EntityAttributes(bool),
}

const WEIGHT_WIDTH: f32 = 2.0 * DROPDOWN_PADDING + ICON + DROPDOWN_GAP + CHEVRON;

/// How wide the controls for `look` are, with the divider after them.
pub fn look_width(look: &DiagramLook) -> f32 {
    let scheme = if look.colors.is_some() {
        SCHEME_WIDTH + GROUP_GAP + GAP
    } else {
        0.0
    };
    let letters = if look.domain_letters.is_some() {
        BUTTON.x + GROUP_GAP + GAP
    } else {
        0.0
    };
    let attributes = if look.entity_attributes.is_some() {
        BUTTON.x + GROUP_GAP + GAP
    } else {
        0.0
    };
    scheme
        + letters
        + attributes
        + WEIGHT_WIDTH
        + GROUP_GAP
        + GAP
        + 1.0
        + 2.0 * DIVIDER_MARGIN
        + GAP
}

/// Shows the controls for `look`, a conceptual diagram's colour scheme, then the line
/// thickness, with a divider after them, returning what was chosen.
pub fn show_look(ui: &mut Ui, look: &DiagramLook) -> Option<Restyle> {
    let mut chosen = None;
    if let Some(colors) = &look.colors {
        if let Some(scheme) = scheme_menu(ui, colors) {
            chosen = Some(Restyle::Colors(scheme));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(shown) = look.domain_letters {
        let button = quiet_button(
            ui,
            BUTTON,
            "Domain Letters",
            true,
            Some(shown),
            |p, c, col| {
                // A letter in a box's corner, as on an element.
                let r = egui::Rect::from_center_size(c, egui::vec2(16.0, 13.0));
                p.rect_stroke(
                    r,
                    1.0,
                    egui::Stroke::new(1.2, col),
                    egui::StrokeKind::Middle,
                );
                p.text(
                    r.left_top() + egui::vec2(2.0, 0.5),
                    egui::Align2::LEFT_TOP,
                    "B",
                    egui::FontId::proportional(8.5),
                    col,
                );
            },
        );
        if button
            .on_hover_text("Domain Letters: M, S, C, B, A, T, I in elements' corners")
            .clicked()
        {
            chosen = Some(Restyle::DomainLetters(!shown));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(shown) = look.entity_attributes {
        if let Some(restyle) = entity_attributes_button(ui, shown) {
            chosen = Some(restyle);
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(weight) = line_weight_menu(ui, look.line_weight) {
        chosen = Some(Restyle::LineWeight(weight));
    }
    ui.add_space(GROUP_GAP);
    divider(ui);
    chosen
}

/// Three lines, thin to thick, down the icon.
fn line_weight_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let scale = ICON / 20.0;
    for (y, width) in [(5.0, 1.0), (10.0, 2.0), (15.0, 3.0)] {
        let at = |x: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
        painter.line_segment([at(3.0), at(17.0)], egui::Stroke::new(width * scale, color));
    }
}

/// The line thickness dropdown: its icon and a chevron, listing Thin, Medium, and Thick, each
/// with a line that thick.
fn line_weight_menu(ui: &mut Ui, current: LineWeight) -> Option<LineWeight> {
    let menu_id = egui::Id::unique("hiero-app.line-weight-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let button = quiet_button(
        ui,
        egui::vec2(WEIGHT_WIDTH, BUTTON.y),
        &format!("Line thickness: {}. Choose another", current.label()),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - WEIGHT_WIDTH / 2.0 + DROPDOWN_PADDING;
            line_weight_icon(p, egui::pos2(left + ICON / 2.0, c.y), col);
            chevron(
                p,
                egui::pos2(left + ICON + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text(format!("Line thickness: {}", current.label()));
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            ui.set_min_width(152.0);
            hiero_editor::widgets::menu_heading(ui, "Line thickness");
            for weight in LineWeight::ALL {
                let is_current = weight == current;
                let text = menu_text(ui, is_current, &format!("       {}", weight.label()));
                let button = ui.button(text);
                // A line that thick over the room left for it, after the tick.
                let color = if is_current {
                    palette(ui).accent
                } else {
                    ui.visuals().text_color()
                };
                let y = button.rect.center().y;
                let left = button.rect.left() + 22.0;
                #[expect(clippy::cast_possible_truncation, reason = "1 to 2 points")]
                let width = weight.width() as f32;
                ui.painter().line_segment(
                    [egui::pos2(left, y), egui::pos2(left + 16.0, y)],
                    egui::Stroke::new(width, color),
                );
                if button.clicked() && !is_current {
                    chosen = Some(weight);
                }
            }
        });
    chosen
}

/// The Entity Attributes button, shaded while they're shown: a box with a line under its
/// name and two rows, as an entity showing them. Returns the change when it's clicked.
pub fn entity_attributes_button(ui: &mut Ui, shown: bool) -> Option<Restyle> {
    let button = quiet_button(
        ui,
        BUTTON,
        "Entity Attributes",
        true,
        Some(shown),
        |p, c, col| {
            // The prototype's 20 × 20 icon, at 18 points.
            let at = |x: f32, y: f32| c + egui::vec2((x - 10.0) * 0.9, (y - 10.0) * 0.9);
            let outline = egui::Rect::from_min_max(at(2.5, 3.0), at(17.5, 17.0));
            p.rect_stroke(
                outline,
                1.8,
                egui::Stroke::new(1.4, col),
                egui::StrokeKind::Middle,
            );
            let thin = egui::Stroke::new(1.2, col);
            p.line_segment([at(2.5, 7.5), at(17.5, 7.5)], thin);
            p.line_segment([at(5.5, 10.75), at(14.5, 10.75)], thin);
            p.line_segment([at(5.5, 13.75), at(12.0, 13.75)], thin);
        },
    );
    button
        .on_hover_text("Entity Attributes: show or hide the attributes inside entities")
        .clicked()
        .then_some(Restyle::EntityAttributes(!shown))
}
