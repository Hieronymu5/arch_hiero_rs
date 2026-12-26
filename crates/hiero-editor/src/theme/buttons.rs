//! The key-like buttons: a page's, a list row's, and those showing an icon.

use egui::{Color32, Ui};
use hiero_core::text::Weight;

use super::palette;

/// The font size of page buttons' labels.
pub const PAGE_BUTTON_FONT_SIZE: f32 = 12.5;

/// A page action: a key-like [`outlined_button`], filled with the accent when it's the main
/// action.
pub fn page_button(ui: &mut Ui, text: &str, main: bool) -> egui::Response {
    accent_button(ui, text, main, PAGE_BUTTON_PADDING, PAGE_BUTTON_FONT_SIZE)
}

/// The padding around a page button's label.
const PAGE_BUTTON_PADDING: egui::Vec2 = egui::vec2(12.0, 5.0);

/// How tall a [`page_button`] is, for something beside it to match, such as the diagram list's
/// status.
pub fn page_button_height(ui: &Ui) -> f32 {
    let font = crate::fonts::font_id(PAGE_BUTTON_FONT_SIZE, Weight::Regular);
    let text = ui.fonts_mut(|f| f.row_height(&font));
    (text + 2.0 * PAGE_BUTTON_PADDING.y + BUTTON_FRAME).max(ui.spacing().interact_size.y)
}

/// A destructive page action, such as Delete: like a secondary [`page_button`] but with text in
/// the error colour.
pub fn danger_button(ui: &mut Ui, text: &str) -> egui::Response {
    let color = palette(ui).error;
    outlined_button(
        ui,
        text,
        color,
        false,
        egui::vec2(12.0, 5.0),
        PAGE_BUTTON_FONT_SIZE,
    )
}

/// A secondary button in a row of the list, at the padding of egui's buttons and smaller text.
pub fn row_button(ui: &mut Ui, text: &str) -> egui::Response {
    let padding = ui.spacing().button_padding;
    accent_button(ui, text, false, padding, 12.0)
}

/// An accent button with the given padding and font size.
pub fn accent_button(
    ui: &mut Ui,
    text: &str,
    main: bool,
    padding: egui::Vec2,
    font_size: f32,
) -> egui::Response {
    let accent = palette(ui).accent;
    outlined_button(ui, text, accent, main, padding, font_size)
}

/// A secondary page button showing only `icon`, `width` wide, named `name` for screen readers
/// and in its tooltip.
pub fn icon_button(ui: &mut Ui, icon: ButtonIcon, name: &str, width: f32) -> egui::Response {
    let accent = palette(ui).accent;
    // The button's sides and edge come on top of its padding, so it's `width` wide in all.
    let padding = egui::vec2(((width - BUTTON_ICON - BUTTON_FRAME) / 2.0).max(4.0), 5.0);
    outlined_button_with(
        ui,
        "",
        name,
        Some(icon),
        accent,
        false,
        padding,
        PAGE_BUTTON_FONT_SIZE,
    )
    .on_hover_text(name)
}

/// The size of a button's icon, and the gap before it.
pub(super) const BUTTON_ICON: f32 = 16.0;
const BUTTON_ICON_GAP: f32 = 6.0;

/// How thick a button's edge along its bottom and right is, under its face, when it isn't
/// pressed, and how thick its other sides are.
const BUTTON_EDGE: f32 = 2.0;
const BUTTON_SIDE: f32 = 1.5;

/// How much a button's sides and edge add to its padding, each way.
const BUTTON_FRAME: f32 = BUTTON_SIDE + BUTTON_EDGE - 2.0;

/// How round a button's corners are.
const BUTTON_RADIUS: u8 = 12;

/// A button drawn like a key: its rounded face sits on an edge along its bottom and right in a
/// darker shade, which thins as the face moves down and right while it's pressed. The main action's face is filled with `accent`;
/// another's is raised off the page, with text in `accent`. It's painted here rather than by
/// egui's button to draw the edge and the face's top highlight.
fn outlined_button(
    ui: &mut Ui,
    text: &str,
    accent: Color32,
    main: bool,
    padding: egui::Vec2,
    font_size: f32,
) -> egui::Response {
    outlined_button_with(ui, text, text, None, accent, main, padding, font_size)
}

/// An icon painted after a button's text, around the point given.
pub type ButtonIcon = fn(&egui::Painter, egui::Pos2, Color32);

/// An [`outlined_button`] named `name` for screen readers, with `icon` after its text.
#[expect(clippy::too_many_arguments, reason = "the button's look, in one place")]
fn outlined_button_with(
    ui: &mut Ui,
    text: &str,
    name: &str,
    icon: Option<ButtonIcon>,
    accent: Color32,
    main: bool,
    padding: egui::Vec2,
    font_size: f32,
) -> egui::Response {
    let colors = palette(ui);
    let font = crate::fonts::font_id(font_size, Weight::Regular);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    // With no text, the icon alone, with no gap before it.
    let gap = if text.is_empty() {
        0.0
    } else {
        BUTTON_ICON_GAP
    };
    let icon_width = if icon.is_some() {
        gap + BUTTON_ICON
    } else {
        0.0
    };
    let content = egui::vec2(galley.size().x + icon_width, galley.size().y);
    let size = (content + 2.0 * padding + egui::Vec2::splat(BUTTON_FRAME))
        .max(egui::vec2(0.0, ui.spacing().interact_size.y));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let look = button_colors(ui, accent, main, hovered);
    let face = paint_key(ui, rect, &look, pressed);
    let painter = ui.painter();
    let text_pos = face.center() - content / 2.0;
    if let Some(icon) = icon {
        let center = egui::pos2(
            text_pos.x + galley.size().x + gap + BUTTON_ICON / 2.0,
            face.center().y,
        );
        icon(painter, center, look.text);
    }
    painter.galley(text_pos, galley, look.text);
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            BUTTON_RADIUS + 2,
            egui::Stroke::new(2.0, colors.accent),
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// What a button's face, sides, bottom edge, text, and the light line along its top are painted
/// in.
struct ButtonColors {
    face: Color32,
    side: Color32,
    bottom: Color32,
    text: Color32,
    highlight: Color32,
}

/// The colours of a button in `accent`, the `main` action's or another's, `hovered` or not.
fn button_colors(ui: &Ui, accent: Color32, main: bool, hovered: bool) -> ButtonColors {
    let colors = palette(ui);
    let dark = ui.visuals().dark_mode;
    let shade = |color: Color32, t: f32| color.lerp_to_gamma(Color32::BLACK, t);
    // The face, its top and side border, its bottom edge, its text, and its top highlight. The
    // main action lightens on hover; another's face tints and its border darkens.
    let (face, side, bottom, text, highlight) = if main {
        let face = if hovered {
            accent.lerp_to_gamma(Color32::WHITE, 0.06)
        } else {
            accent
        };
        let highlight = Color32::from_white_alpha(if dark { 77 } else { 71 });
        // Brighter in the dark theme, where the darker shades are lost against the page.
        let (side, bottom) = if dark { (0.08, 0.22) } else { (0.28, 0.42) };
        (
            face,
            shade(accent, side),
            shade(accent, bottom),
            colors.on_accent,
            highlight,
        )
    } else {
        let (side, bottom) = if dark {
            let lighten = if hovered { 0.30 } else { 0.12 };
            (
                colors.input_border.lerp_to_gamma(Color32::WHITE, lighten),
                colors.input_border,
            )
        } else {
            let side = if hovered {
                colors.input_border
            } else {
                colors
                    .input_border
                    .lerp_to_gamma(ui.visuals().panel_fill, 0.35)
            };
            (side, shade(colors.input_border, 0.10))
        };
        let highlight = Color32::from_white_alpha(if dark { 23 } else { 255 });
        if hovered && accent == colors.accent {
            // Under the pointer its face tints, its text strengthens, and its border takes the
            // accent's hover shade, darker in the light theme and lighter in the dark, so the
            // hover reads clearly.
            let accent_hover = if dark {
                accent.lerp_to_gamma(Color32::WHITE, 0.5)
            } else {
                shade(accent, 0.33)
            };
            let (tint, side, bottom) = if dark {
                (
                    0.20,
                    accent_hover.lerp_to_gamma(Color32::WHITE, 0.15),
                    accent,
                )
            } else {
                (0.16, accent_hover, shade(accent_hover, 0.20))
            };
            (
                colors.raised.lerp_to_gamma(accent, tint),
                side,
                bottom,
                colors.text,
                highlight,
            )
        } else {
            (colors.raised, side, bottom, accent, highlight)
        }
    };
    ButtonColors {
        face,
        side,
        bottom,
        text,
        highlight,
    }
}

/// Paints a button's edge and its face on it, in `rect`. Returns where the face is.
fn paint_key(ui: &Ui, rect: egui::Rect, look: &ButtonColors, pressed: bool) -> egui::Rect {
    let dark = ui.visuals().dark_mode;
    // Pressing moves the face down and right onto a thinner edge, keeping the button's bottom
    // and right in place.
    let edge = if pressed { BUTTON_SIDE } else { BUTTON_EDGE };
    let key = egui::Rect::from_min_max(rect.min + egui::Vec2::splat(BUTTON_EDGE - edge), rect.max);
    let radius = BUTTON_RADIUS;
    let painter = ui.painter();
    painter.rect_filled(key, radius, look.bottom);
    painter.rect_filled(
        egui::Rect::from_min_max(key.min, key.max - egui::Vec2::splat(edge)),
        radius,
        look.side,
    );
    let face_rect = egui::Rect::from_min_max(
        key.min + egui::Vec2::splat(BUTTON_SIDE),
        key.max - egui::Vec2::splat(edge),
    );
    painter.rect_filled(face_rect, radius - 2, look.face);
    // A light line along the face's top, or a shadow while it's pressed in.
    let inset = f32::from(radius);
    let top = face_rect.top() + 0.5;
    let line = if pressed {
        Color32::from_black_alpha(if dark { 71 } else { 46 })
    } else {
        look.highlight
    };
    painter.line_segment(
        [
            egui::pos2(face_rect.left() + inset, top),
            egui::pos2(face_rect.right() - inset, top),
        ],
        egui::Stroke::new(1.0, line),
    );
    face_rect
}
