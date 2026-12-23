//! Form fields for properties panels: text that keeps what's typed while it's invalid, with
//! the reason shown under it, and selects.

use egui::{Id, RichText, Ui};
use hiero_core::archimate::LinePreview;

use hiero_core::file_check::is_web_address;
use hiero_core::perspectives::{Perspective, PerspectiveColor};

use crate::paint::paint_line_preview;
use crate::theme::{field_label, page_button, palette};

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

/// A heading in a toolbar's dropdown menu, such as "Font size" or a group of its choices: just
/// under the choices' size, muted.
pub fn menu_heading(ui: &mut Ui, text: &str) -> egui::Response {
    ui.label(
        egui::RichText::new(text)
            .font(crate::fonts::font_id(
                13.0,
                hiero_core::text::Weight::SemiBold,
            ))
            .weak(),
    )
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

/// The longest an icon's data URI can be.
pub const ICON_MAX: usize = 60_000;

/// Asks for an image file, and gives it as a data URI, or why it can't be an icon; nothing when
/// none is chosen.
pub fn choose_icon() -> Option<Result<String, String>> {
    let path = rfd::FileDialog::new()
        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "svg"])
        .pick_file()?;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime = match extension.as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "gif" => "gif",
        "webp" => "webp",
        "svg" => "svg+xml",
        _ => return Some(Err("Choose a PNG, JPEG, GIF, WebP, or SVG image.".into())),
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return Some(Err("That image couldn't be read.".into()));
    };
    let uri = format!(
        "data:image/{mime};base64,{}",
        hiero_core::base64::encode(&bytes)
    );
    Some(if uri.len() > ICON_MAX {
        Err("That image is too big for an icon: choose a smaller one.".into())
    } else {
        Ok(uri)
    })
}

/// The icon in the data URI `uri`, `size` points across, in proportion; a dash when it can't
/// be read. Each icon is read once.
pub fn icon_preview(ui: &mut Ui, uri: &str, size: f32) -> egui::Response {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    uri.hash(&mut hasher);
    let id = Id::unique("icon-preview").with(hasher.finish());
    let texture = ui
        .data(|d| d.get_temp::<Option<egui::TextureHandle>>(id))
        .unwrap_or_else(|| {
            let handle = crate::paint::decode_icon(uri).map(|image| {
                ui.ctx()
                    .load_texture("icon-preview", image, egui::TextureOptions::LINEAR)
            });
            ui.data_mut(|d| d.insert_temp(id, handle.clone()));
            handle
        });
    match texture {
        Some(texture) => {
            ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(size, size)))
        }
        None => ui.label("—"),
    }
}

/// An icon to upload, as a style's: what it is, or a dash when there's none, and, when
/// `editable`, Upload… and Clear, with why a file can't be one under them. Made for a grid's
/// cell. `name` says whose
/// icon it is, for screen readers. Returns the icon chosen, or `Some(None)` when it's cleared.
pub fn icon_field(
    ui: &mut Ui,
    id: Id,
    current: Option<&str>,
    editable: bool,
    name: &str,
) -> Option<Option<String>> {
    // Alone, what's shown sits in the middle of its row, as a grid's cells do.
    if !editable {
        match current {
            Some(uri) => {
                icon_preview(ui, uri, ICON_PREVIEW).on_hover_text(format!("Icon for {name}"));
            }
            None => {
                ui.label("—");
            }
        }
        return None;
    }
    let problem_id = id.with("icon-problem");
    let problem = ui.data(|d| d.get_temp::<String>(problem_id));
    let mut changed = None;
    let mut controls = |ui: &mut Ui| {
        if let Some(uri) = current {
            icon_preview(ui, uri, ICON_PREVIEW).on_hover_text(format!("Icon for {name}"));
        }
        let upload = crate::theme::row_button(ui, "Upload…")
            .on_hover_text("A PNG, JPEG, GIF, WebP, or SVG image");
        upload.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Upload icon for {name}"))
        });
        if upload.clicked() {
            match choose_icon() {
                Some(Ok(uri)) => {
                    changed = Some(Some(uri));
                    ui.data_mut(|d| d.remove::<String>(problem_id));
                }
                Some(Err(problem)) => {
                    ui.data_mut(|d| d.insert_temp(problem_id, problem));
                }
                None => {}
            }
        }
        if current.is_some() {
            let clear = crate::theme::row_button(ui, "Clear").on_hover_text("Remove the icon");
            clear.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    format!("Remove icon for {name}"),
                )
            });
            if clear.clicked() {
                changed = Some(None);
                ui.data_mut(|d| d.remove::<String>(problem_id));
            }
        }
    };
    match problem {
        Some(problem) => {
            ui.vertical(|ui| {
                ui.horizontal(&mut controls);
                ui.label(RichText::new(problem).color(error_color(ui)).small());
            });
        }
        // One cell, laid out as the grid's are.
        None => {
            ui.scope(&mut controls);
        }
    }
    changed
}

/// How many points across an icon is shown in a form.
const ICON_PREVIEW: f32 = 24.0;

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
pub fn color_choice(ui: &mut Ui, checked: bool, label: &str, fill: &str, border: &str) -> bool {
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

/// The Perspectives field of an element's properties: the perspectives, each with its name and
/// value, and with `structurizr`, as a C4 element's, which keep to Structurizr's, its
/// description and link; otherwise its badge's colour and border. Each is changed as it's
/// typed, but a name taken or blank; with Add Perspective, which starts one kept once it has a
/// name.
pub fn perspectives_field(
    ui: &mut Ui,
    id: Id,
    current: &[Perspective],
    structurizr: bool,
) -> Option<Vec<Perspective>> {
    let mut result = None;
    // A section of its own, except in a C4 element's Structurizr section.
    if structurizr {
        label(ui, "Perspectives", false);
    } else {
        ui.add_space(5.0);
        properties_heading(ui, "Perspectives");
    }
    let mut perspectives = current.to_vec();
    let mut remove = None;
    for (i, perspective) in current.iter().enumerate() {
        let row = id.with(i);
        ui.group(|ui| {
            let others = |name: &str| {
                current
                    .iter()
                    .enumerate()
                    .any(|(j, p)| j != i && p.name.trim().eq_ignore_ascii_case(name.trim()))
            };
            if let Some(name) = text_field(
                ui,
                row.with("name"),
                "Name",
                &perspective.name,
                false,
                |n| {
                    if others(n) {
                        Err(format!("The perspective “{}” is there twice.", n.trim()))
                    } else {
                        Ok(())
                    }
                },
            ) && !name.trim().is_empty()
            {
                perspectives[i].name = name;
                result = Some(perspectives.clone());
            }
            if ui
                .data(|d| d.get_temp::<String>(row.with("name")))
                .is_some_and(|n| n.trim().is_empty())
            {
                ui.label(
                    RichText::new("Without a name, it keeps its last one.")
                        .weak()
                        .small(),
                );
            }
            for (key, label, value) in [
                ("description", "Description", &perspective.description),
                ("value", "Value", &perspective.value),
            ]
            .into_iter()
            .filter(|(key, ..)| structurizr || *key == "value")
            {
                if let Some(text) = text_field(
                    ui,
                    row.with(key),
                    label,
                    value.as_deref().unwrap_or_default(),
                    false,
                    |_| Ok(()),
                ) {
                    let text = Some(text).filter(|t| !t.trim().is_empty());
                    if key == "description" {
                        perspectives[i].description = text;
                    } else {
                        perspectives[i].value = text;
                    }
                    result = Some(perspectives.clone());
                }
            }
            if structurizr
                && let Some(url) = text_field(
                    ui,
                    row.with("url"),
                    "Link",
                    perspective.url.as_deref().unwrap_or_default(),
                    false,
                    validate_url,
                )
            {
                perspectives[i].url = Some(url).filter(|u| !u.trim().is_empty());
                result = Some(perspectives.clone());
            }
            if !structurizr && badge_style(ui, row, &mut perspectives[i]) {
                result = Some(perspectives.clone());
            }
            if ui.link("Remove").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        perspectives.remove(i);
        result = Some(perspectives.clone());
    }
    // A new perspective, with all four fields, kept once it has a name no other has and its
    // fields are left.
    let adding = id.with("adding");
    let mut pending: Option<Perspective> = ui.data(|d| d.get_temp(adding));
    if let Some(draft) = &mut pending {
        let mut done = false;
        ui.group(|ui| {
            let mut focused = false;
            let mut left = false;
            for (label, text) in [
                ("Name", &mut draft.name),
                ("Description", draft.description.get_or_insert_default()),
                ("Value", draft.value.get_or_insert_default()),
                ("Link", draft.url.get_or_insert_default()),
            ]
            .into_iter()
            .filter(|(label, _)| structurizr || matches!(*label, "Name" | "Value"))
            {
                self::label(ui, label, false);
                let field = ui.add(
                    egui::TextEdit::singleline(text)
                        .id(id.with(("new", label)))
                        .desired_width(f32::INFINITY),
                );
                field.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::TextInput,
                        true,
                        format!("New perspective’s {}", label.to_lowercase()),
                    )
                });
                focused |= field.has_focus();
                left |= field.lost_focus();
            }
            if !structurizr {
                badge_style(ui, id.with("new"), draft);
            }
            let name = draft.name.trim().to_owned();
            let taken = perspectives
                .iter()
                .any(|p| p.name.trim().eq_ignore_ascii_case(&name));
            let link = draft.url.clone().unwrap_or_default();
            let problem = if taken {
                Some(format!("The perspective “{name}” is there already."))
            } else {
                validate_url(&link).err()
            };
            match &problem {
                Some(problem) => {
                    ui.label(RichText::new(problem).color(error_color(ui)).small());
                }
                None if name.is_empty() => {
                    ui.label(RichText::new("Kept once it has a name.").weak().small());
                }
                None => {}
            }
            if left && !focused && !name.is_empty() && problem.is_none() {
                let kept = |t: &Option<String>| {
                    t.as_deref()
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .map(str::to_owned)
                };
                perspectives.push(Perspective {
                    name,
                    description: kept(&draft.description),
                    value: kept(&draft.value),
                    url: kept(&draft.url),
                    color: draft.color,
                    dashed: draft.dashed,
                });
                result = Some(perspectives.clone());
                done = true;
            }
            if ui.link("Remove").clicked() {
                done = true;
            }
        });
        if done {
            pending = None;
        }
    }
    if page_button(ui, "Add Perspective", false).clicked() && pending.is_none() {
        pending = Some(Perspective::default());
    }
    ui.data_mut(|d| match pending {
        Some(p) => {
            d.insert_temp(adding, p);
        }
        None => d.remove::<Perspective>(adding),
    });
    result
}

/// A perspective's badge's Color, none for the accent, and Border, solid or dashed, side by
/// side. Changes `perspective` and returns whether it changed.
fn badge_style(ui: &mut Ui, id: Id, perspective: &mut Perspective) -> bool {
    let mut changed = false;
    ui.columns(2, |columns| {
        label(&mut columns[0], "Color", false);
        egui::ComboBox::from_id_salt(id.with("color"))
            .selected_text(perspective.color.map_or("None", PerspectiveColor::label))
            .width(columns[0].available_width())
            .show_ui(&mut columns[0], |ui| {
                changed |= ui
                    .selectable_value(&mut perspective.color, None, "None")
                    .changed();
                for color in PerspectiveColor::ALL {
                    changed |= ui
                        .selectable_value(&mut perspective.color, Some(color), color.label())
                        .changed();
                }
            })
            .response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Badge color"));
        label(&mut columns[1], "Border", false);
        egui::ComboBox::from_id_salt(id.with("border"))
            .selected_text(if perspective.dashed {
                "Dashed"
            } else {
                "Solid"
            })
            .width(columns[1].available_width())
            .show_ui(&mut columns[1], |ui| {
                changed |= ui
                    .selectable_value(&mut perspective.dashed, false, "Solid")
                    .changed();
                changed |= ui
                    .selectable_value(&mut perspective.dashed, true, "Dashed")
                    .changed();
            })
            .response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Badge border"));
    });
    changed
}
