//! Form fields for properties panels: text that keeps what's typed while it's invalid, with
//! the reason shown under it, and selects.

use egui::{Id, RichText, Ui};
use hiero_core::arrow_style::LinePreview;
use hiero_core::file_check::is_web_address;
use hiero_core::palette::FillColors;

use crate::paint::paint_line_preview;
use crate::theme::{field_label, palette};

mod icon_field;
mod perspectives_field;

pub use icon_field::{choose_icon, icon_field, icon_preview, svg_drop_field};
pub use perspectives_field::perspectives_field;

/// The space above each field, between it and the one before: compact, as properties panels
/// are.
pub const FIELD_GAP: f32 = 7.0;

/// The colour of error messages.
pub fn error_color(ui: &Ui) -> egui::Color32 {
    palette(ui).error
}

/// A field's label, with the space above it. Marked required when `required`.
pub fn label(ui: &mut Ui, text: &str, required: bool) {
    ui.add_space(FIELD_GAP);
    field_label(ui, text, required);
}

/// A labelled text field whose text is kept in egui's memory under `id`, so typing isn't lost
/// between frames or interrupted by saves. Returns the new text when it changed and passes
/// `validate`.
pub fn text_field(
    ui: &mut Ui,
    id: Id,
    label: &str,
    current: &str,
    multiline: bool,
    validate: impl Fn(&str) -> Result<(), String>,
) -> Option<String> {
    let mut text = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| current.to_owned());
    // A field that can't be left empty is required.
    self::label(ui, label, validate("").is_err());
    let edit = if multiline {
        egui::TextEdit::multiline(&mut text).desired_rows(3)
    } else {
        egui::TextEdit::singleline(&mut text)
    };
    let response = ui.add(edit.id(id.with("edit")).desired_width(f32::INFINITY));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
    let result = validate(&text);
    if let Err(message) = &result {
        ui.label(RichText::new(message).color(error_color(ui)).small());
    }
    ui.data_mut(|d| d.insert_temp(id, text.clone()));
    (response.changed() && result.is_ok() && text != current).then_some(text)
}

/// A checkbox, with the space above it that fields have.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, text: &str) -> egui::Response {
    ui.add_space(FIELD_GAP);
    ui.checkbox(checked, text)
}

/// Forgets what was typed in the field `id`, so it shows the stored value again.
pub fn reset_field(ui: &Ui, id: Id) {
    ui.data_mut(|d| d.remove::<String>(id));
}

/// A labelled select. `options` pairs each value with its label; `none` is the label of the
/// empty choice, when there is one. An empty `label` shows none, for a select its section's
/// heading names. Returns the new value when it changed.
pub fn select<T: Clone + PartialEq>(
    ui: &mut Ui,
    id: Id,
    label: &str,
    current: &Option<T>,
    none: Option<&str>,
    options: &[(T, String)],
) -> Option<Option<T>> {
    if label.is_empty() {
        ui.add_space(FIELD_GAP);
    } else {
        self::label(ui, label, none.is_none());
    }
    let selected_text = match current {
        Some(value) => options
            .iter()
            .find(|(v, _)| v == value)
            .map_or_else(String::new, |(_, l)| l.clone()),
        None => none.unwrap_or("").to_owned(),
    };
    let mut changed = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(selected_text)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            if let Some(none) = none
                && ui.selectable_label(current.is_none(), none).clicked()
                && current.is_some()
            {
                changed = Some(None);
            }
            for (value, text) in options {
                let is = current.as_ref() == Some(value);
                if ui.selectable_label(is, text).clicked() && !is {
                    changed = Some(Some(value.clone()));
                }
            }
        });
    changed
}

/// A heading, if any, and the choices under it in a dropdown of lines drawn small: each one's
/// value, name, and line.
pub type PreviewGroup<'a, T> = (Option<&'a str>, Vec<(T, String, LinePreview)>);

/// How wide a line drawn small is in a dropdown, and the room after it.
const PREVIEW_WIDTH: f32 = 44.0;
const PREVIEW_GAP: f32 = 8.0;

/// A dropdown whose choices are each drawn as a line with its ends, such as an ArchiMate
/// relationship's kinds, under their headings, if any: the current one's name after `shown`,
/// the arrow as it's drawn. Returns the choice made, if it's another.
pub fn preview_select<T: Clone + PartialEq>(
    ui: &mut Ui,
    id: Id,
    label: &str,
    current: &T,
    shown: &LinePreview,
    groups: &[PreviewGroup<'_, T>],
) -> Option<T> {
    self::label(ui, label, true);
    let name = groups
        .iter()
        .flat_map(|(_, options)| options)
        .find(|(v, ..)| v == current)
        .map_or("", |(_, l, _)| l.as_str());
    let padding = ui.spacing().button_padding;
    let height = ui.text_style_height(&egui::TextStyle::Body) + 2.0 * padding.y;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let visuals = ui.style().interact(&response);
    let painter = ui.painter();
    painter.rect(
        rect,
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let color = visuals.text_color();
    let left = rect.left() + padding.x;
    paint_line_preview(
        painter,
        egui::pos2(left, rect.center().y),
        1.0,
        LinePreview::WIDTH,
        shown,
        color,
    );
    painter.text(
        egui::pos2(left + PREVIEW_WIDTH + PREVIEW_GAP, rect.center().y),
        egui::Align2::LEFT_CENTER,
        name,
        egui::TextStyle::Body.resolve(ui.style()),
        color,
    );
    let caret = egui::pos2(rect.right() - padding.x - 4.0, rect.center().y);
    painter.line(
        vec![
            caret + egui::vec2(-4.0, -2.0),
            caret + egui::vec2(0.0, 2.0),
            caret + egui::vec2(4.0, -2.0),
        ],
        egui::Stroke::new(1.5, color),
    );
    let mut changed = None;
    egui::Popup::menu(&response)
        .id(id.with("menu"))
        .width(rect.width())
        .show(|ui| {
            // As wide as the field, its frame's margins included.
            let inner = rect.width() - ui.spacing().menu_margin.sum().x;
            if let Some(choice) = preview_options(ui, current, groups, inner) {
                changed = Some(choice);
            }
        });
    changed
}

/// A heading in a toolbar's dropdown menu, such as "Font size" or a group of its choices: as
/// the prototype's, 12pt and muted.
pub fn menu_heading(ui: &mut Ui, text: &str) -> egui::Response {
    ui.label(egui::RichText::new(text).size(12.0).weak())
}

/// The choices of a dropdown of lines drawn small, under their headings, the current one
/// ticked, as wide as the longest name needs and at least `min_width`. Returns the one clicked,
/// if it's another.
pub fn preview_options<T: Clone + PartialEq>(
    ui: &mut Ui,
    current: &T,
    groups: &[PreviewGroup<'_, T>],
    min_width: f32,
) -> Option<T> {
    /// Where a row's check mark, preview, and name start, and the room after its name.
    const CHECK: f32 = 6.0;
    const PREVIEW: f32 = CHECK + 16.0;
    const END: f32 = 12.0;
    let semibold = crate::fonts::font_id(14.0, hiero_core::text::Weight::SemiBold);
    // As wide as its longest name, set in the bolder font the current one is in; not as wide as
    // the room it's given, which in a menu is the window's.
    let widest = groups
        .iter()
        .flat_map(|(_, options)| options)
        .map(|(_, text, _)| {
            ui.painter()
                .layout_no_wrap(text.clone(), semibold.clone(), egui::Color32::PLACEHOLDER)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let width = min_width.max(PREVIEW + PREVIEW_WIDTH + PREVIEW_GAP + widest + END);
    ui.set_width(width);
    let mut changed = None;
    for (i, (heading, options)) in groups.iter().enumerate() {
        if i > 0 {
            ui.separator();
        }
        if let Some(heading) = heading {
            menu_heading(ui, heading);
        }
        for (value, text, preview) in options {
            let is = value == current;
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::click());
            let accent = ui.visuals().selection.stroke.color;
            if response.hovered() {
                ui.painter()
                    .rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let color = if response.hovered() {
                accent
            } else {
                ui.visuals().text_color()
            };
            let left = rect.left() + CHECK;
            if is {
                ui.painter().text(
                    egui::pos2(left, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "✓",
                    egui::FontId::proportional(12.0),
                    accent,
                );
            }
            let left = rect.left() + PREVIEW;
            paint_line_preview(
                ui.painter(),
                egui::pos2(left, rect.center().y),
                1.0,
                LinePreview::WIDTH,
                preview,
                color,
            );
            let font = if is {
                semibold.clone()
            } else {
                egui::FontId::proportional(14.0)
            };
            ui.painter().text(
                egui::pos2(left + PREVIEW_WIDTH + PREVIEW_GAP, rect.center().y),
                egui::Align2::LEFT_CENTER,
                text,
                font,
                color,
            );
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
                && !is
            {
                changed = Some(value.clone());
            }
        }
    }
    changed
}

/// A section heading in a panel.
/// The size of a section's name in a panel, such as Tags or Arrows in an element's properties:
/// bigger than its fields' labels, which are the body text's size.
pub const SECTION_HEADING_SIZE: f32 = 15.0;
/// The size of a panel's title, such as Elements or Properties: bigger than its sections'.
pub const PANEL_TITLE_SIZE: f32 = 20.0;

/// The top of a properties panel, as every editor's: what's selected, such as its kind, on the
/// left, level with the text of what removes it, on the right. Returns whether that was
/// clicked.
pub fn properties_header(
    ui: &mut Ui,
    what: impl FnOnce(&mut Ui),
    action: &str,
    hint: &str,
) -> bool {
    let mut clicked = false;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        clicked = crate::theme::page_button(ui, action, false)
            .on_hover_text(hint)
            .clicked();
        ui.add_space(8.0);
        // Its first line level with the button's text: centred on the button's height.
        let button = crate::theme::page_button_height(ui);
        let line = ui.text_style_height(&egui::TextStyle::Body);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.add_space(((button - line) / 2.0).max(0.0));
            what(ui);
        });
    });
    ui.add_space(4.0);
    clicked
}

/// A section's name in a panel.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).font(crate::fonts::bold(SECTION_HEADING_SIZE)));
}

/// The size of a section's name in a properties panel, such as Tags or Link to Diagram: the
/// size of the relationships listed under it.
pub const PROPERTIES_HEADING_SIZE: f32 = 13.0;

/// The size of what's listed in a properties section, such as an element's relationships or
/// the diagram it links to.
pub const PROPERTIES_ITEM_SIZE: f32 = 13.0;

/// The bar down the left of a properties section's name: the header's orange, darker in the
/// light theme to stand out on white.
pub fn properties_heading_bar(dark: bool) -> egui::Color32 {
    if dark {
        egui::Color32::from_rgb(0xe8, 0x83, 0x3a)
    } else {
        egui::Color32::from_rgb(0xc2, 0x65, 0x20)
    }
}

/// A section's name in a properties panel, with a 3-pixel bar in the header's orange down its
/// left, set apart from what's above and below it.
pub fn properties_heading(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    let bar = properties_heading_bar(ui.visuals().dark_mode);
    let row = ui
        .horizontal(|ui| {
            ui.add_space(9.0);
            ui.label(RichText::new(text).font(crate::fonts::bold(PROPERTIES_HEADING_SIZE)));
        })
        .response
        .rect;
    ui.painter().rect_filled(
        egui::Rect::from_min_size(row.min, egui::vec2(3.0, row.height())),
        0.0,
        bar,
    );
    ui.add_space(8.0);
}

/// A panel's title, such as Elements, Properties, or Tags.
pub fn panel_title(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).font(crate::fonts::bold(PANEL_TITLE_SIZE)));
}

/// A diagram's light colour `hex` as the mode showing draws it: mapped, as the dark canvas maps
/// it, in dark mode.
pub fn shown_color(ui: &Ui, hex: &str) -> egui::Color32 {
    let rgb = hiero_core::color::channels(hex);
    let [r, g, b] = if ui.visuals().dark_mode {
        hiero_core::dark::map(rgb, hiero_core::scene::Tone::Element)
    } else {
        rgb
    };
    egui::Color32::from_rgb(r, g, b)
}

/// A radio button for a colour named `label`, followed by a small swatch of it: its `fill` and
/// `border`, as the mode showing draws them. Returns whether it was picked.
fn color_choice(ui: &mut Ui, checked: bool, label: &str, fill: &str, border: &str) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let picked = ui.radio(checked, label).clicked() && !checked;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
        ui.painter().rect(
            rect,
            3,
            shown_color(ui, fill),
            egui::Stroke::new(1.5, shown_color(ui, border)),
            egui::StrokeKind::Inside,
        );
        picked
    })
    .inner
}

/// The colours an element can take under `label`, two to a row, each with a swatch of its fill
/// and border: `choices` are its value, name, and colours. Returns the one picked.
pub fn color_choices<C: PartialEq>(
    ui: &mut Ui,
    id: egui::Id,
    label: &str,
    current: C,
    choices: impl IntoIterator<Item = (C, &'static str, FillColors)>,
) -> Option<C> {
    self::label(ui, label, false);
    let mut picked = None;
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([24.0, 4.0])
        .show(ui, |ui| {
            for (i, (value, name, colors)) in choices.into_iter().enumerate() {
                if color_choice(ui, value == current, name, colors.fill, colors.border) {
                    picked = Some(value);
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    picked
}

/// A swatch of the diagram's colour `hex`, as the mode showing draws it, that opens a picker of
/// the light colour it comes from. Returns the colour picked, as `#rrggbb`, when it changes.
pub fn color_swatch(ui: &mut Ui, key: &str, label: &str, hex: &str) -> Option<String> {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(48.0, 28.0), egui::Sense::click());
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ColorWell, true, label);
        info.current_text_value = Some(hex.to_owned());
        info
    });
    let visuals = ui.visuals();
    let border = if response.hovered() || response.has_focus() {
        visuals.widgets.hovered.fg_stroke.color
    } else {
        visuals.widgets.inactive.bg_stroke.color
    };
    ui.painter().rect(
        rect,
        4,
        shown_color(ui, hex),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let [r, g, b] = hiero_core::color::channels(hex);
    let mut color = egui::Color32::from_rgb(r, g, b);
    let mut changed = false;
    egui::Popup::menu(&response)
        .id(ui.make_persistent_id(("color-picker", key)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().slider_width = 275.0;
            changed = egui::widgets::color_picker::color_picker_color32(
                ui,
                &mut color,
                egui::widgets::color_picker::Alpha::Opaque,
            );
        });
    changed.then(|| format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()))
}

/// Checks a link as it's typed: a web address, `http://` or `https://`, or nothing.
///
/// # Errors
///
/// What's wrong with it.
pub fn validate_url(url: &str) -> Result<(), String> {
    if url.trim().is_empty() || is_web_address(url.trim()) {
        Ok(())
    } else {
        Err("A URL must start with http:// or https://.".into())
    }
}
