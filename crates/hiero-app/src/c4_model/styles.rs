//! The Styles tab: how a C4 model's views are drawn: its element and relationship styles, by
//! tag, which Structurizr applies a later tag's over an earlier's, and an element style's
//! opacity and icon, uploaded as an image. Read-only until Edit, when the toolbar loads the default styles, or
//! removes them all. Whether the views are compact,
//! and how thick their lines are, is in Settings, under Appearance. Follows the prototype's
//! `model-styles.ts`.

use egui::{RichText, Ui};
use hiero_core::structurizr::Workspace;
use hiero_core::structurizr::model::styles::{
    StyleKey, element_styles, relationship_styles, tagged_count, tags_in_use,
    with_default_element_styles, with_element_style, with_relationship_style,
};
use hiero_core::structurizr::workspace::{
    ElementStyle, LineStyle, RelationshipStyle, Routing, Shape,
};
use hiero_editor::theme::{danger_button, page_button, row_button};
use hiero_editor::widgets::{color_swatch, icon_field, panel_title, shown_color};

use super::ModelEditor;

/// The colour a style's swatch shows when it sets none.
const UNSET: &str = "#ffffff";

/// A style's shape: a select while editing, else its name, or a dash when it's unset.
fn shape_select(
    ui: &mut Ui,
    id: egui::Id,
    current: Option<Shape>,
    editable: bool,
) -> Option<Option<Shape>> {
    if !editable {
        ui.label(current.map_or("—", Shape::as_str));
        return None;
    }
    let mut changed = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(current.map_or("—", Shape::as_str))
        .width(170.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(current.is_none(), "—").clicked() && current.is_some() {
                changed = Some(None);
            }
            for text in Shape::VALUES {
                let shape = Shape::parse(text);
                if ui.selectable_label(current == shape, *text).clicked() && current != shape {
                    changed = Some(shape);
                }
            }
        });
    changed
}

/// A style's border line: a select while editing, else its name, or a dash when it's unset.
fn line_select(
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

/// How wide a hex code's field is.
const HEX_WIDTH: f32 = 76.0;

/// `#rgb`, `rgb`, `#rrggbb`, or `rrggbb` as lower-case `#rrggbb`; nothing for anything else.
fn normalize_hex(raw: &str) -> Option<String> {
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
fn color_cell(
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
            match current {
                Some(hex) => ui.label(RichText::new(hex).monospace()),
                None => ui.label("—"),
            };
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
        let edit = ui.add_sized(
            egui::vec2(HEX_WIDTH, ui.spacing().interact_size.y),
            egui::TextEdit::singleline(&mut text)
                .id(text_id.with("edit"))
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
fn static_swatch(ui: &mut Ui, hex: &str) {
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
fn opacity_field(ui: &mut Ui, editable: bool, current: Option<f64>) -> Option<Option<f64>> {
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

impl ModelEditor {
    #[allow(clippy::too_many_lines)]
    pub(super) fn styles_ui(&mut self, ui: &mut Ui) {
        hiero_editor::theme::form_style(ui);
        let ws = self.workspace.clone();
        let mut next: Option<Workspace> = None;
        let enabled = !self.viewing;

        panel_title(ui, "Element Styles");
        let styles = element_styles(&ws);
        if styles.is_empty() {
            ui.label(RichText::new("None: every element is drawn as its kind is.").weak());
        }
        ui.scope(|ui| {
            if styles.is_empty() {
                return;
            }
            egui::Grid::new(self.salt.with("element-styles"))
                .num_columns(if enabled { 9 } else { 8 })
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    for header in [
                        "Tag",
                        "Shape",
                        "Background",
                        "Border",
                        "Text",
                        "Border style",
                        "Opacity",
                        "Icon",
                    ] {
                        ui.label(RichText::new(header).strong());
                    }
                    if enabled {
                        ui.label("");
                    }
                    ui.end_row();
                    for style in &styles {
                        let key = StyleKey {
                            tag: style.tag.clone(),
                            color_scheme: style.color_scheme,
                        };
                        let id = self.salt.with(("element-style", &style.tag));
                        let count = tagged_count(&ws, false, &style.tag);
                        let scheme = style
                            .color_scheme
                            .map(|s| format!(" ({})", s.as_str()))
                            .unwrap_or_default();
                        ui.label(format!("{}{scheme}", style.tag))
                            .on_hover_text(format!("{count} elements have this tag"));
                        let mut changed: Option<ElementStyle> = None;
                        if let Some(shape) =
                            shape_select(ui, id.with("shape"), style.shape, enabled)
                        {
                            changed = Some(ElementStyle {
                                shape,
                                ..style.clone()
                            });
                        }
                        for (field, value) in [
                            ("background", &style.background),
                            ("stroke", &style.stroke),
                            ("color", &style.color),
                        ] {
                            if let Some(picked) = color_cell(
                                ui,
                                id.with(field),
                                &format!("{}-{field}", style.tag),
                                field,
                                value.as_deref(),
                                UNSET,
                                enabled,
                            ) {
                                let mut s = style.clone();
                                match field {
                                    "background" => s.background = picked,
                                    "stroke" => s.stroke = picked,
                                    _ => s.color = picked,
                                }
                                changed = Some(s);
                            }
                        }
                        if let Some(border) =
                            line_select(ui, id.with("border"), style.border, enabled)
                        {
                            changed = Some(ElementStyle {
                                border,
                                ..style.clone()
                            });
                        }
                        if let Some(opacity) = opacity_field(ui, enabled, style.opacity) {
                            changed = Some(ElementStyle {
                                opacity,
                                ..style.clone()
                            });
                        }
                        if let Some(icon) = icon_field(
                            ui,
                            id.with("icon"),
                            style.icon.as_deref(),
                            enabled,
                            &style.tag,
                        ) {
                            changed = Some(ElementStyle {
                                icon,
                                ..style.clone()
                            });
                        }
                        if enabled && row_button(ui, "Remove").clicked() {
                            next = Some(with_element_style(&ws, &key, None));
                        }
                        if let Some(s) = changed {
                            next = Some(with_element_style(&ws, &key, Some(s)));
                        }
                        ui.end_row();
                    }
                });
        });
        if enabled {
            let styled: Vec<String> = styles.iter().map(|s| s.tag.clone()).collect();
            let free: Vec<String> = tags_in_use(&ws, false)
                .into_iter()
                .filter(|t| !styled.contains(t))
                .collect();
            if let Some(tag) = self.add_style_ui(ui, "element", &free) {
                next = Some(with_element_style(
                    &ws,
                    &StyleKey::tag(&tag),
                    Some(ElementStyle {
                        tag,
                        ..ElementStyle::default()
                    }),
                ));
            }
        }

        ui.add_space(16.0);
        panel_title(ui, "Relationship Styles");
        let styles = relationship_styles(&ws);
        if styles.is_empty() {
            ui.label(RichText::new("None: every relationship is drawn the same.").weak());
        }
        ui.scope(|ui| {
            if styles.is_empty() {
                return;
            }
            egui::Grid::new(self.salt.with("relationship-styles"))
                .num_columns(if enabled { 5 } else { 4 })
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    for header in ["Tag", "Color", "Dashed", "Routing"] {
                        ui.label(RichText::new(header).strong());
                    }
                    if enabled {
                        ui.label("");
                    }
                    ui.end_row();
                    for style in &styles {
                        let key = StyleKey {
                            tag: style.tag.clone(),
                            color_scheme: style.color_scheme,
                        };
                        let id = self.salt.with(("relationship-style", &style.tag));
                        ui.label(&style.tag);
                        let mut changed: Option<RelationshipStyle> = None;
                        if let Some(picked) = color_cell(
                            ui,
                            id.with("color"),
                            &format!("{}-line", style.tag),
                            "color",
                            style.color.as_deref(),
                            "#707070",
                            enabled,
                        ) {
                            changed = Some(RelationshipStyle {
                                color: picked,
                                ..style.clone()
                            });
                        }
                        let mut dashed =
                            style.dashed.unwrap_or(false) || style.style == Some(LineStyle::Dashed);
                        if !enabled {
                            ui.label(if dashed { "Yes" } else { "No" });
                        } else if ui.checkbox(&mut dashed, "").changed() {
                            changed = Some(RelationshipStyle {
                                dashed: Some(dashed),
                                style: None,
                                ..style.clone()
                            });
                        }
                        let mut routing = None;
                        if enabled {
                            egui::ComboBox::from_id_salt(id.with("routing"))
                                .selected_text(style.routing.map_or("—", Routing::as_str))
                                .width(110.0)
                                .show_ui(ui, |ui| {
                                    for text in Routing::VALUES {
                                        let r = Routing::parse(text);
                                        if ui.selectable_label(style.routing == r, *text).clicked()
                                        {
                                            routing = Some(r);
                                        }
                                    }
                                });
                        } else {
                            ui.label(style.routing.map_or("—", Routing::as_str));
                        }
                        if let Some(r) = routing {
                            changed = Some(RelationshipStyle {
                                routing: r,
                                ..style.clone()
                            });
                        }
                        if enabled && row_button(ui, "Remove").clicked() {
                            next = Some(with_relationship_style(&ws, &key, None));
                        }
                        if let Some(s) = changed {
                            next = Some(with_relationship_style(&ws, &key, Some(s)));
                        }
                        ui.end_row();
                    }
                });
        });
        if enabled {
            let styled: Vec<String> = styles.iter().map(|s| s.tag.clone()).collect();
            let free: Vec<String> = tags_in_use(&ws, true)
                .into_iter()
                .filter(|t| !styled.contains(t))
                .collect();
            if let Some(tag) = self.add_style_ui(ui, "relationship", &free) {
                next = Some(with_relationship_style(
                    &ws,
                    &StyleKey::tag(&tag),
                    Some(RelationshipStyle {
                        tag,
                        ..RelationshipStyle::default()
                    }),
                ));
            }
        }
        if let Some(next) = next {
            self.commit(next, None);
        }
    }

    /// While the styles are edited, on the toolbar: Load Default Styles, and Remove All
    /// Styles when there are some.
    pub(super) fn styles_toolbar(&mut self, ui: &mut Ui) {
        let ws = &self.workspace;
        let mut next = None;
        if page_button(ui, "Load Default Styles", false)
            .on_hover_text("Add default styles for common C4 elements and containers")
            .clicked()
        {
            next = Some(with_default_element_styles(ws));
        }
        if !(element_styles(ws).is_empty() && relationship_styles(ws).is_empty())
            && danger_button(ui, "Remove All Styles")
                .on_hover_text("Draw every element and relationship as its kind is")
                .clicked()
        {
            let mut cleared = ws.clone();
            if let Some(configuration) = cleared
                .views
                .as_mut()
                .and_then(|v| v.configuration.as_mut())
            {
                configuration.styles = None;
            }
            next = Some(cleared);
        }
        if let Some(next) = next {
            self.commit(next, None);
        }
    }

    /// A tag to add a style for, of those used and not yet styled, or typed.
    fn add_style_ui(&self, ui: &mut Ui, kind: &str, free: &[String]) -> Option<String> {
        let id = self.salt.with(("add-style", kind));
        let mut tag: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let mut added = None;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(id.with("tags"))
                .selected_text(if tag.is_empty() {
                    "Tag…"
                } else {
                    tag.as_str()
                })
                .width(200.0)
                .show_ui(ui, |ui| {
                    for t in free {
                        if ui.selectable_label(*t == tag, t).clicked() {
                            tag.clone_from(t);
                        }
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut tag)
                    .hint_text("or type a tag")
                    .desired_width(160.0),
            );
            if ui
                .add_enabled_ui(!tag.trim().is_empty(), |ui| {
                    page_button(ui, "Add Style", false)
                })
                .inner
                .clicked()
            {
                added = Some(tag.trim().to_owned());
                tag.clear();
            }
        });
        ui.data_mut(|d| d.insert_temp(id, tag));
        added
    }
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
