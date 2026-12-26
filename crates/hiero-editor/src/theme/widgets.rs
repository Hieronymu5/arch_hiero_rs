//! Styled buttons, tabs, form fields, and icons built on the editor theme palette.

use egui::{Color32, Ui};
use hiero_core::text::Weight;

use super::palette;

/// Outlines a form's fields like the prototype's inputs, so they stand out from the page.
pub fn form_style(ui: &mut Ui) {
    let colors = palette(ui);
    let style = ui.style_mut();
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    let visuals = &mut style.visuals;
    visuals.text_edit_bg_color = Some(colors.surface);
    let widgets = &mut visuals.widgets;
    for (state, border) in [
        (&mut widgets.inactive, colors.input_border),
        (&mut widgets.hovered, colors.text),
        (&mut widgets.active, colors.accent),
        (&mut widgets.open, colors.accent),
    ] {
        state.bg_stroke = egui::Stroke::new(1.0, border);
        state.corner_radius = egui::CornerRadius::same(6);
        state.expansion = 0.0;
    }
    widgets.inactive.weak_bg_fill = colors.surface;
    widgets.hovered.weak_bg_fill = colors.surface;
}

/// A form field's label: semibold, with a red `*` when the field is required.
pub fn field_label(ui: &mut Ui, text: &str, required: bool) {
    let colors = palette(ui);
    let mut job = egui::text::LayoutJob::default();
    let font = crate::fonts::font_id(
        egui::TextStyle::Body.resolve(ui.style()).size,
        Weight::SemiBold,
    );
    let format = |color| egui::TextFormat::simple(font.clone(), color);
    job.append(text, 0.0, format(colors.text));
    if required {
        job.append("*", 4.0, format(colors.error));
    }
    ui.label(job);
    // Room under the label, so its descenders, as in "y", stay clear of the field's border.
    ui.add_space(2.0);
}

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
const BUTTON_ICON: f32 = 16.0;
const BUTTON_ICON_GAP: f32 = 6.0;

/// The size of the download icon.
pub const DOWNLOAD_ICON: f32 = BUTTON_ICON;

/// Paints the prototype's 16px download icon, drawn on a 20-unit grid: an arrow down into a tray.
pub fn download_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let scale = DOWNLOAD_ICON / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let stroke = egui::Stroke::new(1.8 * scale, color);
    let path = |points: &[(f32, f32)]| {
        let points = points.iter().map(|&(x, y)| at(x, y)).collect();
        painter.add(egui::Shape::line(points, stroke));
    };
    path(&[(10.0, 3.0), (10.0, 13.0)]);
    path(&[(5.5, 8.5), (10.0, 13.0), (14.5, 8.5)]);
    path(&[(3.5, 14.0), (3.5, 16.5), (16.5, 16.5), (16.5, 14.0)]);
}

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
    let dark = ui.visuals().dark_mode;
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

    let shade = |color: Color32, t: f32| color.lerp_to_gamma(Color32::BLACK, t);
    // The face, its top and side border, its bottom edge, its text, and its top highlight. The
    // main action lightens on hover; another's face tints and its border darkens.
    let (face, side, bottom, text_color, highlight) = if main {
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

    // Pressing moves the face down and right onto a thinner edge, keeping the button's bottom
    // and right in place.
    let edge = if pressed { BUTTON_SIDE } else { BUTTON_EDGE };
    let key = egui::Rect::from_min_max(rect.min + egui::Vec2::splat(BUTTON_EDGE - edge), rect.max);
    let radius = BUTTON_RADIUS;
    let painter = ui.painter();
    painter.rect_filled(key, radius, bottom);
    painter.rect_filled(
        egui::Rect::from_min_max(key.min, key.max - egui::Vec2::splat(edge)),
        radius,
        side,
    );
    let face_rect = egui::Rect::from_min_max(
        key.min + egui::Vec2::splat(BUTTON_SIDE),
        key.max - egui::Vec2::splat(edge),
    );
    painter.rect_filled(face_rect, radius - 2, face);
    // A light line along the face's top, or a shadow while it's pressed in.
    let inset = f32::from(radius);
    let top = face_rect.top() + 0.5;
    let line = if pressed {
        Color32::from_black_alpha(if dark { 71 } else { 46 })
    } else {
        highlight
    };
    painter.line_segment(
        [
            egui::pos2(face_rect.left() + inset, top),
            egui::pos2(face_rect.right() - inset, top),
        ],
        egui::Stroke::new(1.0, line),
    );
    let text_pos = face_rect.center() - content / 2.0;
    if let Some(icon) = icon {
        let center = egui::pos2(
            text_pos.x + galley.size().x + gap + BUTTON_ICON / 2.0,
            face_rect.center().y,
        );
        icon(painter, center, text_color);
    }
    painter.galley(text_pos, galley, text_color);
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            radius + 2,
            egui::Stroke::new(2.0, colors.accent),
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// A palette element button, `height` tall and as wide as `ui`, its name on the left: outlined, tinted with the
/// accent and outlined in it while the pointer is over it, and filled with it while pressed, in
/// each theme's own accent. It's drawn here rather than by egui's button because the drag area
/// around it takes the hover.
pub fn element_button(ui: &mut Ui, text: &str, height: f32) -> egui::Response {
    choice_button(ui, text, height, false)
}

/// An [`element_button`] for a palette entry, with a stripe of `stripe` down its left side,
/// such as the colour its elements are drawn in, the text moved over to clear it.
pub fn palette_button(
    ui: &mut Ui,
    text: &str,
    height: f32,
    stripe: Option<Color32>,
) -> egui::Response {
    button_with_stripe(ui, text, height, false, stripe, 0.0)
}

/// A [`palette_button`] with room on its left, before its text, for a symbol `room` wide,
/// which the caller paints, in place of a stripe.
pub fn palette_button_with_room(ui: &mut Ui, text: &str, height: f32, room: f32) -> egui::Response {
    button_with_stripe(ui, text, height, false, None, room)
}

/// An [`element_button`] that can be the one chosen, such as the scene showing: its border then
/// thicker and in the accent, and its text bold in the accent. A name too long for one line
/// wraps, and the button grows to fit it, at least `height` tall.
pub fn choice_button(ui: &mut Ui, text: &str, height: f32, chosen: bool) -> egui::Response {
    button_with_stripe(ui, text, height, chosen, None, 0.0)
}

/// A palette group's heading, as wide as `ui`, that opens and closes the group: its name,
/// semibold, after a chevron pointing right while it's closed and down while it's open, with a
/// stripe of `stripe` down its left side, such as the colour its elements share. Outlined, and
/// in the accent while the pointer is over it.
pub fn palette_group_button(
    ui: &mut Ui,
    text: &str,
    open: bool,
    stripe: Option<Color32>,
) -> egui::Response {
    const HEIGHT: f32 = 30.0;
    const STRIPE: f32 = 6.0;
    const CHEVRON: f32 = 10.0;
    let colors = palette(ui);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, HEIGHT), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, open, format!("{text} elements"))
    });
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let hovered = ui.rect_contains_pointer(rect);
        let (border, color) = if hovered {
            (colors.accent, colors.accent)
        } else {
            (colors.border, colors.text)
        };
        let painter = ui.painter();
        let radius = egui::CornerRadius::same(6);
        painter.rect_filled(rect, radius, ui.visuals().panel_fill);
        let mut left = rect.left() + 8.0;
        if let Some(stripe) = stripe {
            let band =
                egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + STRIPE, rect.bottom()));
            painter.rect_filled(
                band,
                egui::CornerRadius {
                    nw: 6,
                    sw: 6,
                    ne: 0,
                    se: 0,
                },
                stripe,
            );
            painter.vline(
                band.right() + 0.5,
                band.y_range(),
                egui::Stroke::new(1.0, colors.border.gamma_multiply(0.65)),
            );
            left += STRIPE;
        }
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        // The chevron: right while closed, down while open.
        let c = egui::pos2(left + CHEVRON / 2.0, rect.center().y);
        let h = CHEVRON * 0.25;
        let points = if open {
            [
                egui::pos2(c.x - 2.0 * h, c.y - h),
                egui::pos2(c.x, c.y + h),
                egui::pos2(c.x + 2.0 * h, c.y - h),
            ]
        } else {
            [
                egui::pos2(c.x - h, c.y - 2.0 * h),
                egui::pos2(c.x + h, c.y),
                egui::pos2(c.x - h, c.y + 2.0 * h),
            ]
        };
        let chevron = if hovered {
            colors.accent
        } else {
            colors.text_muted
        };
        painter.add(egui::Shape::line(
            points.to_vec(),
            egui::Stroke::new(1.6, chevron),
        ));
        painter.text(
            egui::pos2(left + CHEVRON + 6.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            text,
            crate::fonts::font_id(14.0, Weight::SemiBold),
            color,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(2.0),
                egui::CornerRadius::same(8),
                egui::Stroke::new(2.0, colors.accent),
                egui::StrokeKind::Outside,
            );
        }
    }
    response
}

fn button_with_stripe(
    ui: &mut Ui,
    text: &str,
    height: f32,
    chosen: bool,
    stripe: Option<Color32>,
    room: f32,
) -> egui::Response {
    /// The space round the text: as the prototype's 0.5rem by 0.625rem.
    const PAD: egui::Vec2 = egui::vec2(10.0, 8.0);
    /// How wide a stripe is, as the prototype's.
    const STRIPE: f32 = 6.0;
    let inset = if stripe.is_some() { STRIPE } else { room };
    let colors = palette(ui);
    let width = ui.available_width();
    let font = egui::TextStyle::Button.resolve(ui.style());
    let font = if chosen {
        crate::fonts::font_id(font.size, Weight::SemiBold)
    } else {
        font
    };
    let galley = ui.painter().layout(
        text.to_owned(),
        font,
        Color32::PLACEHOLDER,
        (width - PAD.x * 2.0 - inset).max(1.0),
    );
    let size = egui::vec2(width, height.max(galley.size().y + PAD.y * 2.0));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    if ui.is_rect_visible(rect) {
        let tint = if ui.visuals().dark_mode { 0.25 } else { 0.12 };
        let (fill, border, color) = if response.is_pointer_button_down_on() {
            (colors.accent, colors.accent, colors.on_accent)
        } else if ui.rect_contains_pointer(rect) {
            (
                colors.accent.gamma_multiply(tint),
                colors.accent,
                colors.text,
            )
        } else {
            (
                ui.visuals().widgets.inactive.weak_bg_fill,
                colors.input_border,
                colors.text,
            )
        };
        let (border, color, width) = if chosen {
            (colors.accent, colors.accent, 2.0)
        } else {
            (border, color, 1.0)
        };
        let painter = ui.painter();
        let radius = egui::CornerRadius::same(6);
        painter.rect_filled(rect, radius, fill);
        // Down the left side, inside the corners, set off by a faint line.
        if let Some(stripe) = stripe {
            let band =
                egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + STRIPE, rect.bottom()));
            painter.rect_filled(
                band,
                egui::CornerRadius {
                    nw: 6,
                    sw: 6,
                    ne: 0,
                    se: 0,
                },
                stripe,
            );
            painter.vline(
                band.right() + 0.5,
                band.y_range(),
                egui::Stroke::new(1.0, colors.border.gamma_multiply(0.65)),
            );
        }
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(width, border),
            egui::StrokeKind::Inside,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(2.0),
                radius,
                egui::Stroke::new(2.0, colors.accent),
                egui::StrokeKind::Outside,
            );
        }
        // In the middle, top to bottom, on the left.
        let at = egui::pos2(
            rect.left() + PAD.x + inset,
            rect.center().y - galley.size().y / 2.0,
        );
        painter.galley(at, galley, color);
    }
    response
}

/// A [`choice_button`] as wide as its text, for a row of tabs, drawn as the Settings page's
/// tabs are.
pub fn choice_tab(ui: &mut Ui, text: &str, chosen: bool) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    // As wide as the text is bold, so it doesn't wrap when chosen.
    let bold = crate::fonts::font_id(font.size, Weight::SemiBold);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), bold, Color32::PLACEHOLDER)
        .size()
        .x
        + 20.0
        + 2.0;
    ui.allocate_ui(egui::vec2(width, 32.0), |ui| {
        ui.set_width(width);
        let response = choice_button(ui, text, 32.0, chosen);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, text));
        response
    })
    .inner
}

/// A tab in a bar of them, as the C4 model's: only its text until it's pointed at, in the
/// accent then, and, chosen, bold in the accent, raised on the surface in an accent border.
pub fn bar_tab(ui: &mut Ui, text: &str, chosen: bool) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    // As wide as the text is bold, so it doesn't move when chosen.
    let bold = crate::fonts::font_id(font.size, Weight::SemiBold);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), bold, Color32::PLACEHOLDER)
        .size()
        .x
        + 20.0
        + 2.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
    paint_bar_tab(ui, rect, &response, text, chosen);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Paints a [`bar_tab`] at `rect`, its text in the middle.
fn paint_bar_tab(ui: &Ui, rect: egui::Rect, response: &egui::Response, text: &str, chosen: bool) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let colors = palette(ui);
    let painter = ui.painter();
    let radius = egui::CornerRadius::same(5);
    if chosen {
        // A faint shadow under it, as the prototype's.
        painter.rect_filled(
            rect.translate(egui::vec2(0.0, 1.0)),
            radius,
            Color32::from_black_alpha(38),
        );
        painter.rect(
            rect,
            radius,
            colors.surface,
            egui::Stroke::new(1.0, colors.accent),
            egui::StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            radius,
            egui::Stroke::new(2.0, colors.accent),
            egui::StrokeKind::Outside,
        );
    }
    let font = egui::TextStyle::Button.resolve(ui.style());
    let font = if chosen {
        crate::fonts::font_id(font.size, Weight::SemiBold)
    } else {
        font
    };
    let color = if chosen || response.hovered() {
        colors.accent
    } else {
        colors.text
    };
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        color,
    );
}

/// A button showing a copy icon, `size` across, named `name` when hovered and to screen
/// readers. It's framed as the bar tabs are: square-ish corners and a muted border, which takes
/// the accent while the pointer is over it.
pub fn copy_button(ui: &mut Ui, name: &str, size: egui::Vec2) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if ui.is_rect_visible(rect) {
        let colors = palette(ui);
        let painter = ui.painter();
        let radius = egui::CornerRadius::same(5);
        let hovered = response.hovered() || response.has_focus();
        let border = if hovered {
            colors.accent
        } else {
            colors.border
        };
        painter.rect(
            rect,
            radius,
            colors.surface,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(2.0),
                radius,
                egui::Stroke::new(2.0, colors.accent),
                egui::StrokeKind::Outside,
            );
        }
        let ink = if hovered { colors.accent } else { colors.text };
        copy_icon(painter, rect.center(), ink);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(name)
}

/// Paints a copy icon, 16 points across: a sheet in front of another.
pub fn copy_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let stroke = egui::Stroke::new(1.5, color);
    // The sheet behind shows only above and left of the one in front.
    let at = |x: f32, y: f32| center + egui::vec2(x, y);
    painter.line(vec![at(-6.5, 3.0), at(-6.5, -6.5), at(3.0, -6.5)], stroke);
    let front = egui::Rect::from_min_max(at(-3.0, -3.0), at(6.5, 6.5));
    painter.rect_stroke(
        front,
        egui::CornerRadius::same(2),
        stroke,
        egui::StrokeKind::Middle,
    );
}

/// The prototype's tag icon, `size` points across, filled while its tag is applied.
pub fn tag_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    size: f32,
    color: Color32,
    filled: bool,
) {
    let scale = size / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let points = vec![
        at(2.5, 10.5),
        at(9.5, 3.5),
        at(16.5, 3.5),
        at(16.5, 10.5),
        at(9.5, 17.5),
    ];
    let stroke = egui::Stroke::new(1.7 * scale, color);
    let fill = if filled {
        color.gamma_multiply(0.3)
    } else {
        Color32::TRANSPARENT
    };
    painter.add(egui::Shape::convex_polygon(points, fill, stroke));
    painter.circle_filled(at(13.0, 7.0), 1.25 * scale, color);
}
