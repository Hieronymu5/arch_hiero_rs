//! The Add Diagram and Settings pages.

use egui::{RichText, Ui};
use hiero_core::model::{
    DiagramId, DiagramTypeId, LineWeight, validate_description, validate_name,
};
use hiero_editor::fonts;
use hiero_editor::theme::{
    choice_button, field_label, form_style, page_button, palette, row_button,
};
use hiero_editor::widgets::{color_swatch, icon_packs_field};

use super::error_text;
use super::grid::ruled_grid;
use crate::app::{App, DetailsTab, Page};
use crate::format::date;
use crate::format_bar::scheme_picker;

impl App {
    fn details_fields(&mut self, ui: &mut Ui, adding: bool) -> bool {
        const FIELD_GAP: f32 = 14.0;
        let tried = self.form.tried;
        form_style(ui);
        let mut hint = egui::text::LayoutJob::default();
        let weak = egui::TextFormat::simple(
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().weak_text_color(),
        );
        hint.append("Fields marked ", 0.0, weak.clone());
        hint.append(
            "*",
            0.0,
            egui::TextFormat {
                color: palette(ui).error,
                ..weak.clone()
            },
        );
        hint.append(" are required.", 0.0, weak);
        ui.label(hint);
        ui.add_space(FIELD_GAP);
        field_label(ui, "Name", true);
        let name = ui.add(egui::TextEdit::singleline(&mut self.form.name).desired_width(420.0));
        // The cursor starts in the Name field on the Add diagram page.
        if std::mem::take(&mut self.form.focus_name) {
            name.request_focus();
        }
        let name_ok = validate_name(&self.form.name);
        if let (true, Err(message)) = (tried, name_ok) {
            ui.label(error_text(ui, message));
        }
        ui.add_space(FIELD_GAP);
        field_label(ui, "Type", adding);
        if adding {
            let selected = self
                .form
                .diagram_type
                .map_or("Select a diagram type", DiagramTypeId::label);
            let before = self.form.diagram_type;
            egui::ComboBox::from_id_salt("diagram-type")
                .selected_text(selected)
                .width(420.0)
                .show_ui(ui, |ui| {
                    for t in DiagramTypeId::by_label() {
                        ui.selectable_value(&mut self.form.diagram_type, Some(t), t.label());
                    }
                });
            // Another type starts at its first sub type.
            if self.form.diagram_type != before {
                self.form.subtype = None;
            }
            if tried && self.form.diagram_type.is_none() {
                ui.label(error_text(ui, "Select a diagram type."));
            }
        } else {
            ui.label(
                RichText::new(self.form.diagram_type.map_or("", DiagramTypeId::label)).strong(),
            );
        }
        // The kind of diagram within its type, such as a C4 diagram's level, which names it.
        let subtypes = self
            .form
            .diagram_type
            .map_or(&[][..], DiagramTypeId::subtypes);
        if let Some(first) = subtypes.first() {
            ui.add_space(FIELD_GAP);
            field_label(ui, "Sub type", false);
            let mut chosen = self
                .form
                .subtype
                .clone()
                .unwrap_or_else(|| first.id.to_owned());
            ui.horizontal(|ui| {
                for s in subtypes {
                    ui.radio_value(&mut chosen, s.id.to_owned(), s.label);
                }
            });
            self.form.subtype = Some(chosen);
        }
        ui.add_space(FIELD_GAP);
        field_label(ui, "Description", false);
        ui.add(
            egui::TextEdit::multiline(&mut self.form.description)
                .desired_width(420.0)
                .desired_rows(4),
        );
        let description_ok = validate_description(&self.form.description);
        if let Err(message) = description_ok {
            ui.label(error_text(ui, message));
        }
        // Settings has them on its Appearance tab.
        if adding && self.form.diagram_type == Some(DiagramTypeId::Physical) {
            ui.add_space(FIELD_GAP);
            field_label(ui, "Icon packs", false);
            icon_packs_field(ui, &mut self.form.icon_packs);
        }
        name_ok.is_ok() && description_ok.is_ok() && self.form.diagram_type.is_some()
    }

    pub fn new_page(&mut self, ui: &mut Ui) {
        ui.heading(RichText::new("Add diagram").font(fonts::bold(26.0)));
        if let Some((from, element)) = &self.form.opened_from
            && let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *from)
            && let Some(label) = open
                .record
                .content
                .elements
                .iter()
                .find(|e| e.id == *element)
                .map(|e| e.label.clone())
        {
            ui.label(format!(
                "It will be a sub diagram of {}, and “{label}” will open it.",
                open.record.meta.name
            ));
        }
        ui.add_space(8.0);
        let valid = self.details_fields(ui, true);
        if let Some(error) = &self.form.error {
            ui.label(error_text(ui, error));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if page_button(ui, "Add Diagram", true).clicked() {
                self.form.tried = true;
                if valid {
                    self.create();
                }
            }
            if page_button(ui, "Cancel", false).clicked() {
                self.go_back();
            }
        });
    }

    pub fn details_page(&mut self, ui: &mut Ui, id: &DiagramId) {
        let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *id) else {
            ui.label("This diagram doesn't exist. It may have been deleted.");
            return;
        };
        let meta = open.record.meta.clone();
        // Back, above every tab, where the diagram's page has its Back: it keeps what's changed
        // here with the diagram's other changes, which Save on the diagram saves.
        if page_button(ui, "Back", false)
            .on_hover_text("Go back to the diagram, keeping the changes until you save it")
            .clicked()
        {
            self.leave_settings();
            if !matches!(self.page, Page::Details(_)) {
                return;
            }
        }
        if let Some(error) = &self.form.error {
            ui.label(error_text(ui, error));
        }
        ui.add_space(12.0);
        // The page's sections, one at a time, chosen from the list on the left, drawn as the
        // diagram's Elements panel's items are.
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(150.0);
                for tab in DetailsTab::ALL {
                    if !tab.applies_to(meta.diagram_type) {
                        continue;
                    }
                    let chosen = self.form.tab == tab;
                    let response = choice_button(ui, tab.label(), 32.0, chosen);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, tab.label())
                    });
                    if response.clicked() {
                        self.form.tab = tab;
                    }
                }
            });
            ui.add_space(20.0);
            ui.vertical(|ui| {
                egui::ScrollArea::vertical().show(ui, |ui| match self.form.tab {
                    DetailsTab::Details => {
                        ui.heading(RichText::new("Details").font(fonts::bold(18.0)));
                        ui.add_space(4.0);
                        self.details_fields(ui, false);
                    }
                    DetailsTab::Appearance => self.appearance_tab(ui, &meta),
                    DetailsTab::SubDiagrams => {
                        ui.heading(RichText::new("Sub Diagrams").font(fonts::bold(18.0)));
                        self.sub_diagrams_section(ui, id);
                    }
                    DetailsTab::Tags => self.tags_tab(ui),
                    DetailsTab::Scenes => self.scenes_tab(ui),
                    DetailsTab::Structurizr => self.structurizr_tab(ui),
                    DetailsTab::About => {
                        ui.heading(RichText::new("About").font(fonts::bold(18.0)));
                        ui.add_space(4.0);
                        ruled_grid(ui, "about", 2, |ui, end_row| {
                            ui.label(RichText::new("Created").strong());
                            ui.label(date(&meta.created_at));
                            end_row(ui);
                            ui.label(RichText::new("Last updated").strong());
                            ui.label(date(&meta.updated_at));
                            end_row(ui);
                        });
                    }
                });
            });
        });
    }

    /// The diagram's appearance: its line thickness and colours.
    fn appearance_tab(&mut self, ui: &mut Ui, meta: &hiero_core::model::DiagramMeta) {
        ui.heading(RichText::new("Appearance").font(fonts::bold(18.0)));
        ui.add_space(4.0);
        form_style(ui);
        let ops = hiero_registry::ops(meta.diagram_type);
        if let Some(weight) = &mut self.form.line_weight {
            ui.add_space(10.0);
            field_label(ui, "Line thickness", false);
            ui.horizontal(|ui| {
                for option in LineWeight::ALL {
                    ui.radio_value(weight, option, option.label());
                }
            });
            let arrows = meta.diagram_type.arrow_noun().many_capitalized();
            ui.label(
                RichText::new(format!(
                    "The lines of elements. {arrows} keep their own thickness."
                ))
                .weak(),
            );
        }
        if matches!(
            meta.diagram_type,
            hiero_core::model::DiagramTypeId::C4 | hiero_core::model::DiagramTypeId::C4Model
        ) {
            self.compact_field(ui);
        }
        if meta.diagram_type == hiero_core::model::DiagramTypeId::Archimate {
            ui.add_space(14.0);
            field_label(ui, "Domain letters", false);
            ui.label(
                RichText::new(
                    "Shows each element's domain in its top-left corner: M, S, C, B, A, T, or I.",
                )
                .weak(),
            );
            ui.checkbox(&mut self.form.domain_letters, "Show domain letters");
        }
        if meta.diagram_type == DiagramTypeId::Physical {
            ui.add_space(14.0);
            field_label(ui, "Icon packs", false);
            icon_packs_field(ui, &mut self.form.icon_packs);
        }
        if let Some(shown) = &mut self.form.entity_attributes {
            ui.add_space(14.0);
            field_label(ui, "Entity attributes", false);
            ui.label(
                RichText::new("Lists each entity's attributes inside it, under its name.").weak(),
            );
            ui.checkbox(shown, "Show entity attributes");
        }
        if !ops.color_fields().is_empty() {
            ui.add_space(14.0);
            field_label(ui, "Colors", false);
            // A conceptual diagram's colours can start from a scheme.
            if meta.diagram_type == hiero_core::model::DiagramTypeId::Conceptual {
                scheme_picker(ui, &mut self.form.colors);
                ui.add_space(8.0);
            }
            if ui.visuals().dark_mode {
                ui.label(
                    RichText::new(
                        "Shown as the dark canvas draws them. The picker sets the light colors they come from.",
                    )
                    .weak(),
                );
                ui.add_space(4.0);
            }
            let defaults = ops.default_colors();
            for (key, label) in ops.color_fields() {
                let current = self
                    .form
                    .colors
                    .get(*key)
                    .or_else(|| defaults.get(*key))
                    .cloned()
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    if let Some(color) = color_swatch(ui, key, label, &current) {
                        self.form.colors.insert((*key).to_owned(), color);
                    }
                    ui.label(*label);
                });
            }
            if ui.link("Use the default colors").clicked() {
                self.form.colors.clear();
            }
        }
    }

    /// The diagram's own sub diagrams, each of which can be removed, with its own: deleted when
    /// the changes are saved, and until then marked so, with Undo to keep it.
    fn sub_diagrams_section(&mut self, ui: &mut Ui, id: &DiagramId) {
        let children = match self.store.children(id) {
            Ok(children) => children,
            Err(e) => {
                ui.add_space(14.0);
                ui.label(error_text(
                    ui,
                    &format!("The sub diagrams couldn't be loaded. {e}"),
                ));
                return;
            }
        };
        if children.is_empty() {
            ui.label("This diagram has no sub diagrams.");
            return;
        }
        ui.label(
            RichText::new(
                "Removing one deletes it, with its own sub diagrams, when the changes are saved. Elements that open it are then left with no link.",
            )
            .weak(),
        );
        ui.add_space(4.0);
        let mut remove = None;
        let mut keep = None;
        ruled_grid(ui, "sub-diagrams", 2, |ui, end_row| {
            for (child, name) in &children {
                let removal = self.form.removed.iter().find(|r| r.id == *child);
                match removal {
                    Some(removal) => {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name).weak().strikethrough());
                            let own = match removal.sub_diagrams {
                                0 => String::new(),
                                1 => ", with its sub diagram".to_owned(),
                                n => format!(", with its {n} sub diagrams"),
                            };
                            ui.label(
                                RichText::new(format!("Deleted when you save{own}"))
                                    .weak()
                                    .small(),
                            );
                        });
                        if row_button(ui, "Undo")
                            .on_hover_text(format!("Keep {name}"))
                            .clicked()
                        {
                            keep = Some(child.clone());
                        }
                    }
                    None => {
                        ui.label(name);
                        if row_button(ui, "Remove").clicked() {
                            remove = Some((child.clone(), name.clone()));
                        }
                    }
                }
                end_row(ui);
            }
        });
        if let Some((child, name)) = remove {
            let sub_diagrams = self.store.sub_diagrams(&child).map_or(0, |s| s.len());
            self.form.removed.push(crate::app::RemovedSubDiagram {
                id: child,
                name,
                sub_diagrams,
            });
        }
        if let Some(child) = keep {
            self.form.removed.retain(|r| r.id != child);
        }
    }
}
