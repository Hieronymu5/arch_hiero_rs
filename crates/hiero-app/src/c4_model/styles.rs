//! The Styles tab: how a C4 model's views are drawn. Whether they're compact and how thick
//! their lines are, kept as properties of the workspace's view configuration, then its element
//! and relationship styles, by tag, which Structurizr applies a later tag's over an earlier's.
//! Read-only until Edit. Follows the prototype's `model-styles.ts` and `model-look.ts`.

use egui::{RichText, Ui};
use hiero_core::model::LineWeight;
use hiero_core::structurizr::Workspace;
use hiero_core::structurizr::model::display::{ModelDisplay, display_of, with_display};
use hiero_core::structurizr::model::styles::{
    StyleKey, element_styles, relationship_styles, tagged_count, tags_in_use,
    with_default_element_styles, with_element_style, with_relationship_style,
};
use hiero_core::structurizr::workspace::{
    ElementStyle, LineStyle, RelationshipStyle, Routing, Shape,
};
use hiero_editor::theme::{danger_button, field_label, page_button, row_button};
use hiero_editor::widgets::{color_swatch, heading, panel_title};

use super::ModelEditor;

/// The colour a style's swatch shows when it sets none.
const UNSET: &str = "#ffffff";

fn shape_select(ui: &mut Ui, id: egui::Id, current: Option<Shape>) -> Option<Option<Shape>> {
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

fn line_select(ui: &mut Ui, id: egui::Id, current: Option<LineStyle>) -> Option<Option<LineStyle>> {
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

impl ModelEditor {
    #[allow(clippy::too_many_lines)]
    pub(super) fn styles_ui(&mut self, ui: &mut Ui) {
        hiero_editor::theme::form_style(ui);
        let ws = self.workspace.clone();
        let mut next: Option<Workspace> = None;
        let enabled = !self.viewing;

        panel_title(ui, "Display");
        let display = display_of(&ws);
        ui.add_enabled_ui(enabled, |ui| {
            let mut compact = display.compact;
            if ui
                .checkbox(&mut compact, "Compact")
                .on_hover_text(
                    "Leave out descriptions, and draw names larger, so a view reads at a glance",
                )
                .changed()
            {
                next = Some(with_display(&ws, ModelDisplay { compact, ..display }));
            }
            ui.add_space(6.0);
            field_label(ui, "Line weight", false);
            ui.horizontal(|ui| {
                for weight in LineWeight::ALL {
                    if ui
                        .radio(display.line_weight == weight, weight.label())
                        .clicked()
                        && display.line_weight != weight
                    {
                        next = Some(with_display(
                            &ws,
                            ModelDisplay {
                                line_weight: weight,
                                ..display
                            },
                        ));
                    }
                }
            });
        });

        ui.add_space(16.0);
        ui.horizontal(|ui| {
            panel_title(ui, "Element Styles");
            if enabled
                && page_button(ui, "Load Default Styles", false)
                    .on_hover_text("Add default styles for common C4 elements and containers")
                    .clicked()
            {
                next = Some(with_default_element_styles(&ws));
            }
        });
        let styles = element_styles(&ws);
        if styles.is_empty() {
            ui.label(RichText::new("None: every element is drawn as its kind is.").weak());
        }
        ui.add_enabled_ui(enabled, |ui| {
            if styles.is_empty() {
                return;
            }
            egui::Grid::new(self.salt.with("element-styles"))
                .num_columns(7)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    for header in [
                        "Tag",
                        "Shape",
                        "Background",
                        "Border",
                        "Text",
                        "Border style",
                        "",
                    ] {
                        ui.label(RichText::new(header).strong());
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
                        if let Some(shape) = shape_select(ui, id.with("shape"), style.shape) {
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
                            let shown = value.clone().unwrap_or_else(|| UNSET.to_owned());
                            if let Some(picked) =
                                color_swatch(ui, &format!("{}-{field}", style.tag), field, &shown)
                            {
                                let mut s = style.clone();
                                match field {
                                    "background" => s.background = Some(picked),
                                    "stroke" => s.stroke = Some(picked),
                                    _ => s.color = Some(picked),
                                }
                                changed = Some(s);
                            }
                        }
                        if let Some(border) = line_select(ui, id.with("border"), style.border) {
                            changed = Some(ElementStyle {
                                border,
                                ..style.clone()
                            });
                        }
                        if row_button(ui, "Remove").clicked() {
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
        ui.add_enabled_ui(enabled, |ui| {
            if styles.is_empty() {
                return;
            }
            egui::Grid::new(self.salt.with("relationship-styles"))
                .num_columns(5)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    for header in ["Tag", "Color", "Dashed", "Routing", ""] {
                        ui.label(RichText::new(header).strong());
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
                        let shown = style.color.clone().unwrap_or_else(|| "#707070".to_owned());
                        if let Some(picked) =
                            color_swatch(ui, &format!("{}-line", style.tag), "color", &shown)
                        {
                            changed = Some(RelationshipStyle {
                                color: Some(picked),
                                ..style.clone()
                            });
                        }
                        let mut dashed =
                            style.dashed.unwrap_or(false) || style.style == Some(LineStyle::Dashed);
                        if ui.checkbox(&mut dashed, "").changed() {
                            changed = Some(RelationshipStyle {
                                dashed: Some(dashed),
                                style: None,
                                ..style.clone()
                            });
                        }
                        let mut routing = None;
                        egui::ComboBox::from_id_salt(id.with("routing"))
                            .selected_text(style.routing.map_or("—", Routing::as_str))
                            .width(110.0)
                            .show_ui(ui, |ui| {
                                for text in Routing::VALUES {
                                    let r = Routing::parse(text);
                                    if ui.selectable_label(style.routing == r, *text).clicked() {
                                        routing = Some(r);
                                    }
                                }
                            });
                        if let Some(r) = routing {
                            changed = Some(RelationshipStyle {
                                routing: r,
                                ..style.clone()
                            });
                        }
                        if row_button(ui, "Remove").clicked() {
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
            ui.add_space(16.0);
            if !element_styles(&ws).is_empty()
                && danger_button(ui, "Remove All Styles")
                    .on_hover_text("Draw every element and relationship as its kind is")
                    .clicked()
            {
                let mut cleared = ws.clone();
                if let Some(styles) = cleared
                    .views
                    .as_mut()
                    .and_then(|v| v.configuration.as_mut())
                {
                    styles.styles = None;
                }
                next = Some(cleared);
            }
        }
        if let Some(next) = next {
            self.commit(next, None);
        }
        let _ = heading;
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
