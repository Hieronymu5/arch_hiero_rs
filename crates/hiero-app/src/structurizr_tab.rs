//! A C4 diagram's own settings on its Settings page: Compact, on Appearance, and the Structurizr
//! tab, which says how the diagram is exported as a Structurizr view: its key, a deployment
//! diagram's environment, the system or container it's of, and its automatic layout. Each left
//! blank is worked out from the diagram on export. They're kept in the diagram's `fields`.

use egui::{RichText, Ui};
use hiero_editor::fonts;
use hiero_editor::theme::{field_label, form_style};
use serde_json::Value;

use crate::app::{App, scope_label};
use crate::ui_controls::error_text;

/// The directions an automatic layout can run, as Structurizr names them, and their labels.
const DIRECTIONS: [(&str, &str); 4] = [
    ("TopBottom", "Top to bottom"),
    ("BottomTop", "Bottom to top"),
    ("LeftRight", "Left to right"),
    ("RightLeft", "Right to left"),
];

impl App {
    /// Compact, on a C4 diagram's Appearance tab.
    pub fn compact_field(&mut self, ui: &mut Ui) {
        ui.add_space(14.0);
        field_label(ui, "Compact", false);
        ui.label(
            RichText::new(
                "Leaves out descriptions, and draws names, technologies, and relationships’ text larger, so the diagram reads at a glance.",
            )
            .weak(),
        );
        ui.checkbox(&mut self.form.c4.compact, "Compact");
    }

    /// The Structurizr tab of a C4 diagram's Settings page.
    pub fn structurizr_tab(&mut self, ui: &mut Ui) {
        ui.heading(RichText::new("Structurizr").font(fonts::bold(18.0)));
        ui.label(
            RichText::new(
                "How the diagram is exported as a Structurizr view. Left blank, each is worked out from the diagram.",
            )
            .weak(),
        );
        ui.add_space(8.0);
        form_style(ui);
        let subtype = self.form.subtype.clone().unwrap_or_default();
        let elements: Vec<(String, String)> = self
            .open
            .as_ref()
            .map(|open| {
                let ofs_containers = subtype == "component";
                open.record
                    .content
                    .elements
                    .iter()
                    .filter(|e| {
                        let boundary_type = e.props.get("boundaryType").and_then(Value::as_str);
                        if ofs_containers {
                            e.kind == "container"
                                || (e.kind == "boundary" && boundary_type == Some("container"))
                        } else {
                            e.kind == "system" || (e.kind == "boundary" && boundary_type.is_none())
                        }
                    })
                    .map(|e| (e.id.0.clone(), e.label.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let form = &mut self.form.c4;
        field_label(ui, "View key", false);
        ui.add(egui::TextEdit::singleline(&mut form.key).desired_width(260.0));
        ui.label(
            RichText::new(
                "Letters, digits, hyphens and underscores. A workspace's layout is matched to its views by their keys. Left blank, it's made from the diagram's name.",
            )
            .weak()
            .small(),
        );
        if let Some(problem) = form.key_problem() {
            ui.label(error_text(ui, &problem));
        }
        if subtype == "deployment" {
            ui.add_space(8.0);
            field_label(ui, "Environment", false);
            ui.add(egui::TextEdit::singleline(&mut form.environment).desired_width(260.0));
            ui.label(
                RichText::new("Such as Live. Left blank, it's taken from the diagram's name.")
                    .weak()
                    .small(),
            );
            if let Some(problem) = form.environment_problem() {
                ui.label(error_text(ui, &problem));
            }
        }
        if let Some(label) = scope_label(&subtype) {
            ui.add_space(8.0);
            field_label(ui, label, false);
            let chosen = form
                .scope
                .as_ref()
                .and_then(|id| elements.iter().find(|(e, _)| e == id))
                .map_or("Worked out from its boundaries", |(_, name)| name.as_str());
            egui::ComboBox::from_id_salt("view-scope")
                .width(260.0)
                .selected_text(chosen)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut form.scope, None, "Worked out from its boundaries");
                    for (id, name) in &elements {
                        ui.selectable_value(&mut form.scope, Some(id.clone()), name);
                    }
                });
            ui.label(RichText::new("The element the view is of.").weak().small());
        }
        ui.add_space(12.0);
        field_label(ui, "Automatic layout", false);
        ui.checkbox(
            &mut form.lays_out,
            "Lays itself out in Structurizr, which Auto Arrange here follows",
        );
        if form.lays_out {
            ui.add_space(6.0);
            field_label(ui, "Direction", false);
            let chosen = DIRECTIONS
                .iter()
                .find(|(v, _)| *v == form.direction)
                .map_or("Top to bottom", |(_, l)| l);
            egui::ComboBox::from_id_salt("view-direction")
                .width(260.0)
                .selected_text(chosen)
                .show_ui(ui, |ui| {
                    for (value, label) in DIRECTIONS {
                        ui.selectable_value(&mut form.direction, value.to_owned(), label);
                    }
                });
            for (label, which) in [
                ("Gap between ranks", 0),
                ("Gap between elements in a rank", 1),
            ] {
                ui.add_space(6.0);
                field_label(ui, label, false);
                let typed = if which == 0 {
                    &mut form.rank_separation
                } else {
                    &mut form.node_separation
                };
                ui.add(
                    egui::TextEdit::singleline(typed)
                        .desired_width(120.0)
                        .hint_text("300"),
                );
                let typed = typed.clone();
                if let Some(problem) = form.gap_problem(&typed) {
                    ui.label(error_text(ui, &problem));
                }
            }
        }
    }
}
