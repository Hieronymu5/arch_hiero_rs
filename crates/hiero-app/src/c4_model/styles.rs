//! The Styles tab: how a C4 model's views are drawn: its element and relationship styles, by
//! tag, which Structurizr applies a later tag's over an earlier's, and an element style's
//! opacity and icon, uploaded as an image. Read-only until Edit, when the toolbar loads the default styles, or
//! removes them all. Whether the views are compact,
//! and how thick their lines are, is in Settings, under Appearance. Follows the prototype's
//! `model-styles.ts`.

mod cells;

use egui::{RichText, Ui};
use hiero_editor::theme::{danger_button, page_button, row_button};
use hiero_editor::widgets::{icon_field, panel_title};
use hiero_structurizr::Workspace;
use hiero_structurizr::model::styles::{
    StyleKey, element_styles, relationship_styles, tagged_count, tags_in_use,
    with_default_element_styles, with_element_style, with_relationship_style,
};
use hiero_structurizr::workspace::{ColorScheme, ElementStyle, RelationshipStyle};

use super::ModelEditor;
use cells::{
    LINE, ROW_GAP, UNSET, cell, color_cell, element_extras, extras_cell, first_line, line,
    line_select, opacity_field, relationship_extras, routing_select, row_key, row_lines,
    shape_select, tag_cell, thickness_field,
};

/// The tags in use, of relationships or of elements, that aren't in `styled`.
fn free_tags(ws: &Workspace, relationships: bool, styled: &[String]) -> Vec<String> {
    tags_in_use(ws, relationships)
        .into_iter()
        .filter(|t| !styled.contains(t))
        .collect()
}

/// A table of styles.
struct Table {
    id: egui::Id,
    /// Its columns, before Other and the one for Remove.
    headers: &'static [&'static str],
    /// Whether a style sets something beyond the columns, listed in one of its own, Other.
    other: bool,
    /// Whether each row ends with Remove.
    editing: bool,
}

impl Table {
    /// Shows `styles`, each drawn by `row`, with a line between them, or None. Returns what the
    /// last row changed made of the workspace.
    fn show<S>(
        &self,
        ui: &mut Ui,
        styles: &[S],
        mut row: impl FnMut(&mut Ui, &S) -> Option<Workspace>,
    ) -> Option<Workspace> {
        if styles.is_empty() {
            ui.label(RichText::new("None").weak());
        }
        let mut next = None;
        ui.scope(|ui| {
            if styles.is_empty() {
                return;
            }
            // Where each row after the first starts, for a line between it and the one above.
            let mut ys: Vec<f32> = Vec::new();
            let columns = self.headers.len() + usize::from(self.other) + usize::from(self.editing);
            let grid = egui::Grid::new(self.id)
                .num_columns(columns)
                .spacing([14.0, ROW_GAP])
                .show(ui, |ui| {
                    for header in self.headers {
                        ui.label(RichText::new(*header).strong());
                    }
                    if self.other {
                        ui.label(RichText::new("Other").strong());
                    }
                    if self.editing {
                        ui.label("");
                    }
                    ui.end_row();
                    ys.push(ui.cursor().top() - ROW_GAP / 2.0);
                    for style in styles {
                        if let Some(changed) = row(ui, style) {
                            next = Some(changed);
                        }
                        ui.end_row();
                        ys.push(ui.cursor().top() - ROW_GAP / 2.0);
                    }
                });
            ys.pop();
            row_lines(ui, grid.response.rect, &ys);
        });
        next
    }
}

/// An element style's background, border, and text colours, stacked in one column. Returns the
/// style with one changed.
fn element_colors(
    ui: &mut Ui,
    id: egui::Id,
    style: &ElementStyle,
    enabled: bool,
) -> Option<ElementStyle> {
    let mut changed = None;
    // The background, border, and text colours, stacked in one column.
    ui.vertical(|ui| {
        for (field, label, value) in [
            ("background", "Background", &style.background),
            ("stroke", "Border", &style.stroke),
            ("color", "Text", &style.color),
        ] {
            let picked = line(ui, |ui| {
                // Its name, then its swatch and code, on one line.
                ui.allocate_ui_with_layout(
                    egui::vec2(96.0, LINE),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(96.0);
                        ui.label(label);
                    },
                );
                color_cell(
                    ui,
                    id.with(field),
                    &format!(
                        "{}-{field}",
                        row_key(style.tag.as_str(), style.color_scheme)
                    ),
                    field,
                    value.as_deref(),
                    UNSET,
                    enabled,
                )
            });
            if let Some(picked) = picked {
                let mut s = style.clone();
                match field {
                    "background" => s.background = picked,
                    "stroke" => s.stroke = picked,
                    _ => s.color = picked,
                }
                changed = Some(s);
            }
        }
    });
    changed
}

impl ModelEditor {
    /// The Styles tab: the table of element styles, then of relationship styles.
    pub(super) fn styles_ui(&mut self, ui: &mut Ui) {
        hiero_editor::theme::form_style(ui);
        panel_title(ui, "Element Styles");
        let elements = self.element_styles_ui(ui);
        ui.add_space(16.0);
        panel_title(ui, "Relationship Styles");
        let relationships = self.relationship_styles_ui(ui);
        if let Some(next) = relationships.or(elements) {
            self.commit(next, None);
        }
    }

    /// The element styles, and while editing, a tag to add one for. Returns the workspace as
    /// what was changed leaves it.
    fn element_styles_ui(&self, ui: &mut Ui) -> Option<Workspace> {
        let ws = &self.workspace;
        let styles = element_styles(ws);
        let table = Table {
            id: self.salt.with("element-styles"),
            headers: &["Tag", "Shape", "Color", "Border line", "Opacity", "Icon"],
            other: styles.iter().any(|s| !element_extras(s).is_empty()),
            editing: !self.viewing,
        };
        let mut next = table.show(ui, &styles, |ui, style| {
            self.element_style_row(ui, style, table.other)
        });
        if !self.viewing {
            let styled: Vec<String> = styles.iter().map(|s| s.tag.clone()).collect();
            if let Some(tag) = self.add_style_ui(ui, "element", &free_tags(ws, false, &styled)) {
                let key = StyleKey::tag(&tag);
                let style = ElementStyle {
                    tag,
                    ..ElementStyle::default()
                };
                next = Some(with_element_style(ws, &key, Some(style)));
            }
        }
        next
    }

    /// An element style's row, with what it sets beyond the columns when `other` is shown.
    fn element_style_row(
        &self,
        ui: &mut Ui,
        style: &ElementStyle,
        other: bool,
    ) -> Option<Workspace> {
        let (ws, enabled) = (&self.workspace, !self.viewing);
        let key = StyleKey {
            tag: style.tag.clone(),
            color_scheme: style.color_scheme,
        };
        // A tag can have a style for each colour scheme, so the scheme is in the id too.
        let id = self.salt.with((
            "element-style",
            &style.tag,
            style.color_scheme.map(ColorScheme::as_str),
        ));
        let count = tagged_count(ws, false, &style.tag);
        tag_cell(
            ui,
            &style.tag,
            style.color_scheme.map(ColorScheme::as_str),
            count,
            "element",
        );
        let mut changed: Option<ElementStyle> = None;
        if let Some(shape) = cell(ui, enabled, |ui, editable| {
            shape_select(ui, id.with("shape"), style.shape, editable)
        }) {
            changed = Some(ElementStyle {
                shape,
                ..style.clone()
            });
        }
        if let Some(s) = element_colors(ui, id, style, enabled) {
            changed = Some(s);
        }
        if let Some(border) = cell(ui, enabled, |ui, editable| {
            line_select(ui, id.with("border"), style.border, editable)
        }) {
            changed = Some(ElementStyle {
                border,
                ..style.clone()
            });
        }
        if let Some(opacity) = cell(ui, enabled, |ui, editable| {
            opacity_field(ui, editable, style.opacity)
        }) {
            changed = Some(ElementStyle {
                opacity,
                ..style.clone()
            });
        }
        if let Some(icon) = cell(ui, enabled, |ui, editable| {
            icon_field(
                ui,
                id.with("icon"),
                style.icon.as_deref(),
                editable,
                &style.tag,
            )
        }) {
            changed = Some(ElementStyle {
                icon,
                ..style.clone()
            });
        }
        if other {
            extras_cell(ui, &element_extras(style));
        }
        let remove = enabled && first_line(ui, 0.0, |ui| row_button(ui, "Remove").clicked());
        (changed.is_some() || remove).then(|| with_element_style(ws, &key, changed))
    }

    /// The relationship styles, and while editing, a tag to add one for. Returns the workspace
    /// as what was changed leaves it.
    fn relationship_styles_ui(&self, ui: &mut Ui) -> Option<Workspace> {
        let ws = &self.workspace;
        let styles = relationship_styles(ws);
        let table = Table {
            id: self.salt.with("relationship-styles"),
            headers: &["Tag", "Color", "Line", "Thickness", "Routing"],
            other: styles.iter().any(|s| !relationship_extras(s).is_empty()),
            editing: !self.viewing,
        };
        let mut next = table.show(ui, &styles, |ui, style| {
            self.relationship_style_row(ui, style, table.other)
        });
        if !self.viewing {
            let styled: Vec<String> = styles.iter().map(|s| s.tag.clone()).collect();
            let free = free_tags(ws, true, &styled);
            if let Some(tag) = self.add_style_ui(ui, "relationship", &free) {
                let key = StyleKey::tag(&tag);
                let style = RelationshipStyle {
                    tag,
                    ..RelationshipStyle::default()
                };
                next = Some(with_relationship_style(ws, &key, Some(style)));
            }
        }
        next
    }

    /// A relationship style's row, with what it sets beyond the columns when `other` is shown.
    fn relationship_style_row(
        &self,
        ui: &mut Ui,
        style: &RelationshipStyle,
        other: bool,
    ) -> Option<Workspace> {
        let (ws, enabled) = (&self.workspace, !self.viewing);
        let key = StyleKey {
            tag: style.tag.clone(),
            color_scheme: style.color_scheme,
        };
        let id = self.salt.with((
            "relationship-style",
            &style.tag,
            style.color_scheme.map(ColorScheme::as_str),
        ));
        let count = tagged_count(ws, true, &style.tag);
        tag_cell(
            ui,
            &style.tag,
            style.color_scheme.map(ColorScheme::as_str),
            count,
            "relationship",
        );
        let mut changed: Option<RelationshipStyle> = None;
        let picked = ui
            .vertical(|ui| {
                line(ui, |ui| {
                    ui.label("Line and text");
                    color_cell(
                        ui,
                        id.with("color"),
                        &format!("{}-line", row_key(style.tag.as_str(), style.color_scheme)),
                        "color",
                        style.color.as_deref(),
                        "#707070",
                        enabled,
                    )
                })
            })
            .inner;
        if let Some(picked) = picked {
            changed = Some(RelationshipStyle {
                color: picked,
                ..style.clone()
            });
        }
        if let Some(line) = cell(ui, enabled, |ui, editable| {
            line_select(ui, id.with("line"), style.style, editable)
        }) {
            changed = Some(RelationshipStyle {
                style: line,
                ..style.clone()
            });
        }
        if let Some(thickness) = cell(ui, enabled, |ui, editable| {
            thickness_field(ui, editable, style.thickness)
        }) {
            changed = Some(RelationshipStyle {
                thickness: Some(thickness),
                ..style.clone()
            });
        }
        let routing = cell(ui, enabled, |ui, editable| {
            routing_select(ui, id.with("routing"), style.routing, editable)
        });
        if let Some(r) = routing {
            changed = Some(RelationshipStyle {
                routing: r,
                ..style.clone()
            });
        }
        if other {
            extras_cell(ui, &relationship_extras(style));
        }
        let remove = enabled && first_line(ui, 0.0, |ui| row_button(ui, "Remove").clicked());
        (changed.is_some() || remove).then(|| with_relationship_style(ws, &key, changed))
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
