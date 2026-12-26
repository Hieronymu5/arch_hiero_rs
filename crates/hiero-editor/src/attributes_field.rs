//! The Properties panel's list of a conceptual entity's or a database table's attributes.

use egui::Ui;
use hiero_core::entity_attributes::{EntityAttribute, problem, tidy};

use crate::widgets;

/// An entity's or a table's attributes, in order: for each, its name and type side by side, with
/// `keys` whether it's a primary or a foreign key, Required, buttons that move it up and down,
/// and Remove; then Add Attribute. What's typed is kept as a draft, and the attributes change
/// whenever it can be kept: a row with no name, no type, and nothing ticked is left out, and any
/// other needs a name. Returns the new attributes when they change.
pub fn attributes_field(
    ui: &mut Ui,
    id: egui::Id,
    current: &[EntityAttribute],
    keys: bool,
) -> Option<Vec<EntityAttribute>> {
    ui.add_space(5.0);
    widgets::properties_heading(ui, "Attributes");
    let mut rows: Vec<EntityAttribute> = ui
        .data(|d| d.get_temp(id))
        .filter(|draft: &Vec<EntityAttribute>| {
            // A draft that could be kept but isn't what the entity has, such as after Undo, is
            // forgotten.
            problem(draft).is_some() || tidy(draft.clone()) == current
        })
        .unwrap_or_else(|| current.to_vec());
    let mut changed = false;
    let mut moved: Option<(usize, usize)> = None;
    let mut removed = None;
    let count = rows.len();
    for (i, row) in rows.iter_mut().enumerate() {
        let number = i + 1;
        let shown = if row.name.trim().is_empty() {
            number.to_string()
        } else {
            row.name.trim().to_owned()
        };
        ui.group(|ui| {
            ui.columns(2, |columns| {
                let mut data_type = row.data_type.clone().unwrap_or_default();
                for (column, label, text, hint) in [
                    (0, "Name", &mut row.name, "e.g. id"),
                    (1, "Type", &mut data_type, "e.g. string"),
                ] {
                    let ui = &mut columns[column];
                    widgets::label(ui, label, false);
                    let field = ui.add(
                        egui::TextEdit::singleline(text)
                            .id(id.with((i, label)))
                            .hint_text(hint)
                            .desired_width(f32::INFINITY),
                    );
                    field.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::TextInput,
                            true,
                            format!("Attribute {number} {}", label.to_lowercase()),
                        )
                    });
                    changed |= field.changed();
                }
                row.data_type = Some(data_type).filter(|t| !t.is_empty());
            });
            let mut ticks = |ui: &mut Ui| {
                if keys {
                    for (on, label, hint) in [
                        (&mut row.primary_key, "PK", "Primary key"),
                        (&mut row.foreign_key, "FK", "Foreign key"),
                    ] {
                        changed |= ui.checkbox(on, label).on_hover_text(hint).changed();
                    }
                }
                // A primary key always is.
                let mut required = row.is_required();
                let tick = egui::Checkbox::new(&mut required, "Required");
                if ui.add_enabled(!row.primary_key, tick).changed() {
                    row.required = required;
                    changed = true;
                }
            };
            let mut buttons = |ui: &mut Ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Remove")
                        .on_hover_text(format!("Remove attribute {shown}"))
                        .clicked()
                    {
                        removed = Some(i);
                    }
                    for (label, to, enabled) in
                        [("↓", i + 1, i + 1 < count), ("↑", i.wrapping_sub(1), i > 0)]
                    {
                        let hint = if label == "↑" { "up" } else { "down" };
                        let button = ui
                            .add_enabled(enabled, egui::Button::new(label))
                            .on_hover_text(format!("Move attribute {shown} {hint}"));
                        if button.clicked() {
                            moved = Some((i, to));
                        }
                    }
                });
            };
            if keys {
                // Three to tick leave no room beside them for the buttons.
                ui.horizontal(&mut ticks);
                ui.horizontal(&mut buttons);
            } else {
                ui.horizontal(|ui| {
                    ticks(ui);
                    buttons(ui);
                });
            }
        });
    }
    if let Some((from, to)) = moved {
        rows.swap(from, to);
        changed = true;
    }
    if let Some(i) = removed {
        rows.remove(i);
        changed = true;
    }
    ui.add_space(widgets::FIELD_GAP);
    if ui.button("Add Attribute").clicked() {
        rows.push(EntityAttribute::default());
    }
    let said = problem(&rows);
    if let Some(said) = &said {
        ui.label(
            egui::RichText::new(said)
                .color(widgets::error_color(ui))
                .small(),
        );
    }
    let kept = tidy(rows.clone());
    ui.data_mut(|d| d.insert_temp(id, rows));
    (changed && said.is_none() && kept != current).then_some(kept)
}
