//! The menus for a selected arrow: its kind, and what it carries.

use egui::{Color32, Ui};
use hiero_core::model::ArrowPayload;
use hiero_editor::formatting::ArrowMenu;
use hiero_editor::theme::palette;
use hiero_editor::widgets::PreviewGroup;

use super::icons::ICON;
use super::{BUTTON, DROPDOWN_GAP, DROPDOWN_PADDING, menu_text};
use crate::ui_controls::{CHEVRON, chevron, quiet_button};

/// An arrow dropdown's preview: its line shorter than the menu's, at the prototype's scale,
/// with its ends' shapes kept their size, so the button is narrow.
const ARROW_LENGTH: f64 = 28.0;

const ARROW_ZOOM: f32 = 36.0 / 44.0;

#[expect(clippy::cast_possible_truncation, reason = "28 units")]
const ARROW_PREVIEW: f32 = ARROW_LENGTH as f32 * ARROW_ZOOM;

pub(super) const ARROW_MENU_WIDTH: f32 =
    2.0 * DROPDOWN_PADDING + ARROW_PREVIEW + DROPDOWN_GAP + CHEVRON;

/// An arrow's dropdown, such as an ArchiMate relationship's kind: the arrow as it's drawn and
/// a chevron, listing the choices, each drawn small, under their headings. Returns the value
/// of the one chosen.
pub(super) fn arrow_menu(ui: &mut Ui, menu: &ArrowMenu) -> Option<String> {
    let menu_id = egui::Id::unique("hiero-app.arrow-menu").with(menu.id);
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let current = menu
        .options
        .iter()
        .find(|o| o.value == menu.value)
        .map_or(menu.value.as_str(), |o| o.label.as_str());
    let title = format!("{}: {current}", menu.title);
    let button = quiet_button(
        ui,
        egui::vec2(ARROW_MENU_WIDTH, BUTTON.y),
        &format!("{title}. Choose another"),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - ARROW_MENU_WIDTH / 2.0 + DROPDOWN_PADDING;
            hiero_editor::paint::paint_line_preview(
                p,
                egui::pos2(left, c.y),
                ARROW_ZOOM,
                ARROW_LENGTH,
                &menu.preview,
                col,
            );
            chevron(
                p,
                egui::pos2(left + ARROW_PREVIEW + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text(&title);
    // The choices under their headings, in order.
    let mut groups: Vec<PreviewGroup<'_, String>> = Vec::new();
    for option in &menu.options {
        let entry = (
            option.value.clone(),
            option.label.clone(),
            option.preview.clone(),
        );
        match groups.last_mut() {
            Some((group, entries)) if *group == option.group => entries.push(entry),
            _ => groups.push((option.group, vec![entry])),
        }
    }
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_START)
        .show(|ui| {
            if groups.len() == 1 {
                hiero_editor::widgets::menu_heading(ui, &menu.title);
            }
            // At least as wide as the prototype's 14rem.
            chosen = hiero_editor::widgets::preview_options(ui, &menu.value, &groups, 224.0);
        });
    chosen
}

pub(super) const PAYLOAD_WIDTH: f32 = 2.0 * DROPDOWN_PADDING + ICON + DROPDOWN_GAP + CHEVRON;

/// A payload's icon on the prototype's 20-unit grid, `size` across, its top left at
/// `top_left`: an envelope, a page with its corner folded, or, for none, a paperclip on the
/// button and a crossed-out circle in the menu.
fn payload_icon(
    painter: &egui::Painter,
    top_left: egui::Pos2,
    size: f32,
    color: Color32,
    payload: ArrowPayload,
    in_menu: bool,
) {
    use hiero_core::geometry::{Point, Rect};
    use hiero_core::scene::{Node, Paint};
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let paint = Paint::stroke(format!("#{r:02x}{g:02x}{b:02x}"), 1.6);
    let path = |d: &str| Node::Path {
        d: d.to_owned(),
        paint: paint.clone(),
    };
    let nodes = match payload {
        ArrowPayload::Email => vec![
            Node::Rect {
                rect: Rect::new(2.5, 4.5, 15.0, 11.0),
                rx: 1.5,
                paint: paint.clone(),
            },
            path("M3 5.5 L10 10.75 L17 5.5"),
        ],
        ArrowPayload::File => vec![
            path("M5 2.5 H11.5 L15.5 6.5 V17.5 H5 Z"),
            path("M11.5 2.5 V6.5 H15.5"),
        ],
        ArrowPayload::None if in_menu => vec![
            Node::Circle {
                center: Point::new(10.0, 10.0),
                r: 6.5,
                paint: paint.clone(),
            },
            path("M5.5 14.5 L14.5 5.5"),
        ],
        ArrowPayload::None => vec![path(
            "M13.5 6.2 L7.8 11.9 A1.8 1.8 0 0 0 10.35 14.45 L16.45 8.35 \
             A3.2 3.2 0 0 0 11.95 3.85 L5.65 10.15 A4.6 4.6 0 0 0 12.15 16.65 L17.55 11.25",
        )],
    };
    hiero_editor::paint::paint_icon(painter, top_left, size / 20.0, &nodes);
}

/// The payload dropdown: what the arrow carries, shaded when it carries something, and a
/// chevron, listing None, E-mail, and File, each with its icon. The one chosen, if it's
/// another.
pub(super) fn payload_menu(ui: &mut Ui, current: ArrowPayload) -> Option<ArrowPayload> {
    let menu_id = egui::Id::unique("hiero-app.payload-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let title = format!("Payload: {}", current.label());
    let button = quiet_button(
        ui,
        egui::vec2(PAYLOAD_WIDTH, BUTTON.y),
        &format!("{title}. Choose another"),
        true,
        Some(open || !current.is_none()),
        |p, c, col| {
            let left = c.x - PAYLOAD_WIDTH / 2.0 + DROPDOWN_PADDING;
            payload_icon(
                p,
                egui::pos2(left, c.y - ICON / 2.0),
                ICON,
                col,
                current,
                false,
            );
            chevron(
                p,
                egui::pos2(left + ICON + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text(&title);
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_START)
        .show(|ui| {
            ui.set_min_width(152.0);
            hiero_editor::widgets::menu_heading(ui, "Payload");
            for payload in ArrowPayload::ALL {
                let is_current = payload == current;
                let text = menu_text(ui, is_current, &format!("      {}", payload.label()));
                let button = ui.button(text);
                // Its icon over the room left for it, after the tick.
                let color = if is_current {
                    palette(ui).accent
                } else {
                    ui.visuals().text_color()
                };
                let top_left = egui::pos2(button.rect.left() + 22.0, button.rect.center().y - 8.0);
                payload_icon(ui.painter(), top_left, 16.0, color, payload, true);
                if button.clicked() && !is_current {
                    chosen = Some(payload);
                }
            }
        });
    chosen
}
