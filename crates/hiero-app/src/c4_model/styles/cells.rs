//! What a cell of the Styles tab's tables shows, and while editing, the fields in it.

use egui::{RichText, Ui};
use hiero_editor::widgets::{color_swatch, shown_color};
use hiero_structurizr::workspace::{
    ColorScheme, ElementStyle, LineStyle, RelationshipStyle, Routing, Shape,
};

/// The colour a style's swatch shows when it sets none.
pub(super) const UNSET: &str = "#ffffff";

/// A style's shape: a select while editing, else its name, or a dash when it's unset.
pub(super) fn shape_select(
    ui: &mut Ui,
    id: egui::Id,
    current: Option<Shape>,
    editable: bool,
) -> Option<Option<Shape>> {
    if !editable {
        ui.label(current.map_or_else(|| "—".to_owned(), |s| shape_label(s.as_str())));
        return None;
    }
    let mut changed = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(current.map_or_else(|| "—".to_owned(), |s| shape_label(s.as_str())))
        .width(170.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(current.is_none(), "—").clicked() && current.is_some() {
                changed = Some(None);
            }
            for text in Shape::VALUES {
                let shape = Shape::parse(text);
                if ui
                    .selectable_label(current == shape, shape_label(text))
                    .clicked()
                    && current != shape
                {
                    changed = Some(shape);
                }
            }
        });
    changed
}

/// A style's border line: a select while editing, else its name, or a dash when it's unset.
pub(super) fn line_select(
    ui: &mut Ui,
    id: egui::Id,
    current: Option<LineStyle>,
    editable: bool,
) -> Option<Option<LineStyle>> {
    if !editable {
        ui.label(current.map_or("—", LineStyle::as_str));
        return None;
    }
    let mut changed = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(current.map_or("—", LineStyle::as_str))
        .width(90.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(current.is_none(), "—").clicked() && current.is_some() {
                changed = Some(None);
            }
            for text in LineStyle::VALUES {
                let style = LineStyle::parse(text);
                if ui.selectable_label(current == style, *text).clicked() && current != style {
                    changed = Some(style);
                }
            }
        });
    changed
}

/// The room between a table's rows, with a line in its middle.
pub(super) const ROW_GAP: f32 = 16.0;

/// How tall a colour's swatch is, as `color_swatch` draws it.
pub(super) const SWATCH_HEIGHT: f32 = 28.0;

/// Lines across `rect`, the table, at each of `ys`, between its rows.
pub(super) fn row_lines(ui: &Ui, rect: egui::Rect, ys: &[f32]) {
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    for y in ys {
        ui.painter().hline(rect.x_range(), *y, stroke);
    }
}

/// How wide a hex code's field is.
pub(super) const HEX_WIDTH: f32 = 76.0;

/// `#rgb`, `rgb`, `#rrggbb`, or `rrggbb` as lower-case `#rrggbb`; nothing for anything else.
pub(super) fn normalize_hex(raw: &str) -> Option<String> {
    let digits = raw.trim().trim_start_matches('#');
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        6 => Some(format!("#{}", digits.to_ascii_lowercase())),
        3 => Some(format!(
            "#{}",
            digits
                .chars()
                .flat_map(|c| [c, c])
                .collect::<String>()
                .to_ascii_lowercase()
        )),
        _ => None,
    }
}

/// A style's colour: its swatch, which opens a picker, beside its hex code, which can be typed
/// while editing (left empty, the colour is unset); a dash for the code when it's unset.
/// `unset` is what the swatch shows then. Returns the colour changed to, or `Some(None)` when
/// it's unset.
pub(super) fn color_cell(
    ui: &mut Ui,
    id: egui::Id,
    key: &str,
    field: &str,
    current: Option<&str>,
    unset: &str,
    editable: bool,
) -> Option<Option<String>> {
    let mut changed = None;
    ui.scope(|ui| {
        if !editable {
            static_swatch(ui, current.unwrap_or(unset));
            // In the room its field takes while editing.
            ui.allocate_ui_with_layout(
                egui::vec2(HEX_WIDTH, SWATCH_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(HEX_WIDTH);
                    match current {
                        Some(hex) => ui.label(RichText::new(hex).monospace()),
                        None => ui.label("—"),
                    };
                },
            );
            return;
        }
        if let Some(picked) = color_swatch(ui, key, field, current.unwrap_or(unset)) {
            changed = Some(Some(picked));
        }
        let text_id = id.with("hex");
        let mut text = ui
            .data(|d| d.get_temp::<String>(text_id))
            .unwrap_or_else(|| current.unwrap_or_default().to_owned());
        // As wide as "#rrggbb", which a grid's cell would otherwise squeeze.
        // As tall as the swatch beside it, so the two line up.
        let edit = ui.add_sized(
            egui::vec2(HEX_WIDTH, SWATCH_HEIGHT),
            egui::TextEdit::singleline(&mut text)
                .id(text_id.with("edit"))
                .margin(egui::vec2(6.0, 4.0))
                .align(egui::Align2::LEFT_CENTER)
                .font(egui::TextStyle::Monospace)
                .hint_text("#rrggbb"),
        );
        edit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::TextInput, true, format!("{field} hex code"))
        });
        if edit.lost_focus() {
            let next = if text.trim().is_empty() {
                Some(None)
            } else {
                normalize_hex(&text).map(Some)
            };
            if let Some(next) = next.filter(|n| n.as_deref() != current) {
                changed = Some(next);
            }
        }
        if edit.has_focus() {
            ui.data_mut(|d| d.insert_temp(text_id, text));
        } else {
            ui.data_mut(|d| d.remove::<String>(text_id));
        }
    });
    changed
}

/// A swatch of the colour `hex`, as [`color_swatch`] draws it, that opens nothing.
pub(super) fn static_swatch(ui: &mut Ui, hex: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(48.0, 28.0), egui::Sense::hover());
    let border = ui.visuals().widgets.inactive.bg_stroke.color;
    ui.painter().rect(
        rect,
        4,
        shown_color(ui, hex),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
}

/// How see-through a style makes its elements, as a percentage: while editing, a number from 0
/// to 100, where 100, solid, leaves it unset; else the percentage, or a dash when it's unset.
/// Returns the opacity changed to.
pub(super) fn opacity_field(
    ui: &mut Ui,
    editable: bool,
    current: Option<f64>,
) -> Option<Option<f64>> {
    if !editable {
        ui.label(current.map_or_else(|| "—".to_owned(), |o| format!("{o:.0}%")));
        return None;
    }
    let mut opacity = current.unwrap_or(100.0).clamp(0.0, 100.0);
    let drag = ui
        .add(
            egui::DragValue::new(&mut opacity)
                .range(0.0..=100.0)
                .speed(1.0)
                .fixed_decimals(0)
                .suffix("%"),
        )
        .on_hover_text("100% is solid, 0% can’t be seen");
    drag.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, "Opacity (%)"));
    drag.changed()
        .then(|| (opacity < 100.0).then_some(opacity.round()))
        .filter(|next| *next != current)
}

/// How tall a table row's first line is: as tall as its fields, so every cell's first line
/// is centred on the same line.
pub(super) const LINE: f32 = 32.0;

/// A cell whose first line is centred on the row's first line, whatever is under it.
/// At least `width` wide, so a column is as wide viewed as it is edited, its field's text taking
/// its field's room.
pub(super) fn first_line<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.set_min_width(width);
        line(ui, add)
    })
    .inner
}

/// A cell whose first line is on the row's first line, as wide viewed as edited: while
/// viewing, its field is first laid out unseen, as it's edited, for the width it takes, and what's
/// shown in its place takes that room.
pub(super) fn cell<R>(ui: &mut Ui, editing: bool, mut add: impl FnMut(&mut Ui, bool) -> R) -> R {
    let width = if editing {
        0.0
    } else {
        let room = egui::Rect::from_min_size(
            ui.cursor().min,
            egui::vec2(ui.available_width().max(1.0), LINE),
        );
        let mut unseen = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(room)
                .layout(egui::Layout::left_to_right(egui::Align::Center))
                .invisible(),
        );
        add(&mut unseen, true);
        unseen.min_rect().width()
    };
    first_line(ui, width, |ui| add(ui, editing))
}

/// A relationship style's routing: a select while editing, else its name, or a dash when it's
/// unset.
pub(super) fn routing_select(
    ui: &mut Ui,
    id: egui::Id,
    current: Option<Routing>,
    editable: bool,
) -> Option<Option<Routing>> {
    if !editable {
        ui.label(current.map_or("—", Routing::as_str));
        return None;
    }
    let mut changed = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(current.map_or("—", Routing::as_str))
        .width(110.0)
        .show_ui(ui, |ui| {
            for text in Routing::VALUES {
                let r = Routing::parse(text);
                if ui.selectable_label(current == r, *text).clicked() {
                    changed = Some(r);
                }
            }
        });
    changed
}

/// One line of a cell, `LINE` tall, what's on it centred in it.
pub(super) fn line<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), LINE),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_height(LINE);
            add(ui)
        },
    )
    .inner
}

/// The size of a style's tag, at the start of its row.
pub(super) const TAG_SIZE: f32 = 18.0;

/// The size of how many elements or relationships have a style's tag, under it.
pub(super) const COUNT_SIZE: f32 = 14.0;

/// A style's tag, in bold, with any colour scheme it's for, and under it how many elements or
/// relationships, `noun`, have the tag.
pub(super) fn tag_cell(ui: &mut Ui, tag: &str, scheme: Option<&str>, count: usize, noun: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let scheme = scheme.map(|s| format!(" ({s})")).unwrap_or_default();
        // On one line, however narrow the column would make it, level with the row's fields.
        line(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(format!("{tag}{scheme}")).font(
                    // Larger than the row's other text, so each style stands out.
                    hiero_editor::fonts::font_id(TAG_SIZE, hiero_core::text::Weight::SemiBold),
                ))
                .extend(),
            );
        });
        let plural = if count == 1 { "" } else { "s" };
        ui.add(
            egui::Label::new(
                RichText::new(format!("{count} {noun}{plural}"))
                    .weak()
                    .size(COUNT_SIZE),
            )
            .extend(),
        );
    });
}

/// What tells a style's row from the others: its tag, and the colour scheme it's for.
pub(super) fn row_key(tag: &str, scheme: Option<ColorScheme>) -> String {
    match scheme {
        Some(s) => format!("{tag}:{}", s.as_str()),
        None => tag.to_owned(),
    }
}

/// A shape's name as it's offered, such as "Rounded Box" for "RoundedBox".
pub(super) fn shape_label(shape: &str) -> String {
    let mut label = String::new();
    let mut previous_lower = false;
    for c in shape.chars() {
        if c.is_ascii_uppercase() && previous_lower {
            label.push(' ');
        }
        previous_lower = c.is_ascii_lowercase();
        label.push(c);
    }
    label
}

/// Yes or No.
pub(super) fn yes_no(value: bool) -> &'static str {
    if value { "Yes" } else { "No" }
}

/// Shown or Hidden.
pub(super) fn shown(value: bool) -> &'static str {
    if value { "Shown" } else { "Hidden" }
}

/// What an element style sets beyond the table's columns, each as "Name: value", and its
/// properties.
pub(super) fn element_extras(style: &ElementStyle) -> Vec<String> {
    let mut items = Vec::new();
    let num = |name: &str, v: Option<f64>, items: &mut Vec<String>| {
        if let Some(v) = v {
            items.push(format!("{name}: {v}"));
        }
    };
    num("Stroke width", style.stroke_width, &mut items);
    num("Width", style.width, &mut items);
    num("Height", style.height, &mut items);
    num("Font size", style.font_size, &mut items);
    if let Some(p) = style.icon_position {
        items.push(format!("Icon position: {}", p.as_str()));
    }
    if let Some(m) = style.metadata {
        items.push(format!("Metadata: {}", shown(m)));
    }
    if let Some(d) = style.description {
        items.push(format!("Description: {}", shown(d)));
    }
    items.extend(
        style
            .properties
            .iter()
            .flatten()
            .map(|(k, v)| format!("{k}: {v}")),
    );
    items
}

/// What a relationship style sets beyond the table's columns, each as "Name: value", and its
/// properties.
pub(super) fn relationship_extras(style: &RelationshipStyle) -> Vec<String> {
    let mut items = Vec::new();
    if let Some(d) = style.dashed {
        items.push(format!("Dashed: {}", yes_no(d)));
    }
    if let Some(j) = style.jump {
        items.push(format!("Jump: {}", yes_no(j)));
    }
    if let Some(v) = style.font_size {
        items.push(format!("Font size: {v}"));
    }
    if let Some(v) = style.width {
        items.push(format!("Width: {v}"));
    }
    if let Some(v) = style.position {
        items.push(format!("Position: {v}%"));
    }
    if let Some(v) = style.opacity {
        items.push(format!("Opacity: {v}%"));
    }
    if let Some(m) = style.metadata {
        items.push(format!("Metadata: {}", shown(m)));
    }
    if let Some(d) = style.description {
        items.push(format!("Description: {}", shown(d)));
    }
    items.extend(
        style
            .properties
            .iter()
            .flatten()
            .map(|(k, v)| format!("{k}: {v}")),
    );
    items
}

/// The Other column's cell: each extra, one a line, small and muted.
pub(super) fn extras_cell(ui: &mut Ui, extras: &[String]) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if extras.is_empty() {
            line(ui, |ui| ui.label(RichText::new("—").weak()));
        }
        // The first level with the row's fields, the others close under it.
        if !extras.is_empty() {
            let height = ui.text_style_height(&egui::TextStyle::Small);
            ui.add_space(((LINE - height) / 2.0).max(0.0));
        }
        for item in extras {
            ui.add(egui::Label::new(RichText::new(item).weak().small()).extend());
        }
    });
}

/// A relationship style's line thickness, in pixels: while editing, a number from 1 to 20;
/// else the number, or a dash when it's unset. Returns the thickness changed to.
pub(super) fn thickness_field(ui: &mut Ui, editable: bool, current: Option<f64>) -> Option<f64> {
    if !editable {
        ui.label(current.map_or_else(|| "—".to_owned(), |t| format!("{t}")));
        return None;
    }
    let mut thickness = current.unwrap_or(2.0);
    let drag = ui.add(
        egui::DragValue::new(&mut thickness)
            .range(1.0..=20.0)
            .speed(0.25)
            .fixed_decimals(0),
    );
    drag.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, "Thickness"));
    (drag.changed() && Some(thickness) != current).then_some(thickness)
}

#[cfg(test)]
mod tests {
    use super::normalize_hex;

    #[test]
    fn hex_codes_are_written_in_full_lower_case() {
        assert_eq!(normalize_hex("#ABCDEF").as_deref(), Some("#abcdef"));
        assert_eq!(normalize_hex(" abc ").as_deref(), Some("#aabbcc"));
        assert_eq!(normalize_hex("#12345"), None);
        assert_eq!(normalize_hex("#ggg"), None);
    }
}
