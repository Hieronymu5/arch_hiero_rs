//! The toolbar's formatting controls, shown while editing for what's selected, before the
//! downloads: an element's text alignment, font size, and colour, as its type offers them, and
//! an arrow's line style, with its type's dropdowns and toggles. Each is used at once, as one
//! undo step.

use egui::{Color32, RichText, Ui};
use hiero_core::arrow_path::Routing;
use hiero_editor::DiagramEditor;
use hiero_editor::formatting::{
    ColorChoice, Format, Formatting, LayerOrder, OrderChoices, TextAlign, VerticalAlign,
};
use hiero_editor::theme::palette;
use hiero_editor::widgets::shown_color;

use crate::ui_controls::{CHEVRON, chevron, quiet_button};

mod arrows;
mod icons;
mod look;
mod schemes;

use arrows::{ARROW_MENU_WIDTH, PAYLOAD_WIDTH, arrow_menu, payload_menu};
use icons::{
    align_icon, lines, order_icon, overlay_icon, routing_icon, symbol_icon, vertical_align_icon,
};
pub use look::{DiagramLook, Restyle, entity_attributes_button, look_width, show_look};
pub use schemes::scheme_picker;

/// The size of an icon button, and of the dropdowns' height.
const BUTTON: egui::Vec2 = egui::vec2(28.0, 24.0);
/// The gap between a group's buttons, and between groups, as the prototype's 0.125rem and
/// 0.375rem.
const GAP: f32 = 2.0;
const GROUP_GAP: f32 = 6.0;
/// The room either side of a dropdown's contents, and between them.
const DROPDOWN_PADDING: f32 = 6.0;
const DROPDOWN_GAP: f32 = 4.0;
/// The font size dropdown's text size, and a colour swatch's size.
const FONT: f32 = 13.0;
const SWATCH: f32 = 14.0;
/// The divider after the controls: its margins either side.
const DIVIDER_MARGIN: f32 = 2.0;

/// What the font size dropdown shows, such as "16 px".
fn size_text(size: u32) -> String {
    format!("{size} px")
}

fn font_size_width(ui: &Ui, size: u32) -> f32 {
    let text = ui
        .painter()
        .layout_no_wrap(
            size_text(size),
            egui::FontId::proportional(FONT),
            Color32::PLACEHOLDER,
        )
        .size()
        .x;
    2.0 * DROPDOWN_PADDING + text + DROPDOWN_GAP + CHEVRON
}

const COLOR_WIDTH: f32 = 2.0 * DROPDOWN_PADDING + SWATCH + DROPDOWN_GAP + CHEVRON;

/// How wide the controls for `formatting` are, with the divider after them; nothing when
/// there are none.
pub fn width(ui: &Ui, formatting: &Formatting) -> f32 {
    if formatting.is_empty() {
        return 0.0;
    }
    let element = &formatting.element;
    let three = 3.0 * BUTTON.x + 2.0 * GAP;
    let groups = [
        element.align.map(|_| three),
        element.vertical_align.map(|_| 2.0 * BUTTON.x + GAP),
        formatting.routing.map(|_| three),
        element
            .font_size
            .as_ref()
            .map(|(size, _)| font_size_width(ui, *size)),
        element.color.as_ref().map(|_| COLOR_WIDTH),
        element.symbol.map(|_| BUTTON.x),
        element.overlay.map(|_| BUTTON.x),
        element.order.map(|_| 2.0 * BUTTON.x + GAP),
        formatting.arrow.bidirectional.map(|_| BUTTON.x),
        formatting.arrow.payload.map(|_| PAYLOAD_WIDTH),
    ];
    let shown: Vec<f32> = groups
        .into_iter()
        .flatten()
        .chain(formatting.arrow.menus.iter().map(|_| ARROW_MENU_WIDTH))
        .collect();
    // Each group, a gap after each (item spacing), the divider and its margins.
    shown.iter().sum::<f32>()
        + shown.len() as f32 * (GROUP_GAP + GAP)
        + 1.0
        + 2.0 * DIVIDER_MARGIN
        + GAP
}

/// Shows the controls for `formatting`, with a divider after them, using any clicked on
/// `editor`.
pub fn show(ui: &mut Ui, editor: &mut dyn DiagramEditor, formatting: &Formatting) {
    if formatting.is_empty() {
        return;
    }
    let mut used = None;
    let element = &formatting.element;
    if let Some(current) = element.align {
        for align in TextAlign::ALL {
            let button = quiet_button(
                ui,
                BUTTON,
                align.label(),
                true,
                Some(align == current),
                |p, c, col| align_icon(p, c, col, align),
            );
            if button.on_hover_text(align.label()).clicked() {
                used = Some(Format::Align(align));
            }
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(current) = element.vertical_align {
        for align in VerticalAlign::ALL {
            let button = quiet_button(
                ui,
                BUTTON,
                align.label(),
                true,
                Some(align == current),
                |p, c, col| vertical_align_icon(p, c, col, align),
            );
            if button.on_hover_text(align.label()).clicked() {
                used = Some(Format::VerticalAlign(align));
            }
        }
        ui.add_space(GROUP_GAP);
    }
    // An arrow's own dropdowns and toggles, such as an ArchiMate relationship's kind or a
    // conceptual arrow's payload, before how it runs.
    for menu in &formatting.arrow.menus {
        if let Some(value) = arrow_menu(ui, menu) {
            used = Some(Format::ArrowMenu(menu.id, value));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(on) = formatting.arrow.bidirectional {
        let button = quiet_button(ui, BUTTON, "Bi-directional", true, Some(on), |p, c, col| {
            lines(
                p,
                c,
                col,
                &[
                    &[(4.0, 10.0), (16.0, 10.0)],
                    &[(7.5, 6.5), (4.0, 10.0), (7.5, 13.5)],
                    &[(12.5, 6.5), (16.0, 10.0), (12.5, 13.5)],
                ],
            );
        });
        if button.on_hover_text("Bi-directional").clicked() {
            used = Some(Format::Bidirectional(!on));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(current) = formatting.arrow.payload {
        if let Some(payload) = payload_menu(ui, current) {
            used = Some(Format::Payload(payload));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(current) = formatting.routing {
        for routing in Routing::ALL {
            let name = format!("{} line", routing.label());
            let button = quiet_button(
                ui,
                BUTTON,
                &name,
                true,
                Some(routing == current),
                |p, c, col| routing_icon(p, c, col, routing),
            );
            if button.on_hover_text(routing.label()).clicked() {
                used = Some(Format::Routing(routing));
            }
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some((current, options)) = &element.font_size {
        if let Some(size) = font_size_menu(ui, *current, options) {
            used = Some(Format::FontSize(size));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some((current, options)) = &element.color {
        if let Some(color) = color_menu(ui, current, options) {
            used = Some(Format::Color(color));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some((on, icon)) = element.symbol {
        let button = quiet_button(
            ui,
            BUTTON,
            "Display as symbol",
            true,
            Some(on),
            |p, c, col| symbol_icon(p, c, col, icon),
        );
        if button.on_hover_text("Display as symbol").clicked() {
            used = Some(Format::Symbol(!on));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(on) = element.overlay {
        let button = quiet_button(ui, BUTTON, "Overlay", true, Some(on), overlay_icon);
        if button.on_hover_text("Overlay").clicked() {
            used = Some(Format::Overlay(!on));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(choices) = element.order
        && let Some(order) = order_buttons(ui, choices)
    {
        used = Some(Format::Order(order));
    }
    divider(ui);
    if let Some(format) = used {
        editor.apply_format(&format);
    }
}

/// Send backward and Bring forward, each only while there's something to go past. Returns the
/// one clicked.
fn order_buttons(ui: &mut Ui, choices: OrderChoices) -> Option<LayerOrder> {
    let mut clicked = None;
    for order in LayerOrder::ALL {
        let enabled = choices.allows(order);
        let button = quiet_button(ui, BUTTON, order.label(), enabled, None, |p, c, col| {
            order_icon(p, c, col, order);
        });
        if button.on_hover_text(order.label()).clicked() && enabled {
            clicked = Some(order);
        }
    }
    ui.add_space(GROUP_GAP);
    clicked
}

/// A divider between a group of controls and the downloads.
fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(1.0 + 2.0 * DIVIDER_MARGIN, BUTTON.y),
        egui::Sense::hover(),
    );
    ui.painter().vline(
        rect.center().x,
        egui::Rangef::new(rect.center().y - 10.0, rect.center().y + 10.0),
        egui::Stroke::new(1.0, palette(ui).border),
    );
}

/// The font size dropdown: the size and a chevron, listing the sizes to choose from.
fn font_size_menu(ui: &mut Ui, current: u32, options: &[(u32, String)]) -> Option<u32> {
    let menu_id = egui::Id::unique("hiero-app.font-size-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let width = font_size_width(ui, current);
    let text = size_text(current);
    let button = quiet_button(
        ui,
        egui::vec2(width, BUTTON.y),
        &format!("Font size: {current} px. Choose another"),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - width / 2.0 + DROPDOWN_PADDING;
            let shown = p.text(
                egui::pos2(left, c.y),
                egui::Align2::LEFT_CENTER,
                &text,
                egui::FontId::proportional(FONT),
                col,
            );
            chevron(
                p,
                egui::pos2(shown.right() + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text("Font size");
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            hiero_editor::widgets::menu_heading(ui, "Font size");
            for (size, label) in options {
                if ui.button(menu_text(ui, *size == current, label)).clicked() {
                    chosen = Some(*size);
                }
            }
        });
    chosen.filter(|size| *size != current)
}

/// The colour dropdown: a swatch of the current colour and a chevron, listing the colours to
/// choose from, each with its swatch.
fn color_menu(ui: &mut Ui, current: &str, options: &[ColorChoice]) -> Option<String> {
    let menu_id = egui::Id::unique("hiero-app.color-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let active = options
        .iter()
        .find(|o| o.value == current)
        .or(options.first())?;
    let (fill, border) = (
        shown_color(ui, &active.fill),
        shown_color(ui, &active.border),
    );
    let button = quiet_button(
        ui,
        egui::vec2(COLOR_WIDTH, BUTTON.y),
        &format!("Color: {}. Choose another", active.label),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - COLOR_WIDTH / 2.0 + DROPDOWN_PADDING;
            let swatch = egui::Rect::from_min_size(
                egui::pos2(left, c.y - SWATCH / 2.0),
                egui::Vec2::splat(SWATCH),
            );
            p.rect(
                swatch,
                4,
                fill,
                egui::Stroke::new(1.5, border),
                egui::StrokeKind::Inside,
            );
            chevron(
                p,
                egui::pos2(swatch.right() + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text("Color");
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            hiero_editor::widgets::menu_heading(ui, "Color");
            for option in options {
                let is_current = option.value == active.value;
                let clicked = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let button = ui.button(menu_text(
                            ui,
                            is_current,
                            &format!("      {}", option.label),
                        ));
                        // The swatch over the room left for it, after the tick.
                        let at = button.rect.left_center() + egui::vec2(30.0, 0.0);
                        let swatch = egui::Rect::from_center_size(at, egui::Vec2::splat(SWATCH));
                        ui.painter().rect(
                            swatch,
                            4,
                            shown_color(ui, &option.fill),
                            egui::Stroke::new(1.5, shown_color(ui, &option.border)),
                            egui::StrokeKind::Inside,
                        );
                        button.clicked()
                    })
                    .inner;
                if clicked {
                    chosen = Some(option.value.clone());
                }
            }
        });
    chosen.filter(|c| c != current)
}

/// A menu item's text: ticked and in the accent when it's the current one.
fn menu_text(ui: &Ui, current: bool, label: &str) -> RichText {
    let text = RichText::new(format!("{}  {label}", if current { "✓" } else { "   " }));
    if current {
        text.color(palette(ui).accent).strong()
    } else {
        text
    }
}
